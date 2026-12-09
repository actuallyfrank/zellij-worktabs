//! [`Vcs`] over the git CLI: `git -C <dir> …`.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use worktabs_core::ports::{PortError, UpstreamInfo, Upstreams, Vcs};

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("cannot run git: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("`git {cmd}` in {dir} failed: {stderr}")]
    Failed {
        cmd: String,
        dir: String,
        stderr: String,
    },
}

impl From<GitError> for PortError {
    fn from(e: GitError) -> Self {
        PortError(e.to_string())
    }
}

/// The git CLI.
#[derive(Debug, Clone)]
pub struct Git {
    bin: PathBuf,
}

impl Default for Git {
    fn default() -> Self {
        Self {
            bin: PathBuf::from("git"),
        }
    }
}

impl Git {
    pub fn new() -> Self {
        Self::default()
    }

    fn output<S: AsRef<OsStr>>(&self, dir: &Path, args: &[S]) -> Result<Output, GitError> {
        Ok(Command::new(&self.bin)
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()?)
    }

    fn failed<S: AsRef<OsStr>>(dir: &Path, args: &[S], out: &Output) -> GitError {
        let cmd = args
            .iter()
            .map(|a| a.as_ref().to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        GitError::Failed {
            cmd,
            dir: dir.display().to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        }
    }

    /// Runs git and returns stdout; a non-zero exit is an error.
    fn run<S: AsRef<OsStr>>(&self, dir: &Path, args: &[S]) -> Result<String, GitError> {
        let out = self.output(dir, args)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(Self::failed(dir, args, &out))
        }
    }

    /// Runs git for a yes/no answer: exit 0 is yes, exit 1 is no, anything else an error.
    fn test<S: AsRef<OsStr>>(&self, dir: &Path, args: &[S]) -> Result<bool, GitError> {
        let out = self.output(dir, args)?;
        match out.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(Self::failed(dir, args, &out)),
        }
    }

    /// Runs git and returns trimmed stdout when it exits 0.
    fn opt<S: AsRef<OsStr>>(&self, dir: &Path, args: &[S]) -> Option<String> {
        let out = self.output(dir, args).ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    /// `git --version` output.
    pub fn version(&self) -> Result<String, GitError> {
        let out = Command::new(&self.bin).arg("--version").output()?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    /// `git fetch --prune` in one repo.
    pub fn fetch(&self, repo: &Path) -> Result<(), GitError> {
        self.run(repo, &["fetch", "--prune", "--quiet"]).map(drop)
    }

    /// Fetches every repo in parallel; the results are in the order of `repos`.
    pub fn fetch_all(&self, repos: &[PathBuf]) -> Vec<Result<(), GitError>> {
        std::thread::scope(|s| {
            let handles: Vec<_> = repos
                .iter()
                .map(|r| s.spawn(move || self.fetch(r)))
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join().unwrap_or_else(|_| {
                        Err(GitError::Spawn(std::io::Error::other(
                            "fetch thread panicked",
                        )))
                    })
                })
                .collect()
        })
    }

    pub fn remove_worktree(&self, repo: &Path, path: &Path) -> Result<(), GitError> {
        self.run(
            repo,
            &[
                OsStr::new("worktree"),
                OsStr::new("remove"),
                path.as_os_str(),
            ],
        )
        .map(drop)
    }

    /// `git branch -D`: the caller has already checked the branch against the default branch.
    pub fn delete_branch(&self, repo: &Path, branch: &str) -> Result<(), GitError> {
        self.run(repo, &["branch", "-D", branch]).map(drop)
    }

    pub fn prune_worktrees(&self, repo: &Path) -> Result<(), GitError> {
        self.run(repo, &["worktree", "prune"]).map(drop)
    }
}

impl Vcs for Git {
    fn common_dir(&self, dir: &Path) -> Option<PathBuf> {
        self.opt(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map(PathBuf::from)
    }

    fn worktrees(&self, repo: &Path) -> Result<Vec<PathBuf>, PortError> {
        let out = self.run(repo, &["worktree", "list", "--porcelain"])?;
        Ok(out
            .lines()
            .filter_map(|l| l.strip_prefix("worktree "))
            .map(PathBuf::from)
            .collect())
    }

    fn branch_of(&self, worktree: &Path) -> Result<Option<String>, PortError> {
        let args = ["symbolic-ref", "--quiet", "--short", "HEAD"];
        let out = self.output(worktree, &args).map_err(PortError::from)?;
        match out.status.code() {
            Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())),
            Some(1) => Ok(None),
            _ => Err(Self::failed(worktree, &args, &out).into()),
        }
    }

    fn dirty_files(&self, worktree: &Path) -> Result<Vec<String>, PortError> {
        let out = self.run(worktree, &["status", "--porcelain"])?;
        Ok(out
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect())
    }

    fn origin_head(&self, repo: &Path) -> Option<String> {
        self.opt(
            repo,
            &[
                "symbolic-ref",
                "--quiet",
                "--short",
                "refs/remotes/origin/HEAD",
            ],
        )
    }

    fn ref_exists(&self, repo: &Path, rev: &str) -> bool {
        self.opt(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{rev}^{{commit}}"),
            ],
        )
        .is_some()
    }

    fn upstreams(&self, repo: &Path) -> Result<Upstreams, PortError> {
        let oids: HashMap<String, String> = self
            .run(
                repo,
                &[
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                    "refs/remotes",
                ],
            )?
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(r, o)| (r.to_owned(), o.to_owned()))
            .collect();
        let heads = self.run(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname:short)%00%(upstream)%00%(upstream:track)",
                "refs/heads",
            ],
        )?;
        Ok(heads
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\0');
                let (branch, upstream, track) = (f.next()?, f.next()?, f.next().unwrap_or(""));
                let upstream = (!upstream.is_empty()).then(|| upstream.to_owned());
                let gone = upstream.is_some() && track == "[gone]";
                let oid = upstream.as_ref().and_then(|u| oids.get(u)).cloned();
                Some((
                    branch.to_owned(),
                    UpstreamInfo {
                        upstream,
                        gone,
                        oid,
                    },
                ))
            })
            .collect())
    }

    fn is_ancestor(
        &self,
        repo: &Path,
        ancestor: &str,
        descendant: &str,
    ) -> Result<bool, PortError> {
        Ok(self.test(repo, &["merge-base", "--is-ancestor", ancestor, descendant])?)
    }

    fn merge_is_noop(&self, repo: &Path, base: &str, tip: &str) -> Result<bool, PortError> {
        let out = self
            .output(repo, &["merge-tree", "--write-tree", base, tip])
            .map_err(PortError::from)?;
        match out.status.code() {
            Some(0) => {
                let merged = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let base_tree = self.run(repo, &["rev-parse", &format!("{base}^{{tree}}")])?;
                Ok(merged.trim() == base_tree.trim())
            }
            // Conflicts: merging would change something.
            Some(1) => Ok(false),
            _ => Err(Self::failed(repo, &["merge-tree", "--write-tree", base, tip], &out).into()),
        }
    }
}
