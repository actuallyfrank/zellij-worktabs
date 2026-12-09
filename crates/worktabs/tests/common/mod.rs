//! Helpers shared by the CLI and end-to-end tests.
#![allow(dead_code, unsafe_code)]

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Variables that would leak the developer's own setup into a test.
pub const SCRUB: &[&str] = &[
    "ZELLIJ",
    "ZELLIJ_PANE_ID",
    "ZELLIJ_SESSION_NAME",
    "WORKTABS_CONFIG",
    "WORKTABS_WORKSPACE",
    "WORKTABS_WORKTREE_DIR",
    "WORKTABS_WORKTREE_LAYOUT",
    "WORKTABS_AGENT_LAYOUT",
    "WORKTABS_BIN_DIR",
    "CW_WORKSPACE",
    "CW_WORKTREE_LAYOUT",
    "CW_BIN_DIR",
    "XDG_CONFIG_HOME",
    "CLAUDE_CONFIG_DIR",
];

/// Fixed git identity, and no user or system git config.
pub fn git_env(cmd: &mut Command) -> &mut Command {
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
}

pub fn git(dir: &Path, args: &[&str]) {
    let out = git_env(Command::new("git").arg("-C").arg(dir).args(args))
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A scratch HOME with an empty workspace.
pub struct Sandbox {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub ws: PathBuf,
}

impl Sandbox {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().canonicalize().expect("canonical");
        let home = root.join("home");
        let ws = root.join("ws");
        std::fs::create_dir_all(&home).expect("mkdir");
        std::fs::create_dir_all(&ws).expect("mkdir");
        Self {
            _tmp: tmp,
            root,
            home,
            ws,
        }
    }

    /// `ws/<name>`, a repo with one commit on `main`.
    pub fn repo(&self, name: &str) -> PathBuf {
        let repo = self.ws.join(name);
        git(&self.ws, &["init", "-q", "-b", "main", name]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
        repo
    }

    /// A worktree `<repo>/.claude/worktrees/<name>` on a new branch `<name>`.
    pub fn worktree(&self, repo: &Path, name: &str) -> PathBuf {
        git(
            repo,
            &[
                "worktree",
                "add",
                "-q",
                &format!(".claude/worktrees/{name}"),
                "-b",
                name,
            ],
        );
        repo.join(".claude/worktrees").join(name)
    }

    pub fn write_config(&self, text: &str) -> PathBuf {
        let p = self.home.join(".config/worktabs/config.toml");
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(&p, text).expect("write");
        p
    }

    /// `worktabs` with a clean environment, HOME in the sandbox, run in `ws`, and no
    /// controlling terminal (as when an agent runs it).
    pub fn worktabs(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_worktabs"));
        for v in SCRUB {
            cmd.env_remove(v);
        }
        git_env(&mut cmd)
            .args(args)
            .current_dir(&self.ws)
            .env("HOME", &self.home);
        // SAFETY: setsid is async-signal-safe; it only detaches the child from the terminal.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Run {
        Run::from(self.worktabs(args).output().expect("worktabs runs"))
    }

    /// A directory of fake executables, to put first on the PATH.
    pub fn fake_bin(&self, name: &str, script: &str) -> PathBuf {
        let dir = self.root.join("fakebin");
        std::fs::create_dir_all(&dir).expect("mkdir");
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{script}\n")).expect("write");
        let mut perms = std::fs::metadata(&p).expect("meta").permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
        std::fs::set_permissions(&p, perms).expect("chmod");
        dir
    }

    pub fn path_with(&self, dir: &Path) -> String {
        format!(
            "{}:{}",
            dir.display(),
            std::env::var("PATH").unwrap_or_default()
        )
    }
}

#[derive(Debug)]
pub struct Run {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl From<Output> for Run {
    fn from(o: Output) -> Self {
        Self {
            code: o.status.code(),
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        }
    }
}

/// Runs a prepared command.
pub fn output(cmd: &mut Command) -> Run {
    Run::from(cmd.output().expect("runs"))
}
