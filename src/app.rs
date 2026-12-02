use std::io::Stdout;
use std::pin::Pin;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, EventStream};
use futures::StreamExt;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::time::{Instant, Sleep};

use crate::input::{Focus, InputAction, route_key_event};
use crate::nvim::NvimSession;
use crate::nvim::grid::GridState;
use crate::ui::{self, CursorStyleState};

const RESIZE_DEBOUNCE: Duration = Duration::from_millis(20);

/// Runs the main Phase 1 event loop until Neovim exits or a termination signal is received.
pub async fn run(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    nvim_args: &[String],
) -> Result<()> {
    let initial_size = terminal.size()?;
    let width = initial_size.width.max(1);
    let height = initial_size.height.max(1);

    let (mut nvim, mut notify_rx) = NvimSession::spawn(nvim_args)?;
    let mut grid = GridState::new(width as usize, height as usize);
    let focus = Focus::Neovim;
    let mut last_cursor_style: Option<CursorStyleState> = None;

    nvim.ui_attach(width, height).await?;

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
                        pending_resize = Some((cols.max(1), rows.max(1)));
                        resize_timer = Some(Box::pin(tokio::time::sleep_until(
                            Instant::now() + RESIZE_DEBOUNCE,
                        )));
                    }
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => break,
                }
            }

            // 2. Neovim RPC notifications (redraw, etc.)
            maybe_notif = notify_rx.recv() => {
                match maybe_notif {
                    Some(notif) => {
                        if notif.method == "redraw" && grid.handle_redraw(&notif.params) {
                            needs_draw = true;
                        }
                        // Drain any immediately queued notifications to batch redraws cleanly.
                        while let Ok(more) = notify_rx.try_recv() {
                            if more.method == "redraw" && grid.handle_redraw(&more.params) {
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
                    let _ = nvim.ui_try_resize(cols, rows);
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
            terminal.draw(|frame| ui::render(frame, &grid))?;
            ui::sync_cursor_style(terminal.backend_mut(), &grid, &mut last_cursor_style)?;
        }
    }

    nvim.shutdown();
    Ok(())
}
