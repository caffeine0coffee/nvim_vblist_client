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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarItem {
    TabHeader {
        #[allow(dead_code)]
        tab_id: u64,
        tab_nr: u64,
        is_current: bool,
    },
    WindowEntry {
        #[allow(dead_code)]
        tab_id: u64,
        #[allow(dead_code)]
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
}
