use std::path::Path;
use std::sync::mpsc::{self, Receiver};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// Watches a vault directory for Markdown file changes and notifies the TUI.
pub struct VaultWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<()>,
}

impl VaultWatcher {
    /// Starts watching `root` recursively. Returns `None` if the OS watcher
    /// cannot be initialized so the TUI remains usable without live reload.
    pub fn start(root: &Path) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            let relevant_kind = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            );
            if !relevant_kind {
                return;
            }
            let touches_md = event.paths.iter().any(|p| {
                let is_git = p.components().any(|c| c.as_os_str() == ".git");
                let is_md = p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
                });
                !is_git && is_md
            });
            if touches_md {
                let _ = tx.send(());
            }
        })
        .ok()?;

        watcher.watch(root, RecursiveMode::Recursive).ok()?;
        Some(Self {
            _watcher: watcher,
            rx,
        })
    }

    /// Drains any pending change notifications, returning `true` if at least one arrived.
    pub fn drain_changed(&self) -> bool {
        let mut changed = false;
        while self.rx.try_recv().is_ok() {
            changed = true;
        }
        changed
    }
}
