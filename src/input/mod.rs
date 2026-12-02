pub mod keymap;

use crossterm::event::KeyEvent;

/// Which UI region currently owns keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Neovim,
    #[allow(dead_code)]
    Sidebar,
}

/// High-level action produced by routing an input event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    /// Forward raw key notation to Neovim via `nvim_input`.
    NvimInput(String),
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
        Focus::Sidebar => {
            // Sidebar keyboard navigation will be implemented in Phase 3.
            InputAction::None
        }
    }
}
