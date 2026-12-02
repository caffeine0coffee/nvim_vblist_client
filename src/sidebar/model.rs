use std::collections::{HashMap, HashSet};
use std::path::Path;

use rmpv::Value;

/// Metadata for a single user Neovim buffer received from `bridge.lua`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferInfo {
    pub buf_id: u64,
    pub name: String,
    pub modified: bool,
    #[allow(dead_code)]
    pub readonly: bool,
    pub filetype: String,
    pub buftype: String,
    pub listed: bool,
    pub diag_error: u32,
    pub diag_warn: u32,
}

/// Disambiguated display label for a buffer entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayLabel {
    /// Optional disambiguating parent directory prefix ending with `/` (e.g. `"ui/"`).
    pub parent: Option<String>,
    /// Basename (or `"[No Name]"`).
    pub filename: String,
}

impl BufferInfo {
    /// Returns the short display name (basename or `[No Name]`).
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            return "[No Name]".to_string();
        }
        Path::new(&self.name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.name.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSnapshot {
    pub win_id: u64,
    pub buf_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSnapshot {
    pub tab_id: u64,
    pub tab_nr: u64,
    pub active_win: u64,
    pub windows: Vec<WindowSnapshot>,
}

/// Full state snapshot pushed from `bridge.lua` via `sidebar:state`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NvimSnapshot {
    pub cwd: String,
    pub current_tab: u64,
    pub current_win: u64,
    pub current_buf: u64,
    pub tabs: Vec<TabSnapshot>,
    pub buffers: Vec<BufferInfo>,
}

impl NvimSnapshot {
    /// Parses a msgpack `Value` emitted by `bridge.lua` into a typed `NvimSnapshot`.
    pub fn from_rpc_value(val: &Value) -> Option<Self> {
        let map = val.as_map()?;
        let cwd = map_str(map, "cwd").unwrap_or_default();
        let current_tab = map_u64(map, "current_tab").unwrap_or(0);
        let current_win = map_u64(map, "current_win").unwrap_or(0);
        let current_buf = map_u64(map, "current_buf").unwrap_or(0);

        let mut tabs = Vec::new();
        if let Some(tabs_val) = map_get(map, "tabs").and_then(Value::as_array) {
            for t in tabs_val {
                let Some(tm) = t.as_map() else { continue };
                let tab_id = map_u64(tm, "tab_id").unwrap_or(0);
                let tab_nr = map_u64(tm, "tab_nr").unwrap_or(0);
                let active_win = map_u64(tm, "active_win").unwrap_or(0);
                let mut windows = Vec::new();
                if let Some(wins_val) = map_get(tm, "windows").and_then(Value::as_array) {
                    for w in wins_val {
                        let Some(wm) = w.as_map() else { continue };
                        let win_id = map_u64(wm, "win_id").unwrap_or(0);
                        let buf_id = map_u64(wm, "buf_id").unwrap_or(0);
                        if win_id > 0 && buf_id > 0 {
                            windows.push(WindowSnapshot { win_id, buf_id });
                        }
                    }
                }
                if tab_id > 0 {
                    tabs.push(TabSnapshot {
                        tab_id,
                        tab_nr,
                        active_win,
                        windows,
                    });
                }
            }
        }

        let mut buffers = Vec::new();
        if let Some(bufs_val) = map_get(map, "buffers").and_then(Value::as_array) {
            for b in bufs_val {
                let Some(bm) = b.as_map() else { continue };
                let buf_id = map_u64(bm, "buf_id").unwrap_or(0);
                if buf_id == 0 {
                    continue;
                }
                buffers.push(BufferInfo {
                    buf_id,
                    name: map_str(bm, "name").unwrap_or_default(),
                    modified: map_bool(bm, "modified").unwrap_or(false),
                    readonly: map_bool(bm, "readonly").unwrap_or(false),
                    filetype: map_str(bm, "filetype").unwrap_or_default(),
                    buftype: map_str(bm, "buftype").unwrap_or_default(),
                    listed: map_bool(bm, "listed").unwrap_or(false),
                    diag_error: map_u64(bm, "diag_error").unwrap_or(0) as u32,
                    diag_warn: map_u64(bm, "diag_warn").unwrap_or(0) as u32,
                });
            }
        }

        Some(Self {
            cwd,
            current_tab,
            current_win,
            current_buf,
            tabs,
            buffers,
        })
    }
}

#[derive(Debug, Clone)]
struct TabState {
    tab_nr: u64,
    visible_bufs: HashSet<u64>,
}

/// Flattened row item rendered in the vertical sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarItem {
    TabHeader {
        tab_id: u64,
        tab_nr: u64,
        is_current: bool,
    },
    BufferEntry {
        tab_id: u64,
        buf_id: u64,
        /// Active buffer in the currently active tabpage.
        is_current: bool,
        /// Currently displayed in at least one window of this tabpage.
        is_visible_in_tab: bool,
    },
}

/// Stable identity key for tracking a sidebar item across reorders/refreshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarItemKey {
    Tab(u64),
    Buffer { tab_id: u64, buf_id: u64 },
}

/// Result of attempting to reorder an item in `SidebarModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderOutcome {
    /// No reorder was performed (e.g. already at boundary or incompatible drop target).
    NoChange,
    /// Client-side order was updated (buffer reordered within or across tabs).
    LocalOnly,
    /// Tabpage order was updated and must be synced to Neovim via `:tabmove`.
    TabMoved { tab_id: u64, delta: isize },
}

/// Action plan returned when closing a buffer from a specific tabpage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoveBufferPlan {
    pub fallback_buf: Option<u64>,
    pub delete_in_nvim: bool,
}

impl SidebarItem {
    /// Returns `true` if this row can be focused/selected by keyboard or clicked.
    pub fn is_selectable(&self) -> bool {
        true
    }

    /// Returns `true` if this row represents a switchable buffer target (`:SidebarNext` / `:SidebarPrev`).
    pub fn is_switchable(&self) -> bool {
        matches!(self, Self::BufferEntry { .. })
    }

    /// Returns a stable identity key for tracking this item.
    pub fn key(&self) -> SidebarItemKey {
        match *self {
            Self::TabHeader { tab_id, .. } => SidebarItemKey::Tab(tab_id),
            Self::BufferEntry { tab_id, buf_id, .. } => SidebarItemKey::Buffer { tab_id, buf_id },
        }
    }
}

/// Holds the Tabpage -> Tab-scoped Buffer List tree and client-side custom ordering.
#[derive(Debug, Default)]
pub struct SidebarModel {
    pub cwd: String,
    pub current_tab_id: u64,
    #[allow(dead_code)]
    pub current_win_id: u64,
    pub current_buf_id: u64,
    pub buffers: HashMap<u64, BufferInfo>,
    tabs: HashMap<u64, TabState>,
    tab_order: Vec<u64>,
    /// Per-tabpage ordered list of buffers belonging to that tabpage.
    tab_buffers: HashMap<u64, Vec<u64>>,
}

impl SidebarModel {
    /// Applies a raw msgpack `sidebar:state` payload. Returns `true` if parsed and applied.
    pub fn apply_snapshot_value(&mut self, val: &Value) -> bool {
        let Some(snapshot) = NvimSnapshot::from_rpc_value(val) else {
            return false;
        };
        self.apply_snapshot(snapshot);
        true
    }

    /// Merges a fresh `NvimSnapshot` into the tab-scoped buffer lists while preserving
    /// client-side custom ordering and keeping buffers associated with their tabpages
    /// even when they are not currently displayed in a window.
    pub fn apply_snapshot(&mut self, snapshot: NvimSnapshot) {
        self.cwd = snapshot.cwd;
        self.current_tab_id = snapshot.current_tab;
        self.current_win_id = snapshot.current_win;
        self.current_buf_id = snapshot.current_buf;

        self.buffers.clear();
        let mut live_buf_order = Vec::with_capacity(snapshot.buffers.len());
        let mut live_buf_set = HashSet::with_capacity(snapshot.buffers.len());
        for buf in snapshot.buffers {
            if buf.listed && buf.buftype.is_empty() {
                live_buf_order.push(buf.buf_id);
                live_buf_set.insert(buf.buf_id);
                self.buffers.insert(buf.buf_id, buf);
            }
        }

        let mut live_tab_ids = HashSet::with_capacity(snapshot.tabs.len());
        self.tab_order.clear();
        self.tabs.clear();

        for tab in snapshot.tabs {
            live_tab_ids.insert(tab.tab_id);
            self.tab_order.push(tab.tab_id);

            let mut visible_bufs = HashSet::new();
            let entry = self.tab_buffers.entry(tab.tab_id).or_default();
            // Prune buffers that no longer exist in Neovim.
            entry.retain(|buf_id| live_buf_set.contains(buf_id));

            for win in tab.windows {
                if live_buf_set.contains(&win.buf_id) {
                    visible_bufs.insert(win.buf_id);
                    if !entry.contains(&win.buf_id) {
                        entry.push(win.buf_id);
                    }
                }
            }

            self.tabs.insert(
                tab.tab_id,
                TabState {
                    tab_nr: tab.tab_nr,
                    visible_bufs,
                },
            );
        }

        // Prune closed tabpages.
        self.tab_buffers
            .retain(|tab_id, _| live_tab_ids.contains(tab_id));

        // Any newly created/listed user buffer not yet owned by any tabpage
        // (e.g., CLI arguments or `:badd`) is attached to the active tabpage.
        let mut owned_bufs: HashSet<u64> = HashSet::new();
        for bufs in self.tab_buffers.values() {
            owned_bufs.extend(bufs.iter().copied());
        }

        let default_tab = if live_tab_ids.contains(&self.current_tab_id) {
            Some(self.current_tab_id)
        } else {
            self.tab_order.first().copied()
        };

        if let Some(target_tab) = default_tab {
            let entry = self.tab_buffers.entry(target_tab).or_default();
            for buf_id in live_buf_order {
                if !owned_bufs.contains(&buf_id) {
                    entry.push(buf_id);
                    owned_bufs.insert(buf_id);
                }
            }
        }
    }

    /// Builds the flattened list of sidebar rows in display order.
    pub fn items(&self) -> Vec<SidebarItem> {
        let mut out = Vec::new();

        for &tab_id in &self.tab_order {
            let Some(tab) = self.tabs.get(&tab_id) else {
                continue;
            };
            let is_current_tab = tab_id == self.current_tab_id;
            out.push(SidebarItem::TabHeader {
                tab_id,
                tab_nr: tab.tab_nr,
                is_current: is_current_tab,
            });

            if let Some(bufs) = self.tab_buffers.get(&tab_id) {
                for &buf_id in bufs {
                    if !self.buffers.contains_key(&buf_id) {
                        continue;
                    }
                    out.push(SidebarItem::BufferEntry {
                        tab_id,
                        buf_id,
                        is_current: is_current_tab && buf_id == self.current_buf_id,
                        is_visible_in_tab: tab.visible_bufs.contains(&buf_id),
                    });
                }
            }
        }

        out
    }

    pub fn buffer(&self, buf_id: u64) -> Option<&BufferInfo> {
        self.buffers.get(&buf_id)
    }

    /// Computes display labels for all known buffers, disambiguating duplicate basenames
    /// with the minimal distinguishing parent directory prefix (e.g. `ui/mod.rs`, `sidebar/mod.rs`).
    pub fn display_labels(&self) -> HashMap<u64, DisplayLabel> {
        let mut out = HashMap::with_capacity(self.buffers.len());
        // Group named buffers by basename -> list of (buf_id, parents_from_nearest).
        let mut groups: HashMap<String, Vec<(u64, Vec<String>)>> = HashMap::new();

        for (&buf_id, info) in &self.buffers {
            if info.name.is_empty() {
                out.insert(
                    buf_id,
                    DisplayLabel {
                        parent: None,
                        filename: "[No Name]".to_string(),
                    },
                );
                continue;
            }

            let normal_parts: Vec<String> = Path::new(&info.name)
                .components()
                .filter_map(|c| match c {
                    std::path::Component::Normal(s) => s.to_str().map(|s| s.to_string()),
                    _ => None,
                })
                .collect();

            let Some((filename, parent_slice)) = normal_parts.split_last() else {
                out.insert(
                    buf_id,
                    DisplayLabel {
                        parent: None,
                        filename: info.display_name(),
                    },
                );
                continue;
            };

            let parents_rev: Vec<String> = parent_slice.iter().rev().cloned().collect();
            groups
                .entry(filename.clone())
                .or_default()
                .push((buf_id, parents_rev));
        }

        for (filename, entries) in groups {
            if entries.len() == 1 {
                let (buf_id, _) = &entries[0];
                out.insert(
                    *buf_id,
                    DisplayLabel {
                        parent: None,
                        filename,
                    },
                );
                continue;
            }

            for (i, (buf_id, parents_rev)) in entries.iter().enumerate() {
                if parents_rev.is_empty() {
                    out.insert(
                        *buf_id,
                        DisplayLabel {
                            parent: None,
                            filename: filename.clone(),
                        },
                    );
                    continue;
                }

                let mut chosen_depth = parents_rev.len();
                for depth in 1..=parents_rev.len() {
                    let prefix = &parents_rev[..depth];
                    let collides = entries.iter().enumerate().any(|(j, (_, other))| {
                        i != j && other.len() >= depth && &other[..depth] == prefix
                    });
                    if !collides {
                        chosen_depth = depth;
                        break;
                    }
                }

                let parent_path = parents_rev[..chosen_depth]
                    .iter()
                    .rev()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(
                    *buf_id,
                    DisplayLabel {
                        parent: Some(format!("{}/", parent_path)),
                        filename: filename.clone(),
                    },
                );
            }
        }

        out
    }

    /// Finds the flattened row index of the item matching `key`.
    pub fn index_of_key(&self, key: SidebarItemKey) -> Option<usize> {
        self.items().iter().position(|item| item.key() == key)
    }

    /// Finds the flattened row index of the currently active buffer in the active tabpage.
    pub fn index_of_current_item(&self) -> Option<usize> {
        self.index_of_key(SidebarItemKey::Buffer {
            tab_id: self.current_tab_id,
            buf_id: self.current_buf_id,
        })
        .or_else(|| self.index_of_key(SidebarItemKey::Tab(self.current_tab_id)))
    }

    /// Removes `buf_id` from `tab_id`'s buffer list and computes whether it should also
    /// be deleted in Neovim (when no other tabpage still owns `buf_id`).
    pub fn remove_buffer_from_tab(&mut self, tab_id: u64, buf_id: u64) -> RemoveBufferPlan {
        let mut fallback_buf = None;
        if let Some(list) = self.tab_buffers.get_mut(&tab_id)
            && let Some(pos) = list.iter().position(|&id| id == buf_id)
        {
            list.remove(pos);
            if !list.is_empty() {
                let fb_idx = pos.min(list.len() - 1);
                fallback_buf = Some(list[fb_idx]);
            }
        }

        let owned_elsewhere = self
            .tab_buffers
            .iter()
            .any(|(&tid, list)| tid != tab_id && list.contains(&buf_id));

        RemoveBufferPlan {
            fallback_buf,
            delete_in_nvim: !owned_elsewhere,
        }
    }

    /// Reorders `item` by `delta` steps (`-1` = up, `+1` = down) within its group.
    pub fn reorder_item_by(&mut self, item: &SidebarItem, delta: isize) -> ReorderOutcome {
        if delta == 0 {
            return ReorderOutcome::NoChange;
        }
        match *item {
            SidebarItem::TabHeader { tab_id, .. } => match self.move_tab_by(tab_id, delta) {
                Some(actual) => ReorderOutcome::TabMoved {
                    tab_id,
                    delta: actual,
                },
                None => ReorderOutcome::NoChange,
            },
            SidebarItem::BufferEntry { tab_id, buf_id, .. } => {
                if self.move_buffer_by(tab_id, buf_id, delta) {
                    ReorderOutcome::LocalOnly
                } else {
                    ReorderOutcome::NoChange
                }
            }
        }
    }

    /// Reorders `source` to the position of `target` (drag-and-drop).
    /// Supports tab reordering (`:tabmove`), intra-tab buffer reordering, and moving a buffer
    /// across tabpages.
    pub fn reorder_item_to(&mut self, source: &SidebarItem, target: &SidebarItem) -> ReorderOutcome {
        match (*source, *target) {
            (
                SidebarItem::TabHeader {
                    tab_id: src_tab, ..
                },
                SidebarItem::TabHeader {
                    tab_id: dst_tab, ..
                }
                | SidebarItem::BufferEntry {
                    tab_id: dst_tab, ..
                },
            ) => match self.move_tab_to(src_tab, dst_tab) {
                Some(actual) => ReorderOutcome::TabMoved {
                    tab_id: src_tab,
                    delta: actual,
                },
                None => ReorderOutcome::NoChange,
            },
            (
                SidebarItem::BufferEntry {
                    tab_id: src_tab,
                    buf_id: src_buf,
                    ..
                },
                SidebarItem::BufferEntry {
                    tab_id: dst_tab,
                    buf_id: dst_buf,
                    ..
                },
            ) => {
                if src_tab == dst_tab {
                    if self.move_buffer_to(src_tab, src_buf, dst_buf) {
                        ReorderOutcome::LocalOnly
                    } else {
                        ReorderOutcome::NoChange
                    }
                } else if self.transfer_buffer_to_tab(src_tab, src_buf, dst_tab, Some(dst_buf)) {
                    ReorderOutcome::LocalOnly
                } else {
                    ReorderOutcome::NoChange
                }
            }
            (
                SidebarItem::BufferEntry {
                    tab_id: src_tab,
                    buf_id: src_buf,
                    ..
                },
                SidebarItem::TabHeader {
                    tab_id: dst_tab, ..
                },
            ) if src_tab != dst_tab => {
                if self.transfer_buffer_to_tab(src_tab, src_buf, dst_tab, None) {
                    ReorderOutcome::LocalOnly
                } else {
                    ReorderOutcome::NoChange
                }
            }
            _ => ReorderOutcome::NoChange,
        }
    }

    pub fn move_tab_by(&mut self, tab_id: u64, delta: isize) -> Option<isize> {
        let actual = move_id_by(&mut self.tab_order, tab_id, delta)?;
        self.renumber_tabs();
        Some(actual)
    }

    pub fn move_tab_to(&mut self, tab_id: u64, target_tab_id: u64) -> Option<isize> {
        let actual = move_id_to(&mut self.tab_order, tab_id, target_tab_id)?;
        self.renumber_tabs();
        Some(actual)
    }

    pub fn move_buffer_by(&mut self, tab_id: u64, buf_id: u64, delta: isize) -> bool {
        self.tab_buffers
            .get_mut(&tab_id)
            .and_then(|order| move_id_by(order, buf_id, delta))
            .is_some()
    }

    pub fn move_buffer_to(&mut self, tab_id: u64, buf_id: u64, target_buf_id: u64) -> bool {
        self.tab_buffers
            .get_mut(&tab_id)
            .and_then(|order| move_id_to(order, buf_id, target_buf_id))
            .is_some()
    }

    fn transfer_buffer_to_tab(
        &mut self,
        src_tab: u64,
        buf_id: u64,
        dst_tab: u64,
        before_buf: Option<u64>,
    ) -> bool {
        if src_tab == dst_tab || !self.tabs.contains_key(&dst_tab) {
            return false;
        }
        if let Some(src_list) = self.tab_buffers.get_mut(&src_tab) {
            let Some(pos) = src_list.iter().position(|&id| id == buf_id) else {
                return false;
            };
            src_list.remove(pos);
        } else {
            return false;
        }

        let dst_list = self.tab_buffers.entry(dst_tab).or_default();
        dst_list.retain(|&id| id != buf_id);
        if let Some(target_buf) = before_buf
            && let Some(dst_pos) = dst_list.iter().position(|&id| id == target_buf)
        {
            dst_list.insert(dst_pos, buf_id);
        } else {
            dst_list.push(buf_id);
        }
        true
    }

    fn renumber_tabs(&mut self) {
        for (idx, &tab_id) in self.tab_order.iter().enumerate() {
            if let Some(tab) = self.tabs.get_mut(&tab_id) {
                tab.tab_nr = (idx + 1) as u64;
            }
        }
    }
}

/// Moves `id` by `delta` positions in `order`, clamping to valid bounds.
/// Returns the actual signed displacement if the element moved.
fn move_id_by(order: &mut Vec<u64>, id: u64, delta: isize) -> Option<isize> {
    let src = order.iter().position(|&x| x == id)?;
    let max_idx = order.len().saturating_sub(1) as isize;
    let dst = (src as isize + delta).clamp(0, max_idx) as usize;
    if dst == src {
        return None;
    }
    let item = order.remove(src);
    order.insert(dst, item);
    Some(dst as isize - src as isize)
}

/// Moves `id` to the current index of `target_id` in `order`.
/// Returns the actual signed displacement if the element moved.
fn move_id_to(order: &mut Vec<u64>, id: u64, target_id: u64) -> Option<isize> {
    if id == target_id {
        return None;
    }
    let src = order.iter().position(|&x| x == id)?;
    let dst = order.iter().position(|&x| x == target_id)?;
    if src == dst {
        return None;
    }
    let item = order.remove(src);
    order.insert(dst, item);
    Some(dst as isize - src as isize)
}

fn map_get<'a>(map: &'a [(Value, Value)], key: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(k, _)| k.as_str() == Some(key))
        .map(|(_, v)| v)
}

fn map_u64(map: &[(Value, Value)], key: &str) -> Option<u64> {
    map_get(map, key).and_then(Value::as_u64)
}

fn map_bool(map: &[(Value, Value)], key: &str) -> Option<bool> {
    map_get(map, key).and_then(Value::as_bool)
}

fn map_str(map: &[(Value, Value)], key: &str) -> Option<String> {
    map_get(map, key)
        .and_then(Value::as_str)
        .map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(id: u64, name: &str, listed: bool) -> BufferInfo {
        BufferInfo {
            buf_id: id,
            name: name.to_string(),
            modified: false,
            readonly: false,
            filetype: String::new(),
            buftype: String::new(),
            listed,
            diag_error: 0,
            diag_warn: 0,
        }
    }

    #[test]
    fn keeps_previous_buffers_in_their_tabpage_like_vertical_browser_tabs() {
        let mut model = SidebarModel::default();

        // Tab 1 initially opens buf 1 (a.rs).
        model.apply_snapshot(NvimSnapshot {
            cwd: "/tmp".into(),
            current_tab: 1,
            current_win: 100,
            current_buf: 1,
            tabs: vec![TabSnapshot {
                tab_id: 1,
                tab_nr: 1,
                active_win: 100,
                windows: vec![WindowSnapshot {
                    win_id: 100,
                    buf_id: 1,
                }],
            }],
            buffers: vec![buf(1, "/tmp/a.rs", true)],
        });

        // User switches window 100 to buf 2 (b.rs): a.rs must stay in Tab 1!
        model.apply_snapshot(NvimSnapshot {
            cwd: "/tmp".into(),
            current_tab: 1,
            current_win: 100,
            current_buf: 2,
            tabs: vec![TabSnapshot {
                tab_id: 1,
                tab_nr: 1,
                active_win: 100,
                windows: vec![WindowSnapshot {
                    win_id: 100,
                    buf_id: 2,
                }],
            }],
            buffers: vec![buf(1, "/tmp/a.rs", true), buf(2, "/tmp/b.rs", true)],
        });

        // User opens Tab 2 with buf 3 (c.rs): Tab 2 only has c.rs, Tab 1 keeps [a.rs, b.rs].
        model.apply_snapshot(NvimSnapshot {
            cwd: "/tmp".into(),
            current_tab: 2,
            current_win: 200,
            current_buf: 3,
            tabs: vec![
                TabSnapshot {
                    tab_id: 1,
                    tab_nr: 1,
                    active_win: 100,
                    windows: vec![WindowSnapshot {
                        win_id: 100,
                        buf_id: 2,
                    }],
                },
                TabSnapshot {
                    tab_id: 2,
                    tab_nr: 2,
                    active_win: 200,
                    windows: vec![WindowSnapshot {
                        win_id: 200,
                        buf_id: 3,
                    }],
                },
            ],
            buffers: vec![
                buf(1, "/tmp/a.rs", true),
                buf(2, "/tmp/b.rs", true),
                buf(3, "/tmp/c.rs", true),
            ],
        });

        assert_eq!(
            model.items(),
            vec![
                SidebarItem::TabHeader {
                    tab_id: 1,
                    tab_nr: 1,
                    is_current: false,
                },
                SidebarItem::BufferEntry {
                    tab_id: 1,
                    buf_id: 1,
                    is_current: false,
                    is_visible_in_tab: false,
                },
                SidebarItem::BufferEntry {
                    tab_id: 1,
                    buf_id: 2,
                    is_current: false,
                    is_visible_in_tab: true,
                },
                SidebarItem::TabHeader {
                    tab_id: 2,
                    tab_nr: 2,
                    is_current: true,
                },
                SidebarItem::BufferEntry {
                    tab_id: 2,
                    buf_id: 3,
                    is_current: true,
                    is_visible_in_tab: true,
                },
            ]
        );
    }

    #[test]
    fn reorders_tabs_and_buffers_within_and_across_tabs() {
        let mut model = SidebarModel::default();
        model.apply_snapshot(NvimSnapshot {
            cwd: "/tmp".into(),
            current_tab: 1,
            current_win: 10,
            current_buf: 1,
            tabs: vec![
                TabSnapshot {
                    tab_id: 1,
                    tab_nr: 1,
                    active_win: 10,
                    windows: vec![
                        WindowSnapshot {
                            win_id: 10,
                            buf_id: 1,
                        },
                        WindowSnapshot {
                            win_id: 11,
                            buf_id: 2,
                        },
                    ],
                },
                TabSnapshot {
                    tab_id: 2,
                    tab_nr: 2,
                    active_win: 20,
                    windows: vec![WindowSnapshot {
                        win_id: 20,
                        buf_id: 3,
                    }],
                },
            ],
            buffers: vec![
                buf(1, "/tmp/a.rs", true),
                buf(2, "/tmp/b.rs", true),
                buf(3, "/tmp/c.rs", true),
            ],
        });

        // Intra-tab reorder: move buf 1 down in tab 1.
        let b1 = SidebarItem::BufferEntry {
            tab_id: 1,
            buf_id: 1,
            is_current: true,
            is_visible_in_tab: true,
        };
        assert_eq!(model.reorder_item_by(&b1, 1), ReorderOutcome::LocalOnly);
        assert_eq!(model.tab_buffers[&1], vec![2, 1]);

        // Cross-tab drag: move buf 1 from tab 1 onto buf 3 in tab 2.
        let b3 = SidebarItem::BufferEntry {
            tab_id: 2,
            buf_id: 3,
            is_current: false,
            is_visible_in_tab: true,
        };
        assert_eq!(model.reorder_item_to(&b1, &b3), ReorderOutcome::LocalOnly);
        assert_eq!(model.tab_buffers[&1], vec![2]);
        assert_eq!(model.tab_buffers[&2], vec![1, 3]);

        // Tab reorder: move tab 1 to tab 2's position -> TabMoved { delta: 1 }.
        let tab1 = SidebarItem::TabHeader {
            tab_id: 1,
            tab_nr: 1,
            is_current: true,
        };
        let tab2 = SidebarItem::TabHeader {
            tab_id: 2,
            tab_nr: 2,
            is_current: false,
        };
        assert_eq!(
            model.reorder_item_to(&tab1, &tab2),
            ReorderOutcome::TabMoved {
                tab_id: 1,
                delta: 1,
            }
        );
        assert_eq!(model.tab_order, vec![2, 1]);
    }

    #[test]
    fn disambiguates_duplicate_filenames_with_minimal_parent_paths() {
        let mut model = SidebarModel::default();
        model.apply_snapshot(NvimSnapshot {
            cwd: "/repo".into(),
            current_tab: 1,
            current_win: 10,
            current_buf: 1,
            tabs: vec![TabSnapshot {
                tab_id: 1,
                tab_nr: 1,
                active_win: 10,
                windows: vec![WindowSnapshot {
                    win_id: 10,
                    buf_id: 1,
                }],
            }],
            buffers: vec![
                buf(1, "/repo/src/main.rs", true),
                buf(2, "/repo/src/ui/mod.rs", true),
                buf(3, "/repo/src/sidebar/mod.rs", true),
                buf(4, "/repo/a/x/index.ts", true),
                buf(5, "/repo/b/x/index.ts", true),
                buf(6, "", true),
            ],
        });

        let labels = model.display_labels();
        assert_eq!(
            labels[&1],
            DisplayLabel {
                parent: None,
                filename: "main.rs".into(),
            }
        );
        assert_eq!(
            labels[&2],
            DisplayLabel {
                parent: Some("ui/".into()),
                filename: "mod.rs".into(),
            }
        );
        assert_eq!(
            labels[&3],
            DisplayLabel {
                parent: Some("sidebar/".into()),
                filename: "mod.rs".into(),
            }
        );
        assert_eq!(
            labels[&4],
            DisplayLabel {
                parent: Some("a/x/".into()),
                filename: "index.ts".into(),
            }
        );
        assert_eq!(
            labels[&5],
            DisplayLabel {
                parent: Some("b/x/".into()),
                filename: "index.ts".into(),
            }
        );
        assert_eq!(
            labels[&6],
            DisplayLabel {
                parent: None,
                filename: "[No Name]".into(),
            }
        );
    }
}
