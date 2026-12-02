use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::time::{Instant, Sleep};

const GIT_DEBOUNCE: Duration = Duration::from_millis(150);

/// Condensed Git working-tree / index status for a single file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitFileStatus {
    Modified,
    Added,
    Untracked,
}

impl GitFileStatus {
    /// Single-character badge displayed in the sidebar.
    pub fn badge(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Untracked => "?",
        }
    }
}

/// Snapshot of Git file statuses emitted by the background `GitWorker`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitStatusSnapshot {
    pub repo_root: Option<PathBuf>,
    pub statuses: HashMap<PathBuf, GitFileStatus>,
}

impl GitStatusSnapshot {
    /// Looks up the Git status for an absolute buffer path.
    /// Falls back to canonicalized path matching for symlinked directories (e.g. `/tmp` on macOS).
    pub fn status_for_path(&self, path: &str) -> Option<GitFileStatus> {
        if path.is_empty() || self.statuses.is_empty() {
            return None;
        }
        let p = Path::new(path);
        if let Some(&st) = self.statuses.get(p) {
            return Some(st);
        }
        if let Ok(canon) = std::fs::canonicalize(p)
            && let Some(&st) = self.statuses.get(&canon)
        {
            return Some(st);
        }
        None
    }
}

/// Handle used by the main event loop to schedule debounced Git status refreshes.
#[derive(Debug, Clone)]
pub struct GitWorkerHandle {
    req_tx: mpsc::UnboundedSender<PathBuf>,
}

impl GitWorkerHandle {
    /// Spawns a background Tokio task that debounces refresh requests and runs
    /// `git status --porcelain=v1 -z -uall` without blocking the UI thread.
    pub fn spawn() -> (Self, mpsc::UnboundedReceiver<GitStatusSnapshot>) {
        let (req_tx, req_rx) = mpsc::unbounded_channel();
        let (res_tx, res_rx) = mpsc::unbounded_channel();

        tokio::spawn(git_worker_loop(req_rx, res_tx));

        (Self { req_tx }, res_rx)
    }

    /// Requests a debounced Git status refresh for `cwd`.
    pub fn request_refresh(&self, cwd: impl Into<PathBuf>) {
        let path = cwd.into();
        if !path.as_os_str().is_empty() {
            let _ = self.req_tx.send(path);
        }
    }
}

async fn git_worker_loop(
    mut req_rx: mpsc::UnboundedReceiver<PathBuf>,
    res_tx: mpsc::UnboundedSender<GitStatusSnapshot>,
) {
    let mut pending_cwd: Option<PathBuf> = None;
    let mut debounce_timer: Option<std::pin::Pin<Box<Sleep>>> = None;
    let mut last_emitted: Option<GitStatusSnapshot> = None;

    loop {
        tokio::select! {
            maybe_cwd = req_rx.recv() => {
                match maybe_cwd {
                    Some(cwd) => {
                        pending_cwd = Some(cwd);
                        debounce_timer = Some(Box::pin(tokio::time::sleep_until(
                            Instant::now() + GIT_DEBOUNCE,
                        )));
                    }
                    None => break,
                }
            }
            _ = async {
                if let Some(timer) = debounce_timer.as_mut() {
                    timer.as_mut().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                debounce_timer = None;
                if let Some(cwd) = pending_cwd.take() {
                    let snapshot = query_git_status(&cwd).await;
                    if last_emitted.as_ref() != Some(&snapshot) {
                        last_emitted = Some(snapshot.clone());
                        if res_tx.send(snapshot).is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// Runs `git rev-parse --show-toplevel` and `git status --porcelain=v1 -z -uall` asynchronously.
pub async fn query_git_status(cwd: &Path) -> GitStatusSnapshot {
    let top_out = match Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .await
    {
        Ok(out) if out.status.success() => out,
        _ => return GitStatusSnapshot::default(),
    };

    let raw_root = String::from_utf8_lossy(&top_out.stdout).trim().to_string();
    if raw_root.is_empty() {
        return GitStatusSnapshot::default();
    }
    let repo_root = PathBuf::from(&raw_root);
    let canon_root = std::fs::canonicalize(&repo_root).ok();

    let status_out = match Command::new("git")
        .arg("-C")
        .arg(&repo_root)
        .args(["status", "--porcelain=v1", "-z", "-uall"])
        .output()
        .await
    {
        Ok(out) if out.status.success() => out,
        _ => {
            return GitStatusSnapshot {
                repo_root: Some(repo_root),
                statuses: HashMap::new(),
            };
        }
    };

    let mut statuses = parse_porcelain_z(&repo_root, &status_out.stdout);
    // Also index under canonicalized repo root if it differs (e.g. symlinked workdirs).
    if let Some(ref canon) = canon_root
        && canon != &repo_root
    {
        let extra = parse_porcelain_z(canon, &status_out.stdout);
        statuses.extend(extra);
    }

    GitStatusSnapshot {
        repo_root: Some(repo_root),
        statuses,
    }
}

/// Parses `git status --porcelain=v1 -z` output into absolute path -> `GitFileStatus`.
pub fn parse_porcelain_z(repo_root: &Path, bytes: &[u8]) -> HashMap<PathBuf, GitFileStatus> {
    let mut map = HashMap::new();
    let mut parts = bytes.split(|&b| b == 0).peekable();

    while let Some(entry) = parts.next() {
        if entry.len() < 4 || entry[2] != b' ' {
            continue;
        }
        let x = entry[0];
        let y = entry[1];
        let rel_path = String::from_utf8_lossy(&entry[3..]);

        // For renames/copies (`R` / `C` in X or Y), git emits the original path as the next NUL token.
        if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            let _ = parts.next();
        }

        if let Some(status) = classify_xy(x, y) {
            map.insert(repo_root.join(rel_path.as_ref()), status);
        }
    }

    map
}

fn classify_xy(x: u8, y: u8) -> Option<GitFileStatus> {
    if x == b'?' && y == b'?' {
        return Some(GitFileStatus::Untracked);
    }
    if x == b'!' && y == b'!' {
        return None;
    }
    // Working-tree modification takes precedence when both staged & modified.
    if matches!(y, b'M' | b'T' | b'D' | b'U' | b'R' | b'C') {
        return Some(GitFileStatus::Modified);
    }
    match x {
        b'A' => Some(GitFileStatus::Added),
        b'M' | b'T' | b'R' | b'C' | b'D' | b'U' => Some(GitFileStatus::Modified),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_z_including_renames_and_untracked() {
        let root = Path::new("/repo");
        let raw = b" M src/main.rs\0A  src/new.rs\0?? notes/todo.md\0R  src/after.rs\0src/before.rs\0AM src/staged_and_mod.rs\0";
        let map = parse_porcelain_z(root, raw);

        assert_eq!(
            map.get(&root.join("src/main.rs")),
            Some(&GitFileStatus::Modified)
        );
        assert_eq!(
            map.get(&root.join("src/new.rs")),
            Some(&GitFileStatus::Added)
        );
        assert_eq!(
            map.get(&root.join("notes/todo.md")),
            Some(&GitFileStatus::Untracked)
        );
        assert_eq!(
            map.get(&root.join("src/after.rs")),
            Some(&GitFileStatus::Modified)
        );
        assert!(!map.contains_key(&root.join("src/before.rs")));
        assert_eq!(
            map.get(&root.join("src/staged_and_mod.rs")),
            Some(&GitFileStatus::Modified)
        );
    }

    #[tokio::test]
    async fn queries_real_git_repo_statuses() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "nvim_vblist_git_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let run_git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&tmp_dir)
                .args(args)
                .env("GIT_AUTHOR_NAME", "Test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "Test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .status()
                .expect("run git");
            assert!(status.success(), "git {:?} failed", args);
        };

        run_git(&["init", "-q"]);
        let tracked = tmp_dir.join("tracked.rs");
        let added = tmp_dir.join("added.rs");
        let untracked = tmp_dir.join("untracked.rs");

        std::fs::write(&tracked, "fn main() {}\n").unwrap();
        run_git(&["add", "tracked.rs"]);
        run_git(&["commit", "-q", "-m", "init"]);

        // Modify tracked, stage added, leave untracked.
        std::fs::write(&tracked, "fn main() { println!(\"hi\"); }\n").unwrap();
        std::fs::write(&added, "pub fn x() {}\n").unwrap();
        run_git(&["add", "added.rs"]);
        std::fs::write(&untracked, "// new\n").unwrap();

        let snap = query_git_status(&tmp_dir).await;
        assert_eq!(
            snap.status_for_path(tracked.to_str().unwrap()),
            Some(GitFileStatus::Modified)
        );
        assert_eq!(
            snap.status_for_path(added.to_str().unwrap()),
            Some(GitFileStatus::Added)
        );
        assert_eq!(
            snap.status_for_path(untracked.to_str().unwrap()),
            Some(GitFileStatus::Untracked)
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
