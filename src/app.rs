use std::io::Stdout;
use std::pin::Pin;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, EventStream};
use futures::StreamExt;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::time::{Instant, Sleep};

use crate::config::Config;
use crate::input::{Focus, InputAction, route_key_event};
use crate::nvim::NvimSession;
use crate::nvim::grid::GridState;
use crate::nvim::rpc::RpcNotification;
use crate::sidebar::SidebarState;
use crate::ui::{self, CursorStyleState};

const RESIZE_DEBOUNCE: Duration = Duration::from_millis(20);

/// Runs the main event loop until Neovim exits or a termination signal is received.
pub async fn run(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    nvim_args: &[String],
) -> Result<()> {
    let config = Config::load();
    let theme = config.colors.to_theme();
    let mut sidebar = SidebarState::from_config(&config.sidebar);

    let initial_size = terminal.size()?;
    let mut term_width = initial_size.width.max(1);
    let mut term_height = initial_size.height.max(1);
    let initial_nvim_width = sidebar.nvim_width(term_width);

    let (mut nvim, mut notify_rx) = NvimSession::spawn(nvim_args)?;
    let mut grid = GridState::new(initial_nvim_width as usize, term_height as usize);
    let focus = Focus::Neovim;
    let mut last_cursor_style: Option<CursorStyleState> = None;

    nvim.ui_attach(initial_nvim_width, term_height).await?;
    nvim.inject_bridge().await?;

    let mut term_events = EventStream::new();
    let mut pending_resize: Option<(u16, u16)> = None;
    let mut resize_timer: Option<Pin<Box<Sleep>>> = None;

    #[cfg(unix)]
    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    #[cfg(unix)]
    let mut sigint =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;

    loop {
        let mut needs_draw = false;

        tokio::select! {
            // 1. Terminal input & resize events
            maybe_ev = term_events.next() => {
                match maybe_ev {
                    Some(Ok(Event::Key(key))) => {
                        if let InputAction::NvimInput(keys) = route_key_event(focus, key) {
                            let _ = nvim.input(&keys);
                        }
                    }
                    Some(Ok(Event::Paste(text))) => {
                        if focus == Focus::Neovim {
                            let escaped = text.replace('<', "<LT>");
                            let _ = nvim.input(&escaped);
                        }
                    }
                    Some(Ok(Event::Resize(cols, rows))) => {
                        term_width = cols.max(1);
                        term_height = rows.max(1);
                        pending_resize = Some((term_width, term_height));
                        resize_timer = Some(Box::pin(tokio::time::sleep_until(
                            Instant::now() + RESIZE_DEBOUNCE,
                        )));
                        needs_draw = true;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => break,
                }
            }

            // 2. Neovim RPC notifications (redraw, sidebar:state, sidebar:cmd, ...)
            maybe_notif = notify_rx.recv() => {
                match maybe_notif {
                    Some(notif) => {
                        if handle_rpc_notification(
                            notif,
                            &mut grid,
                            &mut sidebar,
                            &nvim,
                            term_width,
                            term_height,
                        ) {
                            needs_draw = true;
                        }
                        // Drain any immediately queued notifications to batch redraws cleanly.
                        while let Ok(more) = notify_rx.try_recv() {
                            if handle_rpc_notification(
                                more,
                                &mut grid,
                                &mut sidebar,
                                &nvim,
                                term_width,
                                term_height,
                            ) {
                                needs_draw = true;
                            }
                        }
                    }
                    None => {
                        // Neovim closed stdout (exited).
                        break;
                    }
                }
            }

            // 3. Debounced resize flush to Neovim
            _ = async {
                if let Some(timer) = resize_timer.as_mut() {
                    timer.as_mut().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                resize_timer = None;
                if let Some((cols, rows)) = pending_resize.take() {
                    let nvim_cols = sidebar.nvim_width(cols);
                    let _ = nvim.ui_try_resize(nvim_cols, rows);
                }
            }

            // 4. External termination signals (Unix)
            _ = async {
                #[cfg(unix)]
                {
                    tokio::select! {
                        _ = sigterm.recv() => {},
                        _ = sigint.recv() => {},
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = tokio::signal::ctrl_c().await;
                }
            } => {
                break;
            }
        }

        if needs_draw {
            terminal.draw(|frame| ui::render(frame, &grid, &sidebar, &theme))?;
            ui::sync_cursor_style(terminal.backend_mut(), &grid, &mut last_cursor_style)?;
        }
    }

    nvim.shutdown();
    Ok(())
}

fn handle_rpc_notification(
    notif: RpcNotification,
    grid: &mut GridState,
    sidebar: &mut SidebarState,
    nvim: &NvimSession,
    term_width: u16,
    term_height: u16,
) -> bool {
    match notif.method.as_str() {
        "redraw" => grid.handle_redraw(&notif.params),
        "sidebar:state" => notif
            .params
            .first()
            .is_some_and(|val| sidebar.model.apply_snapshot_value(val)),
        "sidebar:cmd" => {
            if let Some(cmd) = notif.params.first().and_then(|v| v.as_str())
                && cmd == "toggle"
            {
                sidebar.toggle();
                let nvim_cols = sidebar.nvim_width(term_width);
                let _ = nvim.ui_try_resize(nvim_cols, term_height);
                return true;
            }
            false
        }
        _ => false,
    }
}
