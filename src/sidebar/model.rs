use std::collections::{HashMap, HashSet};
use std::path::Path;

use rmpv::Value;

/// Metadata for a single Neovim buffer received from `bridge.lua`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferInfo {
    pub buf_id: u64,
    pub name: String,
    pub modified: bool,
    pub readonly: bool,
    #[allow(dead_code)]
    pub filetype: String,
    #[allow(dead_code)]
    pub buftype: String,
    pub listed: bool,
    #[allow(dead_code)]
    pub diag_error: u32,
    #[allow(dead_code)]
    pub diag_warn: u32,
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
                        if win_id > 0 {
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
    active_win: u64,
    win_to_buf: HashMap<u64, u64>,
}

/// Flattened row item rendered in the vertical sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarItem {
    TabHeader {
        tab_id: u64,
        tab_nr: u64,
        is_current: bool,
    },
    WindowEntry {
        tab_id: u64,
        win_id: u64,
        buf_id: u64,
        is_current_win: bool,
        is_active_in_tab: bool,
    },
    HiddenHeader {
        count: usize,
    },
    HiddenBufferEntry {
        buf_id: u64,
    },
}

/// Stable identity key for tracking a sidebar item across reorders/refreshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarItemKey {
    Tab(u64),
    Window(u64),
    HiddenBuffer(u64),
}

/// Result of attempting to reorder an item in `SidebarModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderOutcome {
    /// No reorder was performed (e.g. already at boundary or incompatible drop target).
    NoChange,
    /// Client-side order was updated (window within tab or hidden buffer).
    LocalOnly,
    /// Tabpage order was updated and must be synced to Neovim via `:tabmove`.
    TabMoved { tab_id: u64, delta: isize },
}

impl SidebarItem {
    /// Returns `true` if this row can be focused/selected by keyboard or clicked.
    pub fn is_selectable(&self) -> bool {
        !matches!(self, Self::HiddenHeader { .. })
    }

    /// Returns `true` if this row represents a switchable buffer/window target
    /// (`:SidebarNext` / `:SidebarPrev`).
    pub fn is_switchable(&self) -> bool {
        matches!(
            self,
            Self::WindowEntry { .. } | Self::HiddenBufferEntry { .. }
        )
    }

    /// Returns a stable identity key for selectable items.
    pub fn key(&self) -> Option<SidebarItemKey> {
        match *self {
            Self::TabHeader { tab_id, .. } => Some(SidebarItemKey::Tab(tab_id)),
            Self::WindowEntry { win_id, .. } => Some(SidebarItemKey::Window(win_id)),
            Self::HiddenBufferEntry { buf_id } => Some(SidebarItemKey::HiddenBuffer(buf_id)),
            Self::HiddenHeader { .. } => None,
        }
    }
}

/// Holds the Tabpage -> Window tree, Hidden Buffers list, and client-side custom ordering.
#[derive(Debug, Default)]
pub struct SidebarModel {
    #[allow(dead_code)]
    pub cwd: String,
    pub current_tab_id: u64,
    pub current_win_id: u64,
    #[allow(dead_code)]
    pub current_buf_id: u64,
    pub buffers: HashMap<u64, BufferInfo>,
    tabs: HashMap<u64, TabState>,
    tab_order: Vec<u64>,
    win_order: HashMap<u64, Vec<u64>>,
    hidden_order: Vec<u64>,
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

    /// Merges a fresh `NvimSnapshot` while preserving client-side custom window and hidden-buffer orders.
    pub fn apply_snapshot(&mut self, snapshot: NvimSnapshot) {
        self.cwd = snapshot.cwd;
        self.current_tab_id = snapshot.current_tab;
        self.current_win_id = snapshot.current_win;
        self.current_buf_id = snapshot.current_buf;

        self.buffers.clear();
        let mut listed_buf_ids = Vec::new();
        for buf in snapshot.buffers {
            if buf.listed {
                listed_buf_ids.push(buf.buf_id);
            }
            self.buffers.insert(buf.buf_id, buf);
        }

        // Tab order follows Neovim's tabpage list (synced via :tabmove on reorder in Phase 3).
        let mut visible_bufs = HashSet::new();
        let mut live_tab_ids = HashSet::new();
        self.tab_order.clear();
        self.tabs.clear();

        for tab in snapshot.tabs {
            live_tab_ids.insert(tab.tab_id);
            self.tab_order.push(tab.tab_id);

            let mut win_to_buf = HashMap::new();
            let mut live_win_ids = Vec::with_capacity(tab.windows.len());
            for win in tab.windows {
                visible_bufs.insert(win.buf_id);
                win_to_buf.insert(win.win_id, win.buf_id);
                live_win_ids.push(win.win_id);
            }

            let order_entry = self.win_order.entry(tab.tab_id).or_default();
            merge_order(order_entry, &live_win_ids);

            self.tabs.insert(
                tab.tab_id,
                TabState {
                    tab_nr: tab.tab_nr,
                    active_win: tab.active_win,
                    win_to_buf,
                },
            );
        }

        // Prune closed tabpages from custom window order map.
        self.win_order.retain(|tab_id, _| live_tab_ids.contains(tab_id));

        // Hidden Buffers = buflisted buffers not shown in any normal window across all tabpages.
        let live_hidden_ids: Vec<u64> = listed_buf_ids
            .into_iter()
            .filter(|buf_id| !visible_bufs.contains(buf_id))
            .collect();
        merge_order(&mut self.hidden_order, &live_hidden_ids);
    }

    /// Builds the flattened list of sidebar rows in display order.
    pub fn items(&self) -> Vec<SidebarItem> {
        let mut out = Vec::new();

        for &tab_id in &self.tab_order {
            let Some(tab) = self.tabs.get(&tab_id) else {
                continue;
            };
            out.push(SidebarItem::TabHeader {
                tab_id,
                tab_nr: tab.tab_nr,
                is_current: tab_id == self.current_tab_id,
            });

            if let Some(wins) = self.win_order.get(&tab_id) {
                for &win_id in wins {
                    let Some(&buf_id) = tab.win_to_buf.get(&win_id) else {
                        continue;
                    };
                    out.push(SidebarItem::WindowEntry {
                        tab_id,
                        win_id,
                        buf_id,
                        is_current_win: win_id == self.current_win_id,
                        is_active_in_tab: win_id == tab.active_win,
                    });
                }
            }
        }

        if !self.hidden_order.is_empty() {
            out.push(SidebarItem::HiddenHeader {
                count: self.hidden_order.len(),
            });
            for &buf_id in &self.hidden_order {
                out.push(SidebarItem::HiddenBufferEntry { buf_id });
            }
        }

        out
    }

    pub fn buffer(&self, buf_id: u64) -> Option<&BufferInfo> {
        self.buffers.get(&buf_id)
    }

    /// Finds the flattened row index of the item matching `key`.
    pub fn index_of_key(&self, key: SidebarItemKey) -> Option<usize> {
        self.items()
            .iter()
            .position(|item| item.key() == Some(key))
    }

    /// Finds the flattened row index of the currently active Neovim window.
    pub fn index_of_current_win(&self) -> Option<usize> {
        self.index_of_key(SidebarItemKey::Window(self.current_win_id))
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
            SidebarItem::WindowEntry { tab_id, win_id, .. } => {
                if self.move_window_by(tab_id, win_id, delta) {
                    ReorderOutcome::LocalOnly
                } else {
                    ReorderOutcome::NoChange
                }
            }
            SidebarItem::HiddenBufferEntry { buf_id } => {
                if self.move_hidden_by(buf_id, delta) {
                    ReorderOutcome::LocalOnly
                } else {
                    ReorderOutcome::NoChange
                }
            }
            SidebarItem::HiddenHeader { .. } => ReorderOutcome::NoChange,
        }
    }

    /// Reorders `source` to the position of `target` within the same group (drag-and-drop).
    pub fn reorder_item_to(&mut self, source: &SidebarItem, target: &SidebarItem) -> ReorderOutcome {
        match (*source, *target) {
            (
                SidebarItem::TabHeader {
                    tab_id: src_tab, ..
                },
                SidebarItem::TabHeader {
                    tab_id: dst_tab, ..
                }
                | SidebarItem::WindowEntry {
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
                SidebarItem::WindowEntry {
                    tab_id: src_tab,
                    win_id: src_win,
                    ..
                },
                SidebarItem::WindowEntry {
                    tab_id: dst_tab,
                    win_id: dst_win,
                    ..
                },
            ) if src_tab == dst_tab => {
                if self.move_window_to(src_tab, src_win, dst_win) {
                    ReorderOutcome::LocalOnly
                } else {
                    ReorderOutcome::NoChange
                }
            }
            (
                SidebarItem::HiddenBufferEntry { buf_id: src_buf },
                SidebarItem::HiddenBufferEntry { buf_id: dst_buf },
            ) => {
                if self.move_hidden_to(src_buf, dst_buf) {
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

    pub fn move_window_by(&mut self, tab_id: u64, win_id: u64, delta: isize) -> bool {
        self.win_order
            .get_mut(&tab_id)
            .and_then(|order| move_id_by(order, win_id, delta))
            .is_some()
    }

    pub fn move_window_to(&mut self, tab_id: u64, win_id: u64, target_win_id: u64) -> bool {
        self.win_order
            .get_mut(&tab_id)
            .and_then(|order| move_id_to(order, win_id, target_win_id))
            .is_some()
    }

    pub fn move_hidden_by(&mut self, buf_id: u64, delta: isize) -> bool {
        move_id_by(&mut self.hidden_order, buf_id, delta).is_some()
    }

    pub fn move_hidden_to(&mut self, buf_id: u64, target_buf_id: u64) -> bool {
        move_id_to(&mut self.hidden_order, buf_id, target_buf_id).is_some()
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

/// Retains existing items that are still live (in their custom order),
/// and appends newly appearing live items to the end.
fn merge_order(order: &mut Vec<u64>, live: &[u64]) {
    let live_set: HashSet<u64> = live.iter().copied().collect();
    order.retain(|id| live_set.contains(id));

    let existing_set: HashSet<u64> = order.iter().copied().collect();
    for &id in live {
        if !existing_set.contains(&id) {
            order.push(id);
        }
    }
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
    fn preserves_custom_window_order_and_extracts_hidden_buffers() {
        let mut model = SidebarModel::default();

        // Initial snapshot: Tab 1 has win 100 (buf 1) and win 101 (buf 2); buf 3 is hidden & listed; buf 4 is unlisted.
        model.apply_snapshot(NvimSnapshot {
            cwd: "/tmp".into(),
            current_tab: 1,
            current_win: 100,
            current_buf: 1,
            tabs: vec![TabSnapshot {
                tab_id: 1,
                tab_nr: 1,
                active_win: 100,
                windows: vec![
                    WindowSnapshot { win_id: 100, buf_id: 1 },
                    WindowSnapshot { win_id: 101, buf_id: 2 },
                ],
            }],
            buffers: vec![
                buf(1, "/tmp/a.rs", true),
                buf(2, "/tmp/b.rs", true),
                buf(3, "/tmp/c.rs", true),
                buf(4, "/tmp/unlisted", false),
            ],
        });

        // Simulate custom client-side reorder: swap win 100 and 101.
        model.win_order.get_mut(&1).unwrap().reverse();

        // Next snapshot adds win 102 (buf 3 -> no longer hidden) and buf 5 (newly hidden).
        model.apply_snapshot(NvimSnapshot {
            cwd: "/tmp".into(),
            current_tab: 1,
            current_win: 102,
            current_buf: 3,
            tabs: vec![TabSnapshot {
                tab_id: 1,
                tab_nr: 1,
                active_win: 102,
                windows: vec![
                    WindowSnapshot { win_id: 100, buf_id: 1 },
                    WindowSnapshot { win_id: 101, buf_id: 2 },
                    WindowSnapshot { win_id: 102, buf_id: 3 },
                ],
            }],
            buffers: vec![
                buf(1, "/tmp/a.rs", true),
                buf(2, "/tmp/b.rs", true),
                buf(3, "/tmp/c.rs", true),
                buf(5, "/tmp/d.rs", true),
            ],
        });

        let items = model.items();
        assert_eq!(
            items,
            vec![
                SidebarItem::TabHeader {
                    tab_id: 1,
                    tab_nr: 1,
                    is_current: true,
                },
                SidebarItem::WindowEntry {
                    tab_id: 1,
                    win_id: 101,
                    buf_id: 2,
                    is_current_win: false,
                    is_active_in_tab: false,
                },
                SidebarItem::WindowEntry {
                    tab_id: 1,
                    win_id: 100,
                    buf_id: 1,
                    is_current_win: false,
                    is_active_in_tab: false,
                },
                SidebarItem::WindowEntry {
                    tab_id: 1,
                    win_id: 102,
                    buf_id: 3,
                    is_current_win: true,
                    is_active_in_tab: true,
                },
                SidebarItem::HiddenHeader { count: 1 },
                SidebarItem::HiddenBufferEntry { buf_id: 5 },
            ]
        );
    }

    #[test]
    fn reorders_tabs_windows_and_hidden_buffers_by_step_and_target() {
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
                        WindowSnapshot { win_id: 10, buf_id: 1 },
                        WindowSnapshot { win_id: 11, buf_id: 2 },
                    ],
                },
                TabSnapshot {
                    tab_id: 2,
                    tab_nr: 2,
                    active_win: 20,
                    windows: vec![WindowSnapshot { win_id: 20, buf_id: 3 }],
                },
            ],
            buffers: vec![
                buf(1, "/tmp/a.rs", true),
                buf(2, "/tmp/b.rs", true),
                buf(3, "/tmp/c.rs", true),
                buf(4, "/tmp/h1.rs", true),
                buf(5, "/tmp/h2.rs", true),
            ],
        });

        // Move window 10 down inside tab 1.
        let win10 = SidebarItem::WindowEntry {
            tab_id: 1,
            win_id: 10,
            buf_id: 1,
            is_current_win: true,
            is_active_in_tab: true,
        };
        assert_eq!(model.reorder_item_by(&win10, 1), ReorderOutcome::LocalOnly);
        assert_eq!(model.win_order[&1], vec![11, 10]);

        // Cross-tab window drag is rejected.
        let win20 = SidebarItem::WindowEntry {
            tab_id: 2,
            win_id: 20,
            buf_id: 3,
            is_current_win: false,
            is_active_in_tab: true,
        };
        assert_eq!(model.reorder_item_to(&win10, &win20), ReorderOutcome::NoChange);

        // Move hidden buffer 5 up to 4.
        let h1 = SidebarItem::HiddenBufferEntry { buf_id: 4 };
        let h2 = SidebarItem::HiddenBufferEntry { buf_id: 5 };
        assert_eq!(model.reorder_item_to(&h2, &h1), ReorderOutcome::LocalOnly);
        assert_eq!(model.hidden_order, vec![5, 4]);

        // Move tab 1 to tab 2's position -> returns TabMoved { tab_id: 1, delta: 1 }.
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
}
