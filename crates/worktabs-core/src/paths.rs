//! The worktree path convention: `<repo>/<worktree_dir>/<name>`.

use std::path::{Component, Path, PathBuf};

use crate::ports::Fs;
use crate::tabname;

/// A worktree, identified by its repo and folder name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorktreeRef {
    pub repo: PathBuf,
    pub name: String,
}

impl WorktreeRef {
    pub fn new(repo: impl Into<PathBuf>, name: impl Into<String>) -> Self {
        Self {
            repo: repo.into(),
            name: name.into(),
        }
    }

    /// The worktree folder: `<repo>/<worktree_dir>/<name>`.
    pub fn path(&self, worktree_dir: &Path) -> PathBuf {
        self.repo.join(worktree_dir).join(&self.name)
    }

    /// The tab name: `<repo basename>:<name>`.
    pub fn label(&self) -> String {
        tabname::label(&self.repo, &self.name)
    }
}

/// Removes `.` components and resolves `..` against the preceding component, without touching
/// the file system.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// The canonical form of a path, symlinks resolved; a path that does not exist is normalized as
/// given.
pub fn canonical(path: &Path, fs: &dyn Fs) -> PathBuf {
    fs.canonicalize(path).unwrap_or_else(|_| normalize(path))
}

/// The worktree a path lies in, matched by path components after canonicalizing.
pub fn worktree_of(path: &Path, worktree_dir: &Path, fs: &dyn Fs) -> Option<WorktreeRef> {
    match_components(&canonical(path, fs), worktree_dir)
}

/// Finds the last `<worktree_dir>` component sequence followed by one more component: that
/// component is the name, and what precedes the sequence is the repo.
fn match_components(path: &Path, worktree_dir: &Path) -> Option<WorktreeRef> {
    let comps: Vec<Component<'_>> = path.components().collect();
    let wd_norm = normalize(worktree_dir);
    let wd: Vec<Component<'_>> = wd_norm.components().collect();
    if wd.is_empty() || wd.iter().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let n = wd.len();
    (1..comps.len().saturating_sub(n))
        .rev()
        .find(|&i| comps[i..i + n] == wd[..] && matches!(comps[i + n], Component::Normal(_)))
        .and_then(|i| {
            let repo: PathBuf = comps[..i].iter().collect();
            let name = comps[i + n].as_os_str().to_str()?.to_owned();
            Some(WorktreeRef::new(repo, name))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeFs;

    const WD: &str = ".claude/worktrees";

    fn of(path: &str, wd: &str, fs: &FakeFs) -> Option<WorktreeRef> {
        worktree_of(Path::new(path), Path::new(wd), fs)
    }

    #[test]
    fn path_inside_a_worktree() {
        let fs = FakeFs::new();
        assert_eq!(
            of("/w/app/.claude/worktrees/login/src/main.go", WD, &fs),
            Some(WorktreeRef::new("/w/app", "login"))
        );
        assert_eq!(
            of("/w/app/.claude/worktrees/login", WD, &fs),
            Some(WorktreeRef::new("/w/app", "login"))
        );
        assert_eq!(
            of("/w/app/.claude/worktrees/login/", WD, &fs),
            Some(WorktreeRef::new("/w/app", "login"))
        );
    }

    #[test]
    fn path_outside_any_worktree() {
        let fs = FakeFs::new();
        assert_eq!(of("/w/app/src/main.go", WD, &fs), None);
        assert_eq!(of("/w/app/.claude/worktrees", WD, &fs), None);
        assert_eq!(of("/w/app/.claude/worktreesX/a", WD, &fs), None);
        assert_eq!(of("/w/app/x.claude/worktrees/a", WD, &fs), None);
    }

    #[test]
    fn symlinked_path() {
        let fs = FakeFs::new()
            .dir("/private/tmp/w/app/.claude/worktrees/login")
            .link("/tmp", "/private/tmp");
        let want = Some(WorktreeRef::new("/private/tmp/w/app", "login"));
        assert_eq!(of("/tmp/w/app/.claude/worktrees/login", WD, &fs), want);
        assert_eq!(
            of("/private/tmp/w/app/.claude/worktrees/login", WD, &fs),
            want
        );
    }

    #[test]
    fn missing_path_matched_as_given() {
        let fs = FakeFs::new().link("/tmp", "/private/tmp");
        assert_eq!(
            of("/tmp/w/app/./.claude/worktrees/gone/../gone", WD, &fs),
            Some(WorktreeRef::new("/tmp/w/app", "gone"))
        );
    }

    #[test]
    fn configured_folder() {
        let fs = FakeFs::new();
        assert_eq!(
            of("/w/app/.worktrees/login", ".worktrees", &fs),
            Some(WorktreeRef::new("/w/app", "login"))
        );
        assert_eq!(
            of("/w/app/.claude/worktrees/login", ".worktrees", &fs),
            None
        );
        assert_eq!(
            of("/w/app/a/b/login/x", "a/b", &fs),
            Some(WorktreeRef::new("/w/app", "login"))
        );
    }

    #[test]
    fn last_match_wins() {
        let fs = FakeFs::new();
        assert_eq!(
            of("/w/.claude/worktrees/a/.claude/worktrees/b/f", WD, &fs),
            Some(WorktreeRef::new("/w/.claude/worktrees/a", "b"))
        );
    }

    #[test]
    fn label_and_path() {
        let wt = WorktreeRef::new("/w/api", "login");
        assert_eq!(wt.label(), "api:login");
        assert_eq!(
            wt.path(Path::new(WD)),
            Path::new("/w/api/.claude/worktrees/login")
        );
    }
}
