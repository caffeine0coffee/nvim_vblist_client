pub mod keymap;
pub mod mouse;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// Which UI region currently owns keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Neovim,
    Sidebar,
}

/// High-level action performed while the sidebar owns keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarKeyAction {
    MoveDown,
    MoveUp,
    ReorderDown,
    ReorderUp,
    Activate,
    Close,
    FocusNvim,
}

/// High-level action produced by routing an input event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    /// Forward raw key notation to Neovim via `nvim_input`.
    NvimInput(String),
    /// Execute a keyboard navigation/editing action on the sidebar.
    Sidebar(SidebarKeyAction),
    /// No-op / ignored event.
    None,
}

/// Routes a keyboard event according to the current focus.
pub fn route_key_event(focus: Focus, event: KeyEvent) -> InputAction {
    match focus {
        Focus::Neovim => match keymap::key_event_to_nvim_input(event) {
            Some(keys) => InputAction::NvimInput(keys),
            None => InputAction::None,
        },
        Focus::Sidebar => route_sidebar_key(event),
    }
}

fn route_sidebar_key(event: KeyEvent) -> InputAction {
    if event.kind == KeyEventKind::Release {
        return InputAction::None;
    }

    let action = match (event.code, event.modifiers) {
        (KeyCode::Char('j'), KeyModifiers::NONE) | (KeyCode::Down, KeyModifiers::NONE) => {
            Some(SidebarKeyAction::MoveDown)
        }
        (KeyCode::Char('k'), KeyModifiers::NONE) | (KeyCode::Up, KeyModifiers::NONE) => {
            Some(SidebarKeyAction::MoveUp)
        }
        (KeyCode::Char('J'), m) if m == KeyModifiers::NONE || m == KeyModifiers::SHIFT => {
            Some(SidebarKeyAction::ReorderDown)
        }
        (KeyCode::Char('K'), m) if m == KeyModifiers::NONE || m == KeyModifiers::SHIFT => {
            Some(SidebarKeyAction::ReorderUp)
        }
        (KeyCode::Enter, KeyModifiers::NONE) => Some(SidebarKeyAction::Activate),
        (KeyCode::Char('d'), KeyModifiers::NONE) | (KeyCode::Char('x'), KeyModifiers::NONE) => {
            Some(SidebarKeyAction::Close)
        }
        (KeyCode::Esc, _) | (KeyCode::Char('q'), KeyModifiers::NONE) => {
            Some(SidebarKeyAction::FocusNvim)
        }
        _ => None,
    };

    match action {
        Some(act) => InputAction::Sidebar(act),
        None => InputAction::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn routes_sidebar_keys() {
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Char('j'), KeyModifiers::NONE)),
            InputAction::Sidebar(SidebarKeyAction::MoveDown)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Char('k'), KeyModifiers::NONE)),
            InputAction::Sidebar(SidebarKeyAction::MoveUp)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Char('J'), KeyModifiers::SHIFT)),
            InputAction::Sidebar(SidebarKeyAction::ReorderDown)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Char('K'), KeyModifiers::SHIFT)),
            InputAction::Sidebar(SidebarKeyAction::ReorderUp)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Enter, KeyModifiers::NONE)),
            InputAction::Sidebar(SidebarKeyAction::Activate)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Char('d'), KeyModifiers::NONE)),
            InputAction::Sidebar(SidebarKeyAction::Close)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Esc, KeyModifiers::NONE)),
            InputAction::Sidebar(SidebarKeyAction::FocusNvim)
        );
        assert_eq!(
            route_key_event(Focus::Sidebar, press(KeyCode::Char('q'), KeyModifiers::NONE)),
            InputAction::Sidebar(SidebarKeyAction::FocusNvim)
        );
    }
}
