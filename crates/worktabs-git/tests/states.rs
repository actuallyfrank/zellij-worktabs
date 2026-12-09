//! The git adapter against temporary repos with a bare remote, through the core classifier.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use worktabs_core::branch::BranchState;
use worktabs_core::config::Config;
use worktabs_core::paths::WorktreeRef;
use worktabs_core::plan::{classify_all, worktrees_in, Ctx, Recorded};
use worktabs_core::ports::{Fs, Vcs};
use worktabs_git::Git;

struct StdFs;

impl Fs for StdFs {
    fn exists(&self, p: &Path) -> bool {
        p.exists()
    }
    fn is_dir(&self, p: &Path) -> bool {
        p.is_dir()
    }
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        p.canonicalize()
    }
    fn read_dir(&self, p: &Path) -> io::Result<Vec<PathBuf>> {
        std::fs::read_dir(p)?.map(|e| e.map(|e| e.path())).collect()
    }
}

/// Runs git with a fixed identity and no user or system config.
fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Setup {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    other: PathBuf,
}

impl Setup {
    /// `ws/app` with a bare remote `origin.git`, and a second clone `other` that plays the
    /// server side (merging and deleting branches).
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().canonicalize().expect("canonical");
        let origin = root.join("origin.git");
        let repo = root.join("ws/app");
        std::fs::create_dir_all(&repo).expect("mkdir");
        git(&root, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("base.txt"), "base\n").expect("write");
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        git(
            &repo,
            &["remote", "add", "origin", origin.to_str().expect("utf8")],
        );
        git(&repo, &["push", "-q", "-u", "origin", "main"]);
        git(&repo, &["remote", "set-head", "origin", "main"]);
        git(
            &root,
            &["clone", "-q", origin.to_str().expect("utf8"), "other"],
        );
        Self {
            _tmp: tmp,
            repo,
            other: root.join("other"),
        }
    }

    fn wt(&self, name: &str) -> PathBuf {
        self.repo.join(".claude/worktrees").join(name)
    }

    /// A worktree with a new branch of the same name.
    fn add(&self, name: &str) -> PathBuf {
        git(
            &self.repo,
            &[
                "worktree",
                "add",
                "-q",
                &format!(".claude/worktrees/{name}"),
                "-b",
                name,
            ],
        );
        self.wt(name)
    }

    fn commit(&self, dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).expect("write");
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", file]);
    }

    /// On the server: squash `branch` into main and delete the branch.
    fn squash_and_delete(&self, branch: &str) {
        git(&self.other, &["pull", "-q", "--ff-only", "origin", "main"]);
        git(&self.other, &["fetch", "-q"]);
        git(
            &self.other,
            &["merge", "-q", "--squash", &format!("origin/{branch}")],
        );
        git(
            &self.other,
            &["commit", "-q", "-m", &format!("squash {branch}")],
        );
        git(&self.other, &["push", "-q", "origin", "main"]);
        git(&self.other, &["push", "-q", "origin", "--delete", branch]);
    }

    fn states(&self, recorded: &Recorded) -> Vec<(String, BranchState)> {
        let config = Config::default();
        let ctx = Ctx {
            config: &config,
            fs: &StdFs,
            vcs: &Git::new(),
        };
        let wts = worktrees_in(ctx, &self.repo).expect("worktrees");
        classify_all(ctx, &wts, recorded)
            .expect("classify")
            .into_iter()
            .map(|c| (c.wt.name, c.state))
            .collect()
    }

    fn record(&self) -> Recorded {
        [(
            self.repo.clone(),
            Git::new().upstreams(&self.repo).expect("upstreams"),
        )]
        .into()
    }
}

#[test]
fn every_branch_state() {
    let s = Setup::new();
    let g = Git::new();

    // merged: pushed, then merged into origin/main.
    let merged = s.add("merged");
    s.commit(&merged, "m.txt", "m\n");
    git(&merged, &["push", "-q", "-u", "origin", "merged"]);
    git(&s.repo, &["merge", "-q", "--ff-only", "merged"]);
    git(&s.repo, &["push", "-q", "origin", "main"]);

    // squash-merged gone: pushed, squash-merged and deleted on the server.
    let squashed = s.add("squashed");
    s.commit(&squashed, "s.txt", "s\n");
    git(&squashed, &["push", "-q", "-u", "origin", "squashed"]);
    s.squash_and_delete("squashed");

    // gone with unpushed commits: like squashed, but a commit was added locally after the push.
    let late = s.add("late");
    s.commit(&late, "l.txt", "l\n");
    git(&late, &["push", "-q", "-u", "origin", "late"]);
    s.squash_and_delete("late");
    s.commit(&late, "l2.txt", "more\n");

    // pushed, then deleted on the server without merging: all work is on the remote's last tip.
    let abandoned = s.add("abandoned");
    s.commit(&abandoned, "a.txt", "a\n");
    git(&abandoned, &["push", "-q", "-u", "origin", "abandoned"]);
    git(&s.other, &["push", "-q", "origin", "--delete", "abandoned"]);

    // empty: no commits. open: a local commit, never pushed. dirty: untracked file.
    s.add("empty");
    let open = s.add("open");
    s.commit(&open, "o.txt", "o\n");
    let dirty = s.add("dirty");
    std::fs::write(dirty.join("wip.txt"), "wip").expect("write");

    let recorded = s.record();
    assert!(g
        .fetch_all(std::slice::from_ref(&s.repo))
        .into_iter()
        .all(|r| r.is_ok()));

    use BranchState::*;
    assert_eq!(
        s.states(&recorded),
        vec![
            ("abandoned".into(), Gone),
            ("dirty".into(), Dirty),
            ("empty".into(), Empty),
            ("late".into(), Open),
            ("merged".into(), Merged),
            ("open".into(), Open),
            ("squashed".into(), Gone),
        ]
    );
}

#[test]
fn remote_pruned_earlier_content_already_merged() {
    let s = Setup::new();
    let wt = s.add("old");
    s.commit(&wt, "o.txt", "o\n");
    git(&wt, &["push", "-q", "-u", "origin", "old"]);
    s.squash_and_delete("old");
    // An earlier fetch pruned the remote branch, so nothing was recorded for it.
    Git::new().fetch(&s.repo).expect("fetch");
    let recorded = s.record();
    assert!(recorded[&s.repo]["old"].gone && recorded[&s.repo]["old"].oid.is_none());
    Git::new().fetch(&s.repo).expect("fetch");
    assert_eq!(s.states(&recorded), vec![("old".into(), BranchState::Gone)]);
}

#[test]
fn pruned_earlier_with_unmerged_work_is_open() {
    let s = Setup::new();
    let wt = s.add("x");
    s.commit(&wt, "x.txt", "x\n");
    git(&wt, &["push", "-q", "-u", "origin", "x"]);
    git(&s.other, &["push", "-q", "origin", "--delete", "x"]);
    Git::new().fetch(&s.repo).expect("fetch");
    assert_eq!(s.states(&s.record()), vec![("x".into(), BranchState::Open)]);
}

#[test]
fn facts_and_removal() {
    let s = Setup::new();
    let g = Git::new();
    let wt = s.add("feat");
    assert_eq!(g.common_dir(&wt), Some(s.repo.join(".git")));
    assert_eq!(g.branch_of(&wt).expect("branch"), Some("feat".into()));
    assert_eq!(g.origin_head(&s.repo).as_deref(), Some("origin/main"));
    assert!(g.ref_exists(&s.repo, "main") && !g.ref_exists(&s.repo, "nope"));
    std::fs::write(wt.join("f.txt"), "f").expect("write");
    assert_eq!(
        g.dirty_files(&wt).expect("status"),
        vec!["?? f.txt".to_owned()]
    );
    std::fs::remove_file(wt.join("f.txt")).expect("rm");
    git(&wt, &["checkout", "-q", "--detach"]);
    assert_eq!(g.branch_of(&wt).expect("branch"), None);
    git(&wt, &["checkout", "-q", "feat"]);

    g.remove_worktree(&s.repo, &wt).expect("remove");
    g.delete_branch(&s.repo, "feat").expect("delete");
    g.prune_worktrees(&s.repo).expect("prune");
    assert!(!wt.exists());
    assert!(!g.ref_exists(&s.repo, "feat"));
    let ctx = Ctx {
        config: &Config::default(),
        fs: &StdFs,
        vcs: &g,
    };
    assert_eq!(
        worktrees_in(ctx, &s.repo).expect("list"),
        Vec::<WorktreeRef>::new()
    );
}

#[test]
fn failed_fetch_is_reported() {
    let s = Setup::new();
    git(
        &s.repo,
        &["remote", "set-url", "origin", "/nonexistent/origin.git"],
    );
    let err = Git::new().fetch(&s.repo).expect_err("fails");
    assert!(err.to_string().contains("fetch --prune"), "{err}");
}
