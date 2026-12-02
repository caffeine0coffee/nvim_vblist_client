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

    /// Sends key input in Neovim key notation via `nvim_input`.
    pub fn input(&self, keys: &str) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        self.rpc.notify("nvim_input", vec![Value::from(keys)])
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
}
