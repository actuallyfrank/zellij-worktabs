//! In-memory fakes of the ports, for unit tests.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use crate::ports::{Fs, Mux, PaneInfo, PortError, Snapshot, Upstreams, Vcs};

/// A file tree of directories and files, with optional symlinked prefixes.
#[derive(Debug, Default)]
pub struct FakeFs {
    pub dirs: BTreeSet<PathBuf>,
    pub files: BTreeSet<PathBuf>,
    /// `(link, target)`: paths under `link` resolve to the same path under `target`.
    pub links: Vec<(PathBuf, PathBuf)>,
}

impl FakeFs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a directory and every ancestor.
    pub fn dir(mut self, p: &str) -> Self {
        self.add_dir(Path::new(p));
        self
    }

    pub fn add_dir(&mut self, p: &Path) {
        for a in p.ancestors() {
            if !a.as_os_str().is_empty() {
                self.dirs.insert(a.to_path_buf());
            }
        }
    }

    pub fn file(mut self, p: &str) -> Self {
        let p = Path::new(p);
        if let Some(parent) = p.parent() {
            self.add_dir(parent);
        }
        self.files.insert(p.to_path_buf());
        self
    }

    /// A git repo: a folder holding `.git`.
    pub fn repo(self, p: &str) -> Self {
        self.dir(&format!("{p}/.git"))
    }

    pub fn link(mut self, link: &str, target: &str) -> Self {
        self.links.push((link.into(), target.into()));
        self
    }

    fn resolve(&self, p: &Path) -> PathBuf {
        for (link, target) in &self.links {
            if let Ok(rest) = p.strip_prefix(link) {
                return target.join(rest);
            }
        }
        p.to_path_buf()
    }
}

impl Fs for FakeFs {
    fn exists(&self, p: &Path) -> bool {
        let p = self.resolve(p);
        self.dirs.contains(&p) || self.files.contains(&p)
    }

    fn is_dir(&self, p: &Path) -> bool {
        self.dirs.contains(&self.resolve(p))
    }

    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        let r = self.resolve(p);
        if self.dirs.contains(&r) || self.files.contains(&r) {
            Ok(r)
        } else {
            Err(io::Error::new(io::ErrorKind::NotFound, "no such path"))
        }
    }

    fn read_dir(&self, p: &Path) -> io::Result<Vec<PathBuf>> {
        let r = self.resolve(p);
        if !self.dirs.contains(&r) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no such dir"));
        }
        Ok(self
            .dirs
            .iter()
            .chain(self.files.iter())
            .filter(|c| c.parent() == Some(r.as_path()))
            .map(|c| p.join(c.file_name().unwrap_or_default()))
            .collect())
    }
}

/// A Zellij session given as a list of panes; counts snapshot calls.
#[derive(Debug, Default)]
pub struct FakeMux {
    pub panes: Vec<PaneInfo>,
    pub calls: Cell<usize>,
    pub fail: bool,
}

impl FakeMux {
    /// Panes given as `(pane_id, tab_id, tab_name)`; tab position follows tab id.
    pub fn new(panes: &[(u32, u32, &str)]) -> Self {
        let panes = panes
            .iter()
            .map(|&(id, tab_id, name)| PaneInfo {
                id,
                is_plugin: false,
                tab_id,
                tab_position: tab_id,
                tab_name: name.to_owned(),
                title: String::new(),
            })
            .collect();
        Self {
            panes,
            ..Self::default()
        }
    }
}

impl Mux for FakeMux {
    fn snapshot(&self) -> Result<Snapshot, PortError> {
        self.calls.set(self.calls.get() + 1);
        if self.fail {
            return Err(PortError("zellij failed".into()));
        }
        Ok(Snapshot::new(self.panes.clone()))
    }
}

/// Git facts given as tables.
#[derive(Debug, Default)]
pub struct FakeVcs {
    /// `(dir prefix, common dir)`: any dir under the prefix belongs to that repo.
    pub common: Vec<(PathBuf, PathBuf)>,
    pub worktrees: HashMap<PathBuf, Vec<PathBuf>>,
    pub branches: HashMap<PathBuf, String>,
    pub dirty: HashMap<PathBuf, Vec<String>>,
    pub origin_head: HashMap<PathBuf, String>,
    pub refs: HashSet<(PathBuf, String)>,
    pub upstreams: HashMap<PathBuf, Upstreams>,
    /// `(repo, ancestor, descendant)`.
    pub ancestry: HashSet<(PathBuf, String, String)>,
    /// `(repo, tip)` whose merge into the default branch changes nothing.
    pub noop: HashSet<(PathBuf, String)>,
}

impl FakeVcs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a repo and its worktrees (by path), so `common_dir` and `worktrees` answer.
    pub fn repo(mut self, repo: &str, worktrees: &[&str]) -> Self {
        let repo = PathBuf::from(repo);
        self.common.push((repo.clone(), repo.join(".git")));
        let mut all = vec![repo.clone()];
        all.extend(worktrees.iter().map(PathBuf::from));
        self.worktrees.insert(repo, all);
        self
    }
}

impl Vcs for FakeVcs {
    fn common_dir(&self, dir: &Path) -> Option<PathBuf> {
        self.common
            .iter()
            .find(|(prefix, _)| dir.starts_with(prefix))
            .map(|(_, c)| c.clone())
    }

    fn worktrees(&self, repo: &Path) -> Result<Vec<PathBuf>, PortError> {
        Ok(self.worktrees.get(repo).cloned().unwrap_or_default())
    }

    fn branch_of(&self, wt: &Path) -> Result<Option<String>, PortError> {
        Ok(self.branches.get(wt).cloned())
    }

    fn dirty_files(&self, wt: &Path) -> Result<Vec<String>, PortError> {
        Ok(self.dirty.get(wt).cloned().unwrap_or_default())
    }

    fn origin_head(&self, repo: &Path) -> Option<String> {
        self.origin_head.get(repo).cloned()
    }

    fn ref_exists(&self, repo: &Path, rev: &str) -> bool {
        self.refs.contains(&(repo.to_path_buf(), rev.to_owned()))
    }

    fn upstreams(&self, repo: &Path) -> Result<Upstreams, PortError> {
        Ok(self.upstreams.get(repo).cloned().unwrap_or_default())
    }

    fn is_ancestor(&self, repo: &Path, a: &str, d: &str) -> Result<bool, PortError> {
        Ok(a == d
            || self
                .ancestry
                .contains(&(repo.to_path_buf(), a.to_owned(), d.to_owned())))
    }

    fn merge_is_noop(&self, repo: &Path, _base: &str, tip: &str) -> Result<bool, PortError> {
        Ok(self.noop.contains(&(repo.to_path_buf(), tip.to_owned())))
    }
}
