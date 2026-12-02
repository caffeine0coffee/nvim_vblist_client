pub mod model;

use crate::config::SidebarConfig;
use self::model::SidebarModel;

const MIN_NVIM_COLS: u16 = 10;

/// UI state of the vertical sidebar (visibility, width, scroll, selection, and tree model).
#[derive(Debug)]
pub struct SidebarState {
    pub visible: bool,
    pub width: u16,
    #[allow(dead_code)]
    pub min_width: u16,
    #[allow(dead_code)]
    pub max_width: u16,
    pub scroll_offset: usize,
    #[allow(dead_code)]
    pub selected_index: usize,
    pub model: SidebarModel,
}

impl SidebarState {
    pub fn from_config(cfg: &SidebarConfig) -> Self {
        Self {
            visible: cfg.visible_on_start,
            width: cfg.width,
            min_width: cfg.min_width,
            max_width: cfg.max_width,
            scroll_offset: 0,
            selected_index: 0,
            model: SidebarModel::default(),
        }
    }

    /// Returns the actual rendered width of the sidebar (excluding the 1-col border)
    /// for a given host terminal width. Returns `0` when hidden or terminal is too narrow.
    pub fn effective_width(&self, term_width: u16) -> u16 {
        if !self.visible {
            return 0;
        }
        // Reserve 1 column for the divider + MIN_NVIM_COLS for Neovim.
        let max_allowed = term_width.saturating_sub(MIN_NVIM_COLS + 1);
        if max_allowed == 0 {
            return 0;
        }
        self.width.min(max_allowed)
    }

    /// Returns the number of columns allocated to the Neovim grid.
    pub fn nvim_width(&self, term_width: u16) -> u16 {
        let eff = self.effective_width(term_width);
        if eff == 0 {
            term_width.max(1)
        } else {
            term_width.saturating_sub(eff + 1).max(1)
        }
    }

    /// Toggles sidebar visibility.
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
    }
}
