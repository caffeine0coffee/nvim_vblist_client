pub mod grid;
pub mod rpc;

use std::process::{Child, Command, Stdio};

use anyhow::{Context, Result};
use rmpv::Value;
use tokio::sync::mpsc;

use self::rpc::{RpcClient, RpcNotification};

/// Manages the embedded `nvim --embed` child process and its msgpack-rpc session.
pub struct NvimSession {
    child: Child,
    rpc: RpcClient,
}

impl NvimSession {
    /// Spawns `nvim --embed` with pass-through CLI arguments and starts RPC I/O threads.
    pub fn spawn(args: &[String]) -> Result<(Self, mpsc::UnboundedReceiver<RpcNotification>)> {
        let mut cmd = Command::new("nvim");
        cmd.arg("--embed")
            .args(args)
            .env("NVIM_VBLIST_CLIENT", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .context("failed to spawn `nvim --embed` (is Neovim installed and on PATH?)")?;

        let stdin = child
            .stdin
            .take()
            .context("failed to capture Neovim stdin")?;
        let stdout = child
            .stdout
            .take()
            .context("failed to capture Neovim stdout")?;

        let (rpc, notify_rx) = RpcClient::spawn(stdout, stdin);

        Ok((Self { child, rpc }, notify_rx))
    }

    #[allow(dead_code)]
    pub fn rpc(&self) -> &RpcClient {
        &self.rpc
    }

    /// Attaches the UI with `ext_linegrid = true` and `ext_tabline = true`.
    pub async fn ui_attach(&self, width: u16, height: u16) -> Result<()> {
        let opts = Value::Map(vec![
            (Value::from("rgb"), Value::from(true)),
            (Value::from("ext_linegrid"), Value::from(true)),
            (Value::from("ext_tabline"), Value::from(true)),
        ]);

        self.rpc
            .request(
                "nvim_ui_attach",
                vec![Value::from(width as u64), Value::from(height as u64), opts],
            )
            .await
            .context("nvim_ui_attach failed")?;

        Ok(())
    }

    /// Requests a UI grid resize (fire-and-forget notification).
    pub fn ui_try_resize(&self, width: u16, height: u16) -> Result<()> {
        self.rpc.notify(
            "nvim_ui_try_resize",
            vec![Value::from(width as u64), Value::from(height as u64)],
        )
    }

    /// Queries the client's RPC channel ID and injects `bridge.lua` into Neovim.
    pub async fn inject_bridge(&self) -> Result<u64> {
        let api_info = self
            .rpc
            .request("nvim_get_api_info", vec![])
            .await
            .context("nvim_get_api_info failed")?;

        let channel_id = api_info
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(Value::as_u64)
            .context("unexpected nvim_get_api_info response format")?;

        const BRIDGE_LUA: &str = include_str!("bridge.lua");
        self.rpc
            .request(
                "nvim_exec_lua",
                vec![
                    Value::from(BRIDGE_LUA),
                    Value::Array(vec![Value::from(channel_id)]),
                ],
            )
            .await
            .context("failed to inject bridge.lua via nvim_exec_lua")?;

        Ok(channel_id)
    }

    /// Sends key input in Neovim key notation via `nvim_input`.
    pub fn input(&self, keys: &str) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        self.rpc.notify("nvim_input", vec![Value::from(keys)])
    }

    /// Sends a mouse event to Neovim via `nvim_input_mouse`.
    pub fn input_mouse(
        &self,
        button: &str,
        action: &str,
        modifier: &str,
        grid: u64,
        row: u16,
        col: u16,
    ) -> Result<()> {
        self.rpc.notify(
            "nvim_input_mouse",
            vec![
                Value::from(button),
                Value::from(action),
                Value::from(modifier),
                Value::from(grid),
                Value::from(row as u64),
                Value::from(col as u64),
            ],
        )
    }

    /// Switches Neovim's active tabpage to `tab_id` if valid.
    pub fn select_tab(&self, tab_id: u64) -> Result<()> {
        const LUA: &str = r#"
local t = ...
if vim.api.nvim_tabpage_is_valid(t) then
  pcall(vim.api.nvim_set_current_tabpage, t)
end
"#;
        self.exec_lua_notify(LUA, vec![Value::from(tab_id)])
    }

    /// Switches Neovim to `tab_id` and displays/focuses `buf_id` in a normal editor window
    /// (reusing a window already showing `buf_id`, or opening it in the tab's main editor window
    /// without clobbering plugin sidebars like Neo-tree).
    pub fn select_tab_buffer(&self, tab_id: u64, buf_id: u64) -> Result<()> {
        const LUA: &str = r#"
local t, b = ...
if vim.api.nvim_tabpage_is_valid(t) then
  pcall(vim.api.nvim_set_current_tabpage, t)
end
if not vim.api.nvim_buf_is_valid(b) then
  return
end
local cur_tab = vim.api.nvim_get_current_tabpage()
local wins = vim.api.nvim_tabpage_list_wins(cur_tab)
local target_win = nil
local fallback_win = nil
local cur_win = vim.api.nvim_get_current_win()

for _, w in ipairs(wins) do
  local ok_cfg, cfg = pcall(vim.api.nvim_win_get_config, w)
  if ok_cfg and (cfg.relative or "") == "" then
    local wb = vim.api.nvim_win_get_buf(w)
    if wb == b then
      target_win = w
      break
    end
    if (vim.bo[wb].buftype or "") == "" then
      if w == cur_win then
        fallback_win = w
      elseif fallback_win == nil then
        fallback_win = w
      end
    end
  end
end

if target_win ~= nil then
  pcall(vim.api.nvim_set_current_win, target_win)
else
  if fallback_win ~= nil then
    pcall(vim.api.nvim_set_current_win, fallback_win)
  end
  pcall(vim.api.nvim_set_current_buf, b)
end
if type(_G.__nvim_vblist_emit_state) == "function" then
  _G.__nvim_vblist_emit_state()
end
"#;
        self.exec_lua_notify(LUA, vec![Value::from(tab_id), Value::from(buf_id)])
    }

    /// Closes a tabpage safely (does nothing if it is the last remaining tabpage).
    pub fn close_tab(&self, tab_id: u64) -> Result<()> {
        const LUA: &str = r#"
local t = ...
if vim.api.nvim_tabpage_is_valid(t) and #vim.api.nvim_list_tabpages() > 1 then
  local ok, nr = pcall(vim.api.nvim_tabpage_get_number, t)
  if ok and nr then
    pcall(vim.cmd, "tabclose " .. tostring(nr))
  end
end
"#;
        self.exec_lua_notify(LUA, vec![Value::from(tab_id)])
    }

    /// Closes a buffer from a tabpage. If any window in `tab_id` is displaying `buf_id` and
    /// `fallback_buf` is valid, switches that window to `fallback_buf` first so the editor pane
    /// is preserved. Deletes the buffer in Neovim when `delete_in_nvim` is true.
    pub fn close_tab_buffer(
        &self,
        tab_id: u64,
        buf_id: u64,
        fallback_buf: Option<u64>,
        delete_in_nvim: bool,
    ) -> Result<()> {
        const LUA: &str = r#"
local t, b, fb, del = ...
if vim.api.nvim_tabpage_is_valid(t) and fb ~= 0 and vim.api.nvim_buf_is_valid(fb) then
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(t)) do
    local ok_cfg, cfg = pcall(vim.api.nvim_win_get_config, w)
    if ok_cfg and (cfg.relative or "") == "" and vim.api.nvim_win_get_buf(w) == b then
      pcall(vim.api.nvim_win_set_buf, w, fb)
    end
  end
end
if del and vim.api.nvim_buf_is_valid(b) then
  pcall(vim.api.nvim_buf_delete, b, { force = false })
end
if type(_G.__nvim_vblist_emit_state) == "function" then
  _G.__nvim_vblist_emit_state()
end
"#;
        self.exec_lua_notify(
            LUA,
            vec![
                Value::from(tab_id),
                Value::from(buf_id),
                Value::from(fallback_buf.unwrap_or(0)),
                Value::from(delete_in_nvim),
            ],
        )
    }

    /// Reorders `tab_id` by `delta` positions (`-1` = up/left, `+1` = down/right) via `:tabmove`,
    /// preserving the previously active tabpage and triggering an immediate state push.
    pub fn move_tab(&self, tab_id: u64, delta: isize) -> Result<()> {
        if delta == 0 {
            return Ok(());
        }
        const LUA: &str = r#"
local t, delta = ...
if not vim.api.nvim_tabpage_is_valid(t) or delta == 0 then
  return
end
local prev = vim.api.nvim_get_current_tabpage()
pcall(vim.api.nvim_set_current_tabpage, t)
local arg = delta > 0 and ("+" .. tostring(delta)) or tostring(delta)
pcall(vim.cmd, "tabmove " .. arg)
if prev ~= t and vim.api.nvim_tabpage_is_valid(prev) then
  pcall(vim.api.nvim_set_current_tabpage, prev)
end
if type(_G.__nvim_vblist_emit_state) == "function" then
  _G.__nvim_vblist_emit_state()
end
"#;
        self.exec_lua_notify(LUA, vec![Value::from(tab_id), Value::from(delta as i64)])
    }

    fn exec_lua_notify(&self, code: &str, args: Vec<Value>) -> Result<()> {
        self.rpc
            .notify("nvim_exec_lua", vec![Value::from(code), Value::Array(args)])
    }

    /// Attempts to cleanly terminate and reap the Neovim child process.
    pub fn shutdown(&mut self) {
        let _ = self.rpc.notify("nvim_ui_detach", vec![]);
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

impl Drop for NvimSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::nvim::grid::GridState;

    async fn pump_until<F>(
        notify_rx: &mut mpsc::UnboundedReceiver<RpcNotification>,
        grid: &mut GridState,
        mut pred: F,
    ) -> bool
    where
        F: FnMut(&GridState) -> bool,
    {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            if pred(grid) {
                return true;
            }
            match tokio::time::timeout(Duration::from_millis(200), notify_rx.recv()).await {
                Ok(Some(notif)) => {
                    if notif.method == "redraw" {
                        grid.handle_redraw(&notif.params);
                    }
                }
                Ok(None) => return pred(grid),
                Err(_) => {}
            }
        }
        pred(grid)
    }

    fn row_text(grid: &GridState, row: usize) -> String {
        (0..grid.width)
            .filter_map(|c| grid.cell(row, c))
            .filter(|cell| !cell.is_continuation)
            .map(|cell| cell.text.as_str())
            .collect()
    }

    #[tokio::test]
    async fn embedded_nvim_attach_cjk_input_resize_and_quit() {
        let args = vec!["--clean".to_string()];
        let (nvim, mut notify_rx) = NvimSession::spawn(&args).expect("spawn nvim --embed");
        let mut grid = GridState::new(40, 10);

        nvim.ui_attach(40, 10).await.expect("ui_attach");

        // Wait for initial grid_resize & mode_info_set
        assert!(
            pump_until(&mut notify_rx, &mut grid, |g| {
                g.width == 40 && g.height == 10 && g.mode_info_enabled
            })
            .await,
            "expected initial grid_resize and mode_info_set"
        );

        // Type ASCII + CJK text and return to Normal mode
        nvim.input("iHello 世界<Esc>").expect("nvim_input");

        assert!(
            pump_until(&mut notify_rx, &mut grid, |g| {
                row_text(g, 0).starts_with("Hello 世界")
            })
            .await,
            "expected row 0 to start with 'Hello 世界', got: {:?}",
            row_text(&grid, 0)
        );

        // Verify CJK continuation cells right after '世' (col 6) and '界' (col 8)
        assert_eq!(grid.cell(0, 6).unwrap().text, "世");
        assert!(grid.cell(0, 7).unwrap().is_continuation);
        assert_eq!(grid.cell(0, 8).unwrap().text, "界");
        assert!(grid.cell(0, 9).unwrap().is_continuation);

        // Resize UI and confirm grid_resize event updates dimensions
        nvim.ui_try_resize(60, 20).expect("ui_try_resize");
        assert!(
            pump_until(&mut notify_rx, &mut grid, |g| g.width == 60 && g.height == 20).await,
            "expected grid to resize to 60x20, got {}x{}",
            grid.width,
            grid.height
        );

        // Quit Neovim cleanly via :q! and confirm RPC channel closes
        nvim.input(":q!<CR>").expect("quit command");
        let closed = tokio::time::timeout(Duration::from_secs(5), async {
            while notify_rx.recv().await.is_some() {}
        })
        .await;
        assert!(closed.is_ok(), "expected Neovim to close RPC channel on :q!");
    }

    #[tokio::test]
    async fn bridge_lua_pushes_tab_scoped_buffers_filters_plugins_and_commands() {
        use crate::sidebar::model::{SidebarItem, SidebarModel};

        let args = vec!["--clean".to_string(), "-n".to_string()];
        let (nvim, mut notify_rx) = NvimSession::spawn(&args).expect("spawn nvim --embed");

        nvim.ui_attach(60, 20).await.expect("ui_attach");
        let chan = nvim.inject_bridge().await.expect("inject_bridge");
        assert!(chan > 0);

        let mut model = SidebarModel::default();
        let mut received_toggle = false;

        // Helper to drain pending RPC notifications into `model`.
        async fn drain(
            notify_rx: &mut mpsc::UnboundedReceiver<RpcNotification>,
            model: &mut SidebarModel,
            received_toggle: &mut bool,
            wait_ms: u64,
        ) {
            let deadline = tokio::time::Instant::now() + Duration::from_millis(wait_ms);
            while tokio::time::Instant::now() < deadline {
                match tokio::time::timeout(Duration::from_millis(40), notify_rx.recv()).await {
                    Ok(Some(notif)) => match notif.method.as_str() {
                        "sidebar:state" => {
                            if let Some(val) = notif.params.first() {
                                model.apply_snapshot_value(val);
                            }
                        }
                        "sidebar:cmd"
                            if notif.params.first().and_then(|v| v.as_str()) == Some("toggle") =>
                        {
                            *received_toggle = true;
                        }
                        _ => {}
                    },
                    Ok(None) => break,
                    Err(_) => {}
                }
            }
        }

        // 1. Open foo.txt in Tab 1, then switch same window to bar.txt (foo.txt should remain in Tab 1).
        nvim.rpc()
            .request("nvim_command", vec![Value::from("edit /tmp/vblist_foo.txt")])
            .await
            .unwrap();
        drain(&mut notify_rx, &mut model, &mut received_toggle, 120).await;

        nvim.rpc()
            .request("nvim_command", vec![Value::from("edit /tmp/vblist_bar.txt")])
            .await
            .unwrap();
        drain(&mut notify_rx, &mut model, &mut received_toggle, 120).await;

        // 2. Open a simulated Neo-tree plugin split (buftype=nofile, nobuflisted, filetype=neo-tree).
        nvim.rpc()
            .request(
                "nvim_command",
                vec![Value::from(
                    "vnew | setlocal buftype=nofile nobuflisted filetype=neo-tree",
                )],
            )
            .await
            .unwrap();

        // 3. Open Tab 2 with tab2.txt and trigger :SidebarToggle.
        for cmd in ["tabnew /tmp/vblist_tab2.txt", "SidebarToggle"] {
            nvim.rpc()
                .request("nvim_command", vec![Value::from(cmd)])
                .await
                .unwrap();
        }
        drain(&mut notify_rx, &mut model, &mut received_toggle, 250).await;

        let items = model.items();
        let tab_count = items
            .iter()
            .filter(|i| matches!(i, SidebarItem::TabHeader { .. }))
            .count();
        let buf_names: Vec<String> = items
            .iter()
            .filter_map(|i| match i {
                SidebarItem::BufferEntry { buf_id, .. } => {
                    model.buffer(*buf_id).map(|b| b.display_name())
                }
                _ => None,
            })
            .collect();

        assert_eq!(tab_count, 2, "expected 2 tabs, items: {:?}", items);
        assert_eq!(
            buf_names,
            vec![
                "vblist_foo.txt".to_string(),
                "vblist_bar.txt".to_string(),
                "vblist_tab2.txt".to_string(),
            ],
            "expected foo & bar in Tab 1, tab2 in Tab 2, and neo-tree excluded"
        );
        assert!(received_toggle, "expected :SidebarToggle RPC notification");

        nvim.input(":qa!<CR>").unwrap();
    }

    #[tokio::test]
    async fn phase3_switch_close_tabmove_and_mouse_forwarding() {
        use crate::sidebar::model::SidebarModel;

        let args = vec!["--clean".to_string(), "-n".to_string()];
        let (nvim, mut notify_rx) = NvimSession::spawn(&args).expect("spawn nvim --embed");

        nvim.ui_attach(60, 20).await.expect("ui_attach");
        nvim.inject_bridge().await.expect("inject_bridge");

        // Setup: 2 tabs, tab 1 has 2 windows, plus 1 hidden buffer.
        for cmd in [
            "edit /tmp/vblist_p3_a.txt",
            "vsplit /tmp/vblist_p3_b.txt",
            "badd /tmp/vblist_p3_hidden.txt",
            "tabnew /tmp/vblist_p3_tab2.txt",
            "set mouse=a",
        ] {
            nvim.rpc()
                .request("nvim_command", vec![Value::from(cmd)])
                .await
                .unwrap();
        }

        let mut model = SidebarModel::default();
        let mut grid = GridState::new(60, 20);

        async fn wait_state<F>(
            notify_rx: &mut mpsc::UnboundedReceiver<RpcNotification>,
            grid: &mut GridState,
            model: &mut SidebarModel,
            mut pred: F,
        ) -> bool
        where
            F: FnMut(&SidebarModel, &GridState) -> bool,
        {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
            while tokio::time::Instant::now() < deadline {
                if pred(model, grid) {
                    return true;
                }
                match tokio::time::timeout(Duration::from_millis(200), notify_rx.recv()).await {
                    Ok(Some(notif)) => match notif.method.as_str() {
                        "redraw" => {
                            grid.handle_redraw(&notif.params);
                        }
                        "sidebar:state" => {
                            if let Some(val) = notif.params.first() {
                                model.apply_snapshot_value(val);
                            }
                        }
                        _ => {}
                    },
                    Ok(None) => return pred(model, grid),
                    Err(_) => {}
                }
            }
            pred(model, grid)
        }

        // Wait for initial 2 tabs.
        assert!(
            wait_state(&mut notify_rx, &mut grid, &mut model, |m, _| {
                m.items()
                    .iter()
                    .filter(|i| matches!(i, crate::sidebar::model::SidebarItem::TabHeader { .. }))
                    .count()
                    == 2
            })
            .await
        );

        let initial_tabs: Vec<u64> = model
            .items()
            .into_iter()
            .filter_map(|i| match i {
                crate::sidebar::model::SidebarItem::TabHeader { tab_id, .. } => Some(tab_id),
                _ => None,
            })
            .collect();
        assert_eq!(initial_tabs.len(), 2);
        let first_tab = initial_tabs[0];
        let second_tab = initial_tabs[1];

        // Move first tab down (+1) via :tabmove and verify Neovim reports reversed tab order.
        nvim.move_tab(first_tab, 1).expect("move_tab");
        assert!(
            wait_state(&mut notify_rx, &mut grid, &mut model, |m, _| {
                let tabs: Vec<u64> = m
                    .items()
                    .into_iter()
                    .filter_map(|i| match i {
                        crate::sidebar::model::SidebarItem::TabHeader { tab_id, .. } => {
                            Some(tab_id)
                        }
                        _ => None,
                    })
                    .collect();
                tabs == vec![second_tab, first_tab]
            })
            .await,
            "expected tab order to swap after move_tab"
        );

        // Switch active tab to first_tab via select_tab.
        nvim.select_tab(first_tab).expect("select_tab");
        assert!(
            wait_state(&mut notify_rx, &mut grid, &mut model, |m, _| {
                m.current_tab_id == first_tab
            })
            .await,
            "expected current_tab_id to become first_tab"
        );

        // Close second_tab via close_tab and confirm only 1 tab remains.
        nvim.close_tab(second_tab).expect("close_tab");
        assert!(
            wait_state(&mut notify_rx, &mut grid, &mut model, |m, _| {
                m.items()
                    .iter()
                    .filter(|i| matches!(i, crate::sidebar::model::SidebarItem::TabHeader { .. }))
                    .count()
                    == 1
            })
            .await,
            "expected 1 tab remaining after close_tab"
        );

        // Verify mouse forwarding works (type 3 lines, click row 2 col 3, cursor moves to row 2).
        nvim.input("i12345<CR>67890<CR>abcde<Esc>gg").expect("type lines");
        assert!(
            wait_state(&mut notify_rx, &mut grid, &mut model, |_, g| {
                g.cursor_row == 0
            })
            .await
        );
        nvim.input_mouse("left", "press", "", 0, 2, 3)
            .expect("mouse press");
        nvim.input_mouse("left", "release", "", 0, 2, 3)
            .expect("mouse release");
        assert!(
            wait_state(&mut notify_rx, &mut grid, &mut model, |_, g| {
                g.cursor_row == 2
            })
            .await,
            "expected mouse click to move Neovim cursor to row 2, got {}",
            grid.cursor_row
        );

        nvim.input(":qa!<CR>").unwrap();
    }

    #[tokio::test]
    async fn phase4_diagnostics_push_and_git_refresh_notification() {
        let args = vec!["--clean".to_string()];
        let (nvim, mut notify_rx) = NvimSession::spawn(&args).expect("spawn nvim --embed");
        nvim.ui_attach(80, 24).await.expect("nvim_ui_attach");
        nvim.inject_bridge().await.expect("inject bridge.lua");

        // Verify NVIM_VBLIST_CLIENT=1 is exposed to init.lua / Lua runtime.
        let env_val = nvim
            .rpc()
            .request(
                "nvim_exec_lua",
                vec![Value::from("return vim.env.NVIM_VBLIST_CLIENT"), Value::Array(vec![])],
            )
            .await
            .expect("query vim.env.NVIM_VBLIST_CLIENT");
        assert_eq!(env_val.as_str(), Some("1"));

        let mut model = crate::sidebar::model::SidebarModel::default();

        // Wait for initial sidebar:state.
        let got_init = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:state"
                    && let Some(val) = notif.params.first()
                    && model.apply_snapshot_value(val)
                    && model.current_buf_id > 0
                {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(got_init, "expected initial sidebar:state");

        // Publish 2 ERROR and 1 WARN diagnostics on the current buffer via vim.diagnostic.set.
        let cur_buf = model.current_buf_id;
        nvim.rpc()
            .request(
                "nvim_exec_lua",
                vec![
                    Value::from(
                        r#"
local buf = ...
local ns = vim.api.nvim_create_namespace("vblist_test_diag")
vim.diagnostic.set(ns, buf, {
  { lnum = 0, col = 0, severity = vim.diagnostic.severity.ERROR, message = "err1" },
  { lnum = 0, col = 1, severity = vim.diagnostic.severity.ERROR, message = "err2" },
  { lnum = 0, col = 2, severity = vim.diagnostic.severity.WARN,  message = "warn1" },
})
"#,
                    ),
                    Value::Array(vec![Value::from(cur_buf)]),
                ],
            )
            .await
            .expect("set diagnostics");

        let got_diags = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:state"
                    && let Some(val) = notif.params.first()
                    && model.apply_snapshot_value(val)
                    && let Some(b) = model.buffer(cur_buf)
                    && b.diag_error == 2
                    && b.diag_warn == 1
                {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(got_diags, "expected diag_error=2 and diag_warn=1 in sidebar:state");

        // Trigger DirChanged to verify sidebar:git_refresh notification is emitted.
        nvim.rpc()
            .request("nvim_command", vec![Value::from("cd .")])
            .await
            .expect("cd .");

        let got_git_refresh = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:git_refresh" {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(got_git_refresh, "expected sidebar:git_refresh notification on DirChanged");

        nvim.input(":qa!<CR>").unwrap();
    }

    #[tokio::test]
    async fn bridge_lua_syncs_colorscheme_and_custom_highlight_overrides() {
        use ratatui::style::Color;

        use crate::config::NvimColorPalette;

        let args = vec!["--clean".to_string(), "-n".to_string()];
        let (nvim, mut notify_rx) = NvimSession::spawn(&args).expect("spawn nvim --embed");

        nvim.ui_attach(60, 20).await.expect("ui_attach");
        nvim.inject_bridge().await.expect("inject_bridge");

        // 1. Initial sidebar:colors notification should arrive immediately after injection.
        let initial = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:colors"
                    && let Some(val) = notif.params.first()
                    && let Some(palette) = NvimColorPalette::from_rpc_value(val)
                {
                    return Some(palette);
                }
            }
            None
        })
        .await
        .ok()
        .flatten();
        assert!(initial.is_some(), "expected initial sidebar:colors notification");

        // 2. Enable termguicolors, set custom highlights (including CursorLine matching Normal bg
        //    to verify active_bg falls back to Visual), and fire ColorScheme.
        nvim.rpc()
            .request(
                "nvim_exec_lua",
                vec![
                    Value::from(
                        r#"
vim.o.termguicolors = true
vim.api.nvim_set_hl(0, "NvimVblistBackground", {})
vim.api.nvim_set_hl(0, "NormalSB", {})
vim.api.nvim_set_hl(0, "NormalFloat", {})
vim.api.nvim_set_hl(0, "Normal", { fg = 0xddeeff, bg = 0x102030 })
vim.api.nvim_set_hl(0, "CursorLine", { bg = 0x102030 })
vim.api.nvim_set_hl(0, "Visual", { bg = 0x304050 })
vim.api.nvim_set_hl(0, "DiagnosticError", { fg = 0xff1122 })
vim.api.nvim_set_hl(0, "NvimVblistBorder", { fg = 0xabcdef })
vim.api.nvim_exec_autocmds("ColorScheme", {})
"#,
                    ),
                    Value::Array(vec![]),
                ],
            )
            .await
            .expect("apply custom highlights");

        let updated = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:colors"
                    && let Some(val) = notif.params.first()
                    && let Some(palette) = NvimColorPalette::from_rpc_value(val)
                    && palette.background == Some(Color::Rgb(0x10, 0x20, 0x30))
                {
                    return Some(palette);
                }
            }
            None
        })
        .await
        .ok()
        .flatten()
        .expect("expected updated sidebar:colors with RGB palette");

        assert_eq!(updated.active_bg, Some(Color::Rgb(0x30, 0x40, 0x50)));
        assert_eq!(updated.active_fg, Some(Color::Rgb(0xdd, 0xee, 0xff)));
        assert_eq!(updated.diag_error, Some(Color::Rgb(0xff, 0x11, 0x22)));
        assert_eq!(updated.border, Some(Color::Rgb(0xab, 0xcd, 0xef)));

        // 3. Switching off termguicolors triggers OptionSet and switches to indexed/reset colors.
        nvim.rpc()
            .request(
                "nvim_exec_lua",
                vec![
                    Value::from(
                        r#"
vim.api.nvim_set_hl(0, "Normal", { ctermfg = 15, ctermbg = 235 })
vim.o.termguicolors = false
"#,
                    ),
                    Value::Array(vec![]),
                ],
            )
            .await
            .expect("disable termguicolors");

        let indexed = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:colors"
                    && let Some(val) = notif.params.first()
                    && let Some(palette) = NvimColorPalette::from_rpc_value(val)
                    && palette.background == Some(Color::Indexed(235))
                {
                    return Some(palette);
                }
            }
            None
        })
        .await
        .ok()
        .flatten();
        assert!(
            indexed.is_some(),
            "expected sidebar:colors with Color::Indexed(235) after termguicolors=false"
        );

        nvim.input(":qa!<CR>").unwrap();
    }

    #[tokio::test]
    async fn bridge_lua_tracks_buffer_modified_changes() {
        use crate::sidebar::model::SidebarModel;

        let args = vec!["--clean".to_string(), "-n".to_string()];
        let (nvim, mut notify_rx) = NvimSession::spawn(&args).expect("spawn nvim --embed");

        nvim.ui_attach(60, 20).await.expect("ui_attach");
        nvim.inject_bridge().await.expect("inject_bridge");

        let mut model = SidebarModel::default();

        // Wait for initial unmodified buffer state.
        let got_init = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:state"
                    && let Some(val) = notif.params.first()
                    && model.apply_snapshot_value(val)
                    && let Some(buf) = model.buffer(model.current_buf_id)
                    && !buf.modified
                {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(got_init, "expected initial unmodified buffer state");

        let cur_buf = model.current_buf_id;

        // Modify buffer content and verify sidebar:state pushes modified=true.
        nvim.input("ihello<Esc>").expect("edit buffer");
        let got_modified = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:state"
                    && let Some(val) = notif.params.first()
                    && model.apply_snapshot_value(val)
                    && let Some(buf) = model.buffer(cur_buf)
                    && buf.modified
                {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(got_modified, "expected modified=true after editing buffer");

        // Undo edit and verify sidebar:state pushes modified=false.
        nvim.input("u").expect("undo edit");
        let got_unmodified = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(notif) = notify_rx.recv().await {
                if notif.method == "sidebar:state"
                    && let Some(val) = notif.params.first()
                    && model.apply_snapshot_value(val)
                    && let Some(buf) = model.buffer(cur_buf)
                    && !buf.modified
                {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(got_unmodified, "expected modified=false after undo");

        nvim.input(":qa!<CR>").unwrap();
    }
}
