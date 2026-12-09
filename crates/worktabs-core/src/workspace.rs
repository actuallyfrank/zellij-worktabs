//! The workspace: the folder whose repos the commands search.

use std::path::{Path, PathBuf};

use crate::paths::{canonical, WorktreeRef};
use crate::ports::{Fs, Vcs};

/// Resolves the workspace for `dir`: the configured workspace when set; else, inside a repo or
/// one of its worktrees, the folder that holds the main repo; else `dir` itself.
pub fn resolve_workspace(
    configured: Option<&Path>,
    dir: &Path,
    vcs: &dyn Vcs,
    fs: &dyn Fs,
) -> PathBuf {
    if let Some(ws) = configured {
        return canonical(ws, fs);
    }
    if let Some(ws) = vcs
        .common_dir(dir)
        .as_deref()
        .and_then(Path::parent)
        .and_then(Path::parent)
    {
        return canonical(ws, fs);
    }
    canonical(dir, fs)
}

/// The git repos directly inside the workspace, sorted by path.
pub fn workspace_repos(workspace: &Path, fs: &dyn Fs) -> Vec<PathBuf> {
    let mut repos: Vec<PathBuf> = fs
        .read_dir(workspace)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| fs.is_dir(p) && fs.exists(&p.join(".git")))
        .collect();
    repos.sort();
    repos
}

/// The basenames of the workspace repos.
pub fn repo_names(repos: &[PathBuf]) -> Vec<String> {
    repos
        .iter()
        .filter_map(|r| r.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect()
}

/// Every worktree called `name` across the workspace repos whose folder exists.
pub fn worktrees_named(
    repos: &[PathBuf],
    worktree_dir: &Path,
    name: &str,
    fs: &dyn Fs,
) -> Vec<WorktreeRef> {
    repos
        .iter()
        .map(|r| WorktreeRef::new(r.clone(), name))
        .filter(|wt| fs.is_dir(&wt.path(worktree_dir)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{FakeFs, FakeVcs};

    fn setup() -> (FakeFs, FakeVcs) {
        let fs = FakeFs::new()
            .repo("/h/work/app")
            .repo("/h/work/api")
            .dir("/h/work/notes")
            .file("/h/work/readme.md")
            .dir("/h/work/app/.claude/worktrees/x/sub");
        let vcs = FakeVcs::new()
            .repo("/h/work/app", &["/h/work/app/.claude/worktrees/x"])
            .repo("/h/work/api", &[]);
        (fs, vcs)
    }

    fn ws(configured: Option<&str>, dir: &str) -> PathBuf {
        let (fs, vcs) = setup();
        resolve_workspace(configured.map(Path::new), Path::new(dir), &vcs, &fs)
    }

    #[test]
    fn configured_workspace_wins_everywhere() {
        // Covers WORKTABS_WORKSPACE, CW_WORKSPACE and the `workspace` setting: config::resolve
        // folds all three into `configured`.
        assert_eq!(
            ws(Some("/elsewhere"), "/h/work/app"),
            Path::new("/elsewhere")
        );
        assert_eq!(ws(Some("/elsewhere"), "/tmp"), Path::new("/elsewhere"));
    }

    #[test]
    fn from_the_workspace_folder() {
        assert_eq!(ws(None, "/h/work"), Path::new("/h/work"));
    }

    #[test]
    fn from_a_repo() {
        assert_eq!(ws(None, "/h/work/app"), Path::new("/h/work"));
    }

    #[test]
    fn from_a_worktree_or_its_subfolder() {
        assert_eq!(
            ws(None, "/h/work/app/.claude/worktrees/x"),
            Path::new("/h/work")
        );
        assert_eq!(
            ws(None, "/h/work/app/.claude/worktrees/x/sub"),
            Path::new("/h/work")
        );
    }

    #[test]
    fn repos_and_named_worktrees() {
        let (fs, _) = setup();
        let repos = workspace_repos(Path::new("/h/work"), &fs);
        assert_eq!(
            repos,
            vec![PathBuf::from("/h/work/api"), PathBuf::from("/h/work/app")]
        );
        assert_eq!(repo_names(&repos), vec!["api", "app"]);
        let found = worktrees_named(&repos, Path::new(".claude/worktrees"), "x", &fs);
        assert_eq!(found, vec![WorktreeRef::new("/h/work/app", "x")]);
    }
}
