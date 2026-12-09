//! Read-only views of the outside world. Adapters implement them; tests use in-memory fakes.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// An error from an adapter, with its context already in the message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PortError(pub String);

/// One pane, as the terminal multiplexer reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneInfo {
    pub id: u32,
    pub is_plugin: bool,
    pub tab_id: u32,
    pub tab_position: u32,
    pub tab_name: String,
    pub title: String,
}

/// One tab, derived from the panes in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabInfo {
    pub id: u32,
    pub name: String,
}

/// Every pane and tab of a session at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub panes: Vec<PaneInfo>,
}

impl Snapshot {
    pub fn new(panes: Vec<PaneInfo>) -> Self {
        Self { panes }
    }

    /// The tabs, in tab-bar order, each once.
    pub fn tabs(&self) -> Vec<TabInfo> {
        let mut seen: Vec<(u32, TabInfo)> = Vec::new();
        for p in &self.panes {
            if !seen.iter().any(|(_, t)| t.id == p.tab_id) {
                seen.push((
                    p.tab_position,
                    TabInfo {
                        id: p.tab_id,
                        name: p.tab_name.clone(),
                    },
                ));
            }
        }
        seen.sort_by_key(|(pos, t)| (*pos, t.id));
        seen.into_iter().map(|(_, t)| t).collect()
    }

    /// The tab a terminal pane is in.
    pub fn tab_of_pane(&self, pane_id: u32) -> Option<TabInfo> {
        self.panes
            .iter()
            .find(|p| !p.is_plugin && p.id == pane_id)
            .map(|p| TabInfo {
                id: p.tab_id,
                name: p.tab_name.clone(),
            })
    }

    /// The ids of the tabs with this exact name.
    pub fn tab_ids_named(&self, name: &str) -> Vec<u32> {
        self.tabs()
            .into_iter()
            .filter(|t| t.name == name)
            .map(|t| t.id)
            .collect()
    }
}

/// The terminal multiplexer (Zellij).
pub trait Mux {
    fn snapshot(&self) -> Result<Snapshot, PortError>;
}

/// The file system.
pub trait Fs {
    fn exists(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;
    /// The entries of a directory, in any order.
    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
}

/// A local branch's upstream, as `git for-each-ref` reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpstreamInfo {
    /// The upstream ref, e.g. `refs/remotes/origin/feat-x`; `None` when none is configured.
    pub upstream: Option<String>,
    /// The upstream is configured but its ref no longer exists (`[gone]`).
    pub gone: bool,
    /// The commit the upstream ref points at, when it exists.
    pub oid: Option<String>,
}

/// Upstream information per local branch name.
pub type Upstreams = HashMap<String, UpstreamInfo>;

/// The version control system (git).
pub trait Vcs {
    /// The absolute common git dir of the repo or worktree containing `dir`.
    fn common_dir(&self, dir: &Path) -> Option<PathBuf>;
    /// Every worktree of a repo, the main checkout included.
    fn worktrees(&self, repo: &Path) -> Result<Vec<PathBuf>, PortError>;
    /// The branch checked out in a worktree; `None` when detached.
    fn branch_of(&self, worktree: &Path) -> Result<Option<String>, PortError>;
    /// `git status --short` lines: uncommitted and untracked files.
    fn dirty_files(&self, worktree: &Path) -> Result<Vec<String>, PortError>;
    /// `origin/HEAD`'s target, short form (e.g. `origin/main`).
    fn origin_head(&self, repo: &Path) -> Option<String>;
    fn ref_exists(&self, repo: &Path, rev: &str) -> bool;
    fn upstreams(&self, repo: &Path) -> Result<Upstreams, PortError>;
    /// Whether `ancestor` is an ancestor of (or equal to) `descendant`.
    fn is_ancestor(&self, repo: &Path, ancestor: &str, descendant: &str)
        -> Result<bool, PortError>;
    /// Whether merging `tip` into `base` would leave `base`'s tree unchanged.
    fn merge_is_noop(&self, repo: &Path, base: &str, tip: &str) -> Result<bool, PortError>;
}
