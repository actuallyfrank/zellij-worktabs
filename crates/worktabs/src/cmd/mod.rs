//! The subcommands.

pub mod doctor;
pub mod done;
pub mod hook;
pub mod prune;
pub mod sync;
pub mod tab;

use std::path::PathBuf;

use anyhow::Result;
use worktabs_core::plan::{Plan, Recorded};
use worktabs_core::ports::{Mux, Snapshot, Vcs};
use worktabs_git::Git;
use worktabs_zellij::Zellij;

use crate::exec::{self, Effects};
use crate::lock;

/// Plans with `plan`, and when the plan opens tabs, plans again under the session's tab lock
/// before executing, so concurrent runs never open the same tab twice. On a lock timeout the
/// tabs are not opened. Returns the number of failed steps.
pub fn plan_and_run_locked(
    session: &str,
    fx: &Effects<'_>,
    plan: impl Fn() -> Result<Plan>,
) -> Result<usize> {
    let first = plan()?;
    if !first.opens_tabs() {
        return Ok(exec::execute(&first, fx));
    }
    match lock::acquire(session, lock::TIMEOUT)? {
        Some(_guard) => Ok(exec::execute(&plan()?, fx)),
        None => {
            eprintln!("worktabs: timed out waiting for the tab lock; not opening tabs this time");
            Ok(exec::execute(&first.without_opens(), fx))
        }
    }
}

/// Records each repo's upstreams, then fetches them all in parallel. A failed fetch is
/// reported and the local state used.
pub fn record_and_fetch(git: &Git, repos: &[PathBuf], fetch: bool) -> Recorded {
    let mut recorded = Recorded::new();
    for repo in repos {
        match git.upstreams(repo) {
            Ok(u) => {
                recorded.insert(repo.clone(), u);
            }
            Err(e) => eprintln!("worktabs: {e}"),
        }
    }
    if fetch {
        for (repo, result) in repos.iter().zip(git.fetch_all(repos)) {
            if result.is_err() {
                let name = repo.file_name().unwrap_or_default().to_string_lossy();
                eprintln!("{name}: fetch failed, using local state");
            }
        }
    }
    recorded
}

/// A snapshot of the current Zellij session, for closing tabs; `None` outside Zellij or when
/// Zellij cannot be reached (reported).
pub fn snapshot(zellij: Option<&Zellij>) -> Option<Snapshot> {
    let z = zellij?;
    match z.snapshot() {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("worktabs: {e}; tabs are not closed");
            None
        }
    }
}
