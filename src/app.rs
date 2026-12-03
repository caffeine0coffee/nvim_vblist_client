use std::io::Stdout;
use std::pin::Pin;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, EventStream};
use futures::StreamExt;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::time::{Instant, Sleep};

use crate::config::{ColorConfig, ColorSource, Config, NvimColorPalette, ThemeColors};
use crate::input::mouse::{MouseAction, MouseHandler};
use crate::input::{Focus, InputAction, SidebarKeyAction, route_key_event};
use crate::nvim::NvimSession;
use crate::nvim::grid::GridState;
use crate::nvim::rpc::RpcNotification;
use crate::sidebar::SidebarState;
use crate::sidebar::git::GitWorkerHandle;
use crate::sidebar::model::{ReorderOutcome, SidebarItem};
use crate::ui::{self, CursorStyleState};

const RESIZE_DEBOUNCE: Duration = Duration::from_millis(20);

/// Runs the main event loop until Neovim exits or a termination signal is received.
pub async fn run(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    nvim_args: &[String],
) -> Result<()> {
    let config = Config::load();
    let mut theme = config.colors.to_theme();
    let mut sidebar = SidebarState::from_config(&config.sidebar, &config.icons);

    let initial_size = terminal.size()?;
    let mut term_width = initial_size.width.max(1);
    let mut term_height = initial_size.height.max(1);
    let initial_nvim_width = sidebar.nvim_width(term_width);

    let (mut nvim, mut notify_rx) = NvimSession::spawn(nvim_args)?;
    let mut grid = GridState::new(initial_nvim_width as usize, term_height as usize);
    let mut focus = Focus::Neovim;
    let mut mouse_handler = MouseHandler::default();
    let mut last_cursor_style: Option<CursorStyleState> = None;
    let (git_worker, mut git_rx) = GitWorkerHandle::spawn();
    let mut last_git_cwd = String::new();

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
            // 1. Terminal input, mouse & resize events
            maybe_ev = term_events.next() => {
                match maybe_ev {
                    Some(Ok(Event::Key(key))) => {
                        match route_key_event(focus, key) {
                            InputAction::NvimInput(keys) => {
                                let _ = nvim.input(&keys);
                            }
                            InputAction::Sidebar(action) => {
                                if handle_sidebar_key(
                                    action,
                                    &mut sidebar,
                                    &mut focus,
                                    &nvim,
                                    term_height as usize,
                                ) {
                                    needs_draw = true;
                                }
                            }
                            InputAction::None => {}
                        }
                    }
                    Some(Ok(Event::Mouse(mouse))) => {
                        let eff_w = sidebar.effective_width(term_width);
                        match mouse_handler.handle_event(mouse, eff_w) {
                            MouseAction::None => {}
                            MouseAction::NvimMouse {
                                button,
                                action,
                                modifier,
                                row,
                                col,
                                focus_nvim,
                            } => {
                                if focus_nvim && focus != Focus::Neovim {
                                    focus = Focus::Neovim;
                                    needs_draw = true;
                                }
                                let _ = nvim.input_mouse(button, action, &modifier, 0, row, col);
                            }
                            MouseAction::ResizeSidebar {
                                new_width,
                                finished,
                            } => {
                                let changed = sidebar.set_width(new_width, term_width);
                                if changed {
                                    needs_draw = true;
                                }
                                if finished {
                                    pending_resize = None;
                                    resize_timer = None;
                                    let nvim_cols = sidebar.nvim_width(term_width);
                                    let _ = nvim.ui_try_resize(nvim_cols, term_height);
                                } else if changed {
                                    pending_resize = Some((term_width, term_height));
                                    resize_timer = Some(Box::pin(tokio::time::sleep_until(
                                        Instant::now() + RESIZE_DEBOUNCE,
                                    )));
                                }
                            }
                            MouseAction::SidebarClick {
                                row,
                                is_close_button,
                            } => {
                                if let Some((idx, item)) = sidebar.item_at_row(row) {
                                    if is_close_button {
                                        close_sidebar_item(&item, &mut sidebar, &nvim, term_height as usize);
                                        needs_draw = true;
                                    } else if item.is_selectable() {
                                        sidebar.selected_index = idx;
                                        activate_sidebar_item(&item, &nvim);
                                        focus = Focus::Neovim;
                                        needs_draw = true;
                                    }
                                }
                            }
                            MouseAction::SidebarMiddleClick { row } => {
                                if let Some((_, item)) = sidebar.item_at_row(row) {
                                    close_sidebar_item(&item, &mut sidebar, &nvim, term_height as usize);
                                    needs_draw = true;
                                }
                            }
                            MouseAction::SidebarScroll { up, lines } => {
                                let changed = if up {
                                    sidebar.scroll_up(lines)
                                } else {
                                    sidebar.scroll_down(lines, term_height as usize)
                                };
                                if changed {
                                    needs_draw = true;
                                }
                            }
                            MouseAction::SidebarDragUpdate => {
                                needs_draw = true;
                            }
                            MouseAction::SidebarDrop {
                                start_row,
                                target_row,
                            } => {
                                let outcome = sidebar.reorder_by_rows(
                                    start_row,
                                    target_row,
                                    term_height as usize,
                                );
                                apply_reorder_outcome(outcome, &nvim);
                                needs_draw = true;
                            }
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
                        sidebar.clamp_scroll(term_height as usize);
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

            // 2. Neovim RPC notifications (redraw, sidebar:state, sidebar:colors, sidebar:cmd, sidebar:git_refresh)
            maybe_notif = notify_rx.recv() => {
                match maybe_notif {
                    Some(notif) => {
                        if handle_rpc_notification(
                            notif,
                            &mut grid,
                            &mut sidebar,
                            &mut focus,
                            &mut mouse_handler,
                            &nvim,
                            &git_worker,
                            &mut last_git_cwd,
                            &config.colors,
                            &mut theme,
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
                                &mut focus,
                                &mut mouse_handler,
                                &nvim,
                                &git_worker,
                                &mut last_git_cwd,
                                &config.colors,
                                &mut theme,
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

            // 3. Async Git status updates
            maybe_git = git_rx.recv() => {
                if let Some(snapshot) = maybe_git
                    && sidebar.apply_git_status(snapshot)
                {
                    needs_draw = true;
                }
            }

            // 4. Debounced resize flush to Neovim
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

            // 5. External termination signals (Unix)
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
            let drag_preview = mouse_handler.sidebar_drag_preview();
            terminal.draw(|frame| {
                ui::render(frame, &grid, &sidebar, focus, drag_preview, &theme)
            })?;
            ui::sync_cursor_style(terminal.backend_mut(), &grid, &mut last_cursor_style)?;
        }
    }

    nvim.shutdown();
    Ok(())
}

fn handle_sidebar_key(
    action: SidebarKeyAction,
    sidebar: &mut SidebarState,
    focus: &mut Focus,
    nvim: &NvimSession,
    viewport_height: usize,
) -> bool {
    match action {
        SidebarKeyAction::MoveDown => sidebar.select_next(viewport_height),
        SidebarKeyAction::MoveUp => sidebar.select_prev(viewport_height),
        SidebarKeyAction::ReorderDown => {
            let outcome = sidebar.reorder_selected_by(1, viewport_height);
            apply_reorder_outcome(outcome, nvim);
            outcome != ReorderOutcome::NoChange
        }
        SidebarKeyAction::ReorderUp => {
            let outcome = sidebar.reorder_selected_by(-1, viewport_height);
            apply_reorder_outcome(outcome, nvim);
            outcome != ReorderOutcome::NoChange
        }
        SidebarKeyAction::Activate => {
            if let Some(item) = sidebar.selected_item() {
                activate_sidebar_item(&item, nvim);
            }
            *focus = Focus::Neovim;
            true
        }
        SidebarKeyAction::Close => {
            if let Some(item) = sidebar.selected_item() {
                close_sidebar_item(&item, sidebar, nvim, viewport_height);
            }
            true
        }
        SidebarKeyAction::FocusNvim => {
            *focus = Focus::Neovim;
            true
        }
    }
}

fn activate_sidebar_item(item: &SidebarItem, nvim: &NvimSession) {
    match *item {
        SidebarItem::TabHeader { tab_id, .. } => {
            let _ = nvim.select_tab(tab_id);
        }
        SidebarItem::BufferEntry { tab_id, buf_id, .. } => {
            let _ = nvim.select_tab_buffer(tab_id, buf_id);
        }
    }
}

fn close_sidebar_item(
    item: &SidebarItem,
    sidebar: &mut SidebarState,
    nvim: &NvimSession,
    viewport_height: usize,
) {
    match *item {
        SidebarItem::TabHeader { tab_id, .. } => {
            let _ = nvim.close_tab(tab_id);
        }
        SidebarItem::BufferEntry { tab_id, buf_id, .. } => {
            let plan = sidebar.model.remove_buffer_from_tab(tab_id, buf_id);
            sidebar.clamp_selection(viewport_height);
            let _ = nvim.close_tab_buffer(tab_id, buf_id, plan.fallback_buf, plan.delete_in_nvim);
        }
    }
}

fn apply_reorder_outcome(outcome: ReorderOutcome, nvim: &NvimSession) {
    if let ReorderOutcome::TabMoved { tab_id, delta } = outcome {
        let _ = nvim.move_tab(tab_id, delta);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_rpc_notification(
    notif: RpcNotification,
    grid: &mut GridState,
    sidebar: &mut SidebarState,
    focus: &mut Focus,
    mouse_handler: &mut MouseHandler,
    nvim: &NvimSession,
    git_worker: &GitWorkerHandle,
    last_git_cwd: &mut String,
    color_config: &ColorConfig,
    theme: &mut ThemeColors,
    term_width: u16,
    term_height: u16,
) -> bool {
    match notif.method.as_str() {
        "redraw" => grid.handle_redraw(&notif.params),
        "sidebar:state" => {
            let updated = notif
                .params
                .first()
                .is_some_and(|val| sidebar.model.apply_snapshot_value(val));
            if updated {
                sidebar.clamp_selection(term_height as usize);
                if sidebar.show_git_status
                    && !sidebar.model.cwd.is_empty()
                    && sidebar.model.cwd != *last_git_cwd
                {
                    *last_git_cwd = sidebar.model.cwd.clone();
                    git_worker.request_refresh(&sidebar.model.cwd);
                }
            }
            updated
        }
        "sidebar:colors" => {
            if color_config.source == ColorSource::Nvim
                && let Some(val) = notif.params.first()
                && let Some(palette) = NvimColorPalette::from_rpc_value(val)
            {
                let new_theme = color_config.resolve_theme(Some(&palette));
                if new_theme != *theme {
                    *theme = new_theme;
                    return true;
                }
            }
            false
        }
        "sidebar:git_refresh" => {
            if sidebar.show_git_status {
                let cwd = notif
                    .params
                    .first()
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(sidebar.model.cwd.as_str());
                if !cwd.is_empty() {
                    *last_git_cwd = cwd.to_string();
                    git_worker.request_refresh(cwd);
                }
            }
            false
        }
        "sidebar:cmd" => {
            let Some(cmd) = notif.params.first().and_then(|v| v.as_str()) else {
                return false;
            };
            let vh = term_height as usize;
            match cmd {
                "toggle" => {
                    sidebar.toggle();
                    if !sidebar.visible {
                        *focus = Focus::Neovim;
                        mouse_handler.cancel_drag();
                    }
                    let nvim_cols = sidebar.nvim_width(term_width);
                    let _ = nvim.ui_try_resize(nvim_cols, term_height);
                    true
                }
                "focus" => {
                    if !sidebar.visible {
                        sidebar.visible = true;
                        let nvim_cols = sidebar.nvim_width(term_width);
                        let _ = nvim.ui_try_resize(nvim_cols, term_height);
                    }
                    sidebar.sync_selection_to_current(vh);
                    *focus = Focus::Sidebar;
                    true
                }
                "focus_nvim" => {
                    if *focus != Focus::Neovim {
                        *focus = Focus::Neovim;
                        true
                    } else {
                        false
                    }
                }
                "next" => {
                    if let Some(item) = sidebar.cycle_switchable_item(true) {
                        activate_sidebar_item(&item, nvim);
                    }
                    true
                }
                "prev" => {
                    if let Some(item) = sidebar.cycle_switchable_item(false) {
                        activate_sidebar_item(&item, nvim);
                    }
                    true
                }
                "move_up" => {
                    let outcome = if *focus == Focus::Sidebar {
                        sidebar.reorder_selected_by(-1, vh)
                    } else {
                        sidebar.reorder_active_by(-1, vh)
                    };
                    apply_reorder_outcome(outcome, nvim);
                    outcome != ReorderOutcome::NoChange
                }
                "move_down" => {
                    let outcome = if *focus == Focus::Sidebar {
                        sidebar.reorder_selected_by(1, vh)
                    } else {
                        sidebar.reorder_active_by(1, vh)
                    };
                    apply_reorder_outcome(outcome, nvim);
                    outcome != ReorderOutcome::NoChange
                }
                _ => false,
            }
        }
        _ => false,
    }
}
