pub mod git;
pub mod icons;
pub mod model;

use crate::config::{IconConfig, SidebarConfig};
use self::git::GitStatusSnapshot;
use self::icons::IconResolver;
use self::model::{ReorderOutcome, SidebarItem, SidebarModel};

const MIN_NVIM_COLS: u16 = 10;

/// UI state of the vertical sidebar (visibility, width, scroll, selection, and tree model).
#[derive(Debug)]
pub struct SidebarState {
    pub visible: bool,
    pub width: u16,
    pub min_width: u16,
    pub max_width: u16,
    pub show_icons: bool,
    pub show_git_status: bool,
    pub show_diagnostics: bool,
    pub scroll_offset: usize,
    pub selected_index: usize,
    pub model: SidebarModel,
    pub git: GitStatusSnapshot,
    pub icons: IconResolver,
}

impl SidebarState {
    pub fn from_config(cfg: &SidebarConfig, icons: &IconConfig) -> Self {
        Self {
            visible: cfg.visible_on_start,
            width: cfg.width,
            min_width: cfg.min_width,
            max_width: cfg.max_width,
            show_icons: cfg.show_icons,
            show_git_status: cfg.show_git_status,
            show_diagnostics: cfg.show_diagnostics,
            scroll_offset: 0,
            selected_index: 0,
            model: SidebarModel::default(),
            git: GitStatusSnapshot::default(),
            icons: IconResolver::from_config(icons),
        }
    }

    /// Updates cached Git status snapshot. Returns `true` if the snapshot changed.
    pub fn apply_git_status(&mut self, snapshot: GitStatusSnapshot) -> bool {
        if self.git != snapshot {
            self.git = snapshot;
            true
        } else {
            false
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

    /// Updates sidebar width clamped to `[min_width, max_width]` and terminal bounds.
    /// Returns `true` if the width changed.
    pub fn set_width(&mut self, desired: u16, term_width: u16) -> bool {
        let max_allowed = term_width
            .saturating_sub(MIN_NVIM_COLS + 1)
            .min(self.max_width);
        let min_allowed = self.min_width.min(max_allowed);
        let clamped = desired.clamp(min_allowed, max_allowed).max(1);
        if clamped != self.width {
            self.width = clamped;
            true
        } else {
            false
        }
    }

    /// Scrolls the sidebar viewport upward by `lines`. Returns `true` if `scroll_offset` changed.
    pub fn scroll_up(&mut self, lines: usize) -> bool {
        let next = self.scroll_offset.saturating_sub(lines);
        if next != self.scroll_offset {
            self.scroll_offset = next;
            true
        } else {
            false
        }
    }

    /// Scrolls the sidebar viewport downward by `lines`. Returns `true` if `scroll_offset` changed.
    pub fn scroll_down(&mut self, lines: usize, viewport_height: usize) -> bool {
        let total = self.model.items().len();
        let max_offset = total.saturating_sub(viewport_height.max(1));
        let next = (self.scroll_offset + lines).min(max_offset);
        if next != self.scroll_offset {
            self.scroll_offset = next;
            true
        } else {
            false
        }
    }

    /// Ensures `scroll_offset` is within valid bounds for the current item count and viewport height.
    pub fn clamp_scroll(&mut self, viewport_height: usize) {
        let total = self.model.items().len();
        let max_offset = total.saturating_sub(viewport_height.max(1));
        if self.scroll_offset > max_offset {
            self.scroll_offset = max_offset;
        }
    }

    /// Adjusts `scroll_offset` so that `index` is visible inside `viewport_height`.
    pub fn ensure_visible(&mut self, index: usize, viewport_height: usize) {
        let vh = viewport_height.max(1);
        if index < self.scroll_offset {
            self.scroll_offset = index;
        } else if index >= self.scroll_offset + vh {
            self.scroll_offset = index + 1 - vh;
        }
        self.clamp_scroll(vh);
    }

    /// Clamps `selected_index` to a valid selectable row if any exists.
    pub fn clamp_selection(&mut self, viewport_height: usize) {
        let items = self.model.items();
        if items.is_empty() {
            self.selected_index = 0;
            self.scroll_offset = 0;
            return;
        }
        if self.selected_index >= items.len() {
            self.selected_index = items.len() - 1;
        }
        if !items[self.selected_index].is_selectable() {
            if let Some(next) = ((self.selected_index + 1)..items.len())
                .find(|&i| items[i].is_selectable())
            {
                self.selected_index = next;
            } else if let Some(prev) = (0..self.selected_index)
                .rev()
                .find(|&i| items[i].is_selectable())
            {
                self.selected_index = prev;
            }
        }
        self.clamp_scroll(viewport_height);
    }

    /// Moves `selected_index` to the currently active Neovim buffer (if present).
    pub fn sync_selection_to_current(&mut self, viewport_height: usize) {
        if let Some(idx) = self.model.index_of_current_item() {
            self.selected_index = idx;
            self.ensure_visible(idx, viewport_height);
        } else {
            self.clamp_selection(viewport_height);
        }
    }

    /// Moves `selected_index` down to the next selectable row.
    pub fn select_next(&mut self, viewport_height: usize) -> bool {
        let items = self.model.items();
        if items.is_empty() {
            return false;
        }
        if let Some(next) = ((self.selected_index + 1)..items.len())
            .find(|&i| items[i].is_selectable())
        {
            self.selected_index = next;
            self.ensure_visible(next, viewport_height);
            true
        } else {
            false
        }
    }

    /// Moves `selected_index` up to the previous selectable row.
    pub fn select_prev(&mut self, viewport_height: usize) -> bool {
        let items = self.model.items();
        if items.is_empty() || self.selected_index == 0 {
            return false;
        }
        if let Some(prev) = (0..self.selected_index.min(items.len()))
            .rev()
            .find(|&i| items[i].is_selectable())
        {
            self.selected_index = prev;
            self.ensure_visible(prev, viewport_height);
            true
        } else {
            false
        }
    }

    /// Returns the currently selected `SidebarItem`, if valid.
    pub fn selected_item(&self) -> Option<SidebarItem> {
        let items = self.model.items();
        items.get(self.selected_index).copied()
    }

    /// Maps a 0-based screen row within the sidebar to `(flattened_index, SidebarItem)`.
    pub fn item_at_row(&self, row: u16) -> Option<(usize, SidebarItem)> {
        let idx = self.scroll_offset + row as usize;
        let items = self.model.items();
        items.get(idx).copied().map(|item| (idx, item))
    }

    /// Returns the next or previous switchable `BufferEntry` relative to the currently
    /// active buffer, wrapping around.
    pub fn cycle_switchable_item(&self, forward: bool) -> Option<SidebarItem> {
        let items = self.model.items();
        let switchables: Vec<(usize, &SidebarItem)> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.is_switchable())
            .collect();
        if switchables.is_empty() {
            return None;
        }
        let current_pos = switchables.iter().position(|(_, item)| {
            matches!(
                item,
                SidebarItem::BufferEntry {
                    is_current: true,
                    ..
                }
            )
        });
        let next_pos = match current_pos {
            Some(pos) => {
                if forward {
                    (pos + 1) % switchables.len()
                } else {
                    (pos + switchables.len() - 1) % switchables.len()
                }
            }
            None => 0,
        };
        Some(*switchables[next_pos].1)
    }

    /// Reorders the currently selected item by `delta` (`-1` = up, `+1` = down)
    /// and keeps `selected_index` tracking that item.
    pub fn reorder_selected_by(
        &mut self,
        delta: isize,
        viewport_height: usize,
    ) -> ReorderOutcome {
        let Some(item) = self.selected_item() else {
            return ReorderOutcome::NoChange;
        };
        let key = item.key();
        let outcome = self.model.reorder_item_by(&item, delta);
        if outcome != ReorderOutcome::NoChange
            && let Some(new_idx) = self.model.index_of_key(key)
        {
            self.selected_index = new_idx;
            self.ensure_visible(new_idx, viewport_height);
        }
        outcome
    }

    /// Reorders the currently active Neovim buffer (when sidebar is not focused) by `delta`.
    pub fn reorder_active_by(
        &mut self,
        delta: isize,
        viewport_height: usize,
    ) -> ReorderOutcome {
        let Some(idx) = self.model.index_of_current_item() else {
            return ReorderOutcome::NoChange;
        };
        self.selected_index = idx;
        self.reorder_selected_by(delta, viewport_height)
    }

    /// Reorders the item at screen row `start_row` to the position of `target_row` (drag-and-drop).
    pub fn reorder_by_rows(
        &mut self,
        start_row: u16,
        target_row: u16,
        viewport_height: usize,
    ) -> ReorderOutcome {
        let Some((_, src_item)) = self.item_at_row(start_row) else {
            return ReorderOutcome::NoChange;
        };
        let Some((_, dst_item)) = self.item_at_row(target_row) else {
            return ReorderOutcome::NoChange;
        };
        let dest_key = match (src_item, dst_item) {
            (
                SidebarItem::BufferEntry { buf_id, .. },
                SidebarItem::TabHeader { tab_id, .. } | SidebarItem::BufferEntry { tab_id, .. },
            ) => model::SidebarItemKey::Buffer { tab_id, buf_id },
            _ => src_item.key(),
        };
        let outcome = self.model.reorder_item_to(&src_item, &dst_item);
        if outcome != ReorderOutcome::NoChange
            && let Some(new_idx) = self.model.index_of_key(dest_key)
        {
            self.selected_index = new_idx;
            self.ensure_visible(new_idx, viewport_height);
        }
        outcome
    }
}
