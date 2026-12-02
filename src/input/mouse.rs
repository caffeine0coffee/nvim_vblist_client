use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// Minimum sidebar width required before rendering and hit-testing the right-edge `×` close button.
pub const CLOSE_BUTTON_MIN_WIDTH: u16 = 8;

/// Visual preview of an in-progress sidebar drag-and-drop operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidebarDragPreview {
    pub start_row: u16,
    pub current_row: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum MouseDragState {
    #[default]
    None,
    ResizingBorder,
    SidebarItem {
        start_row: u16,
        current_row: u16,
        dragged: bool,
        started_on_close: bool,
    },
    NvimDrag,
}

/// High-level action produced from a terminal mouse event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MouseAction {
    None,
    /// Forward a mouse event to Neovim via `nvim_input_mouse`.
    NvimMouse {
        button: &'static str,
        action: &'static str,
        modifier: String,
        row: u16,
        col: u16,
        focus_nvim: bool,
    },
    /// Resize the sidebar width by dragging the vertical divider.
    ResizeSidebar { new_width: u16, finished: bool },
    /// Left-click on a sidebar row (either switch or close button).
    SidebarClick { row: u16, is_close_button: bool },
    /// Middle-click on a sidebar row (close).
    SidebarMiddleClick { row: u16 },
    /// Mouse wheel scroll inside the sidebar.
    SidebarScroll { up: bool, lines: usize },
    /// Drag-and-drop target row changed (request redraw for drop highlight).
    SidebarDragUpdate,
    /// Drag-and-drop released on a different row inside the sidebar.
    SidebarDrop { start_row: u16, target_row: u16 },
}

/// Stateful router for mouse events across the sidebar, divider border, and Neovim grid.
#[derive(Debug, Default)]
pub struct MouseHandler {
    drag: MouseDragState,
}

impl MouseHandler {
    /// Returns the active drag preview if the user is currently dragging a sidebar item.
    pub fn sidebar_drag_preview(&self) -> Option<SidebarDragPreview> {
        match self.drag {
            MouseDragState::SidebarItem {
                start_row,
                current_row,
                dragged: true,
                ..
            } => Some(SidebarDragPreview {
                start_row,
                current_row,
            }),
            _ => None,
        }
    }

    /// Resets any active drag state (e.g. when sidebar is toggled off).
    pub fn cancel_drag(&mut self) {
        self.drag = MouseDragState::None;
    }

    /// Routes a `crossterm::event::MouseEvent` into a `MouseAction`.
    pub fn handle_event(&mut self, event: MouseEvent, eff_sidebar_w: u16) -> MouseAction {
        let col = event.column;
        let row = event.row;
        let modifier = modifiers_to_nvim(event.modifiers);

        // 1. Continue an active drag gesture regardless of current pointer region.
        match self.drag {
            MouseDragState::ResizingBorder => match event.kind {
                MouseEventKind::Drag(MouseButton::Left) => {
                    return MouseAction::ResizeSidebar {
                        new_width: col,
                        finished: false,
                    };
                }
                MouseEventKind::Up(MouseButton::Left) => {
                    self.drag = MouseDragState::None;
                    return MouseAction::ResizeSidebar {
                        new_width: col,
                        finished: true,
                    };
                }
                _ => {
                    self.drag = MouseDragState::None;
                }
            },
            MouseDragState::SidebarItem {
                start_row,
                current_row,
                dragged,
                started_on_close,
            } => match event.kind {
                MouseEventKind::Drag(MouseButton::Left) => {
                    let now_dragged = dragged || row != start_row;
                    self.drag = MouseDragState::SidebarItem {
                        start_row,
                        current_row: row,
                        dragged: now_dragged,
                        started_on_close,
                    };
                    if now_dragged && row != current_row {
                        return MouseAction::SidebarDragUpdate;
                    }
                    return MouseAction::None;
                }
                MouseEventKind::Up(MouseButton::Left) => {
                    self.drag = MouseDragState::None;
                    if dragged && row != start_row {
                        return MouseAction::SidebarDrop {
                            start_row,
                            target_row: row,
                        };
                    }
                    let is_close = started_on_close && is_close_button_col(col, eff_sidebar_w);
                    return MouseAction::SidebarClick {
                        row: start_row,
                        is_close_button: is_close,
                    };
                }
                _ => {
                    self.drag = MouseDragState::None;
                }
            },
            MouseDragState::NvimDrag => match event.kind {
                MouseEventKind::Drag(btn) => {
                    let nvim_col = to_nvim_col(col, eff_sidebar_w);
                    return MouseAction::NvimMouse {
                        button: button_to_nvim(btn),
                        action: "drag",
                        modifier,
                        row,
                        col: nvim_col,
                        focus_nvim: false,
                    };
                }
                MouseEventKind::Up(btn) => {
                    self.drag = MouseDragState::None;
                    let nvim_col = to_nvim_col(col, eff_sidebar_w);
                    return MouseAction::NvimMouse {
                        button: button_to_nvim(btn),
                        action: "release",
                        modifier,
                        row,
                        col: nvim_col,
                        focus_nvim: false,
                    };
                }
                _ => {
                    self.drag = MouseDragState::None;
                }
            },
            MouseDragState::None => {}
        }

        // 2. Dispatch fresh events by horizontal region.
        if eff_sidebar_w > 0 && col < eff_sidebar_w {
            return self.handle_sidebar_event(event, eff_sidebar_w);
        }

        if eff_sidebar_w > 0 && col == eff_sidebar_w {
            if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
                self.drag = MouseDragState::ResizingBorder;
            }
            return MouseAction::None;
        }

        // 3. Neovim grid region (col > eff_sidebar_w, or anywhere when sidebar is hidden).
        let nvim_col = to_nvim_col(col, eff_sidebar_w);
        match event.kind {
            MouseEventKind::Down(btn) => {
                self.drag = MouseDragState::NvimDrag;
                MouseAction::NvimMouse {
                    button: button_to_nvim(btn),
                    action: "press",
                    modifier,
                    row,
                    col: nvim_col,
                    focus_nvim: true,
                }
            }
            MouseEventKind::Up(btn) => MouseAction::NvimMouse {
                button: button_to_nvim(btn),
                action: "release",
                modifier,
                row,
                col: nvim_col,
                focus_nvim: false,
            },
            MouseEventKind::Drag(btn) => MouseAction::NvimMouse {
                button: button_to_nvim(btn),
                action: "drag",
                modifier,
                row,
                col: nvim_col,
                focus_nvim: false,
            },
            MouseEventKind::ScrollUp => MouseAction::NvimMouse {
                button: "wheel",
                action: "up",
                modifier,
                row,
                col: nvim_col,
                focus_nvim: false,
            },
            MouseEventKind::ScrollDown => MouseAction::NvimMouse {
                button: "wheel",
                action: "down",
                modifier,
                row,
                col: nvim_col,
                focus_nvim: false,
            },
            MouseEventKind::ScrollLeft => MouseAction::NvimMouse {
                button: "wheel",
                action: "left",
                modifier,
                row,
                col: nvim_col,
                focus_nvim: false,
            },
            MouseEventKind::ScrollRight => MouseAction::NvimMouse {
                button: "wheel",
                action: "right",
                modifier,
                row,
                col: nvim_col,
                focus_nvim: false,
            },
            MouseEventKind::Moved => MouseAction::None,
        }
    }

    fn handle_sidebar_event(&mut self, event: MouseEvent, eff_sidebar_w: u16) -> MouseAction {
        let row = event.row;
        let col = event.column;
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.drag = MouseDragState::SidebarItem {
                    start_row: row,
                    current_row: row,
                    dragged: false,
                    started_on_close: is_close_button_col(col, eff_sidebar_w),
                };
                MouseAction::None
            }
            MouseEventKind::Down(MouseButton::Middle) => MouseAction::SidebarMiddleClick { row },
            MouseEventKind::ScrollUp => MouseAction::SidebarScroll { up: true, lines: 3 },
            MouseEventKind::ScrollDown => MouseAction::SidebarScroll {
                up: false,
                lines: 3,
            },
            _ => MouseAction::None,
        }
    }
}

pub fn is_close_button_col(col: u16, eff_sidebar_w: u16) -> bool {
    eff_sidebar_w >= CLOSE_BUTTON_MIN_WIDTH && col == eff_sidebar_w - 1
}

fn to_nvim_col(col: u16, eff_sidebar_w: u16) -> u16 {
    if eff_sidebar_w == 0 {
        col
    } else {
        col.saturating_sub(eff_sidebar_w + 1)
    }
}

fn button_to_nvim(btn: MouseButton) -> &'static str {
    match btn {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
    }
}

fn modifiers_to_nvim(mods: KeyModifiers) -> String {
    let mut out = String::new();
    if mods.contains(KeyModifiers::SHIFT) {
        out.push('S');
    }
    if mods.contains(KeyModifiers::CONTROL) {
        out.push('C');
    }
    if mods.contains(KeyModifiers::ALT) {
        out.push('A');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse(kind: MouseEventKind, col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn translates_nvim_mouse_coordinates_with_and_without_sidebar() {
        let mut h = MouseHandler::default();

        // Sidebar width = 20 -> divider at col 20 -> Neovim starts at col 21.
        let act = h.handle_event(mouse(MouseEventKind::Down(MouseButton::Left), 25, 4), 20);
        assert_eq!(
            act,
            MouseAction::NvimMouse {
                button: "left",
                action: "press",
                modifier: String::new(),
                row: 4,
                col: 4,
                focus_nvim: true,
            }
        );

        let up = h.handle_event(mouse(MouseEventKind::Up(MouseButton::Left), 25, 4), 20);
        assert_eq!(
            up,
            MouseAction::NvimMouse {
                button: "left",
                action: "release",
                modifier: String::new(),
                row: 4,
                col: 4,
                focus_nvim: false,
            }
        );

        // Sidebar hidden (eff_sidebar_w == 0) -> col passes through unchanged.
        let wheel = h.handle_event(mouse(MouseEventKind::ScrollDown, 10, 2), 0);
        assert_eq!(
            wheel,
            MouseAction::NvimMouse {
                button: "wheel",
                action: "down",
                modifier: String::new(),
                row: 2,
                col: 10,
                focus_nvim: false,
            }
        );
    }

    #[test]
    fn handles_border_drag_resize_sequence() {
        let mut h = MouseHandler::default();
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Down(MouseButton::Left), 24, 5), 24),
            MouseAction::None
        );
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Drag(MouseButton::Left), 30, 5), 24),
            MouseAction::ResizeSidebar {
                new_width: 30,
                finished: false,
            }
        );
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Up(MouseButton::Left), 32, 5), 30),
            MouseAction::ResizeSidebar {
                new_width: 32,
                finished: true,
            }
        );
    }

    #[test]
    fn distinguishes_sidebar_click_close_button_and_drag_drop() {
        let mut h = MouseHandler::default();

        // Simple click on row 2
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Down(MouseButton::Left), 5, 2), 20),
            MouseAction::None
        );
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Up(MouseButton::Left), 5, 2), 20),
            MouseAction::SidebarClick {
                row: 2,
                is_close_button: false,
            }
        );

        // Click on close button (col 19 for width 20)
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Down(MouseButton::Left), 19, 3), 20),
            MouseAction::None
        );
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Up(MouseButton::Left), 19, 3), 20),
            MouseAction::SidebarClick {
                row: 3,
                is_close_button: true,
            }
        );

        // Drag from row 1 to row 4
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Down(MouseButton::Left), 6, 1), 20),
            MouseAction::None
        );
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Drag(MouseButton::Left), 6, 4), 20),
            MouseAction::SidebarDragUpdate
        );
        assert_eq!(
            h.sidebar_drag_preview(),
            Some(SidebarDragPreview {
                start_row: 1,
                current_row: 4,
            })
        );
        assert_eq!(
            h.handle_event(mouse(MouseEventKind::Up(MouseButton::Left), 6, 4), 20),
            MouseAction::SidebarDrop {
                start_row: 1,
                target_row: 4,
            }
        );
        assert_eq!(h.sidebar_drag_preview(), None);
    }
}
