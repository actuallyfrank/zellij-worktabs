//! `worktabs prune [--dry-run] [--no-fetch] [--yes]`.

use std::process::ExitCode;

use anyhow::Result;
use worktabs_core::plan::{plan_prune, prune_repos, Ctx};
use worktabs_core::workspace::resolve_workspace;
use worktabs_git::Git;
use worktabs_zellij::Zellij;

use crate::env::{self, StdFs};
use crate::exec::{self, Answer, Effects};

pub fn run(dry_run: bool, fetch: bool, yes: bool) -> Result<ExitCode> {
    let config = env::load_config()?;
    let git = Git::new();
    let ctx = Ctx {
        config: &config,
        fs: &StdFs,
        vcs: &git,
    };
    let workspace = resolve_workspace(config.workspace.as_deref(), &env::cwd()?, &git, &StdFs);
    println!("Workspace: {}", workspace.display());

    let repos = prune_repos(ctx, &workspace);
    let recorded = super::record_and_fetch(&git, &repos, fetch);
    let zellij = env::zellij_pane().map(|(s, _)| Zellij::new(s));
    let snap = if dry_run {
        None
    } else {
        super::snapshot(zellij.as_ref())
    };
    let p = plan_prune(ctx, &repos, &recorded, snap.as_ref())?;

    if p.total == 0 {
        println!("No worktrees found.");
        return Ok(ExitCode::SUCCESS);
    }
    for line in &p.plan.report {
        println!("{line}");
    }
    if p.removable == 0 || dry_run {
        return Ok(ExitCode::SUCCESS);
    }
    if !yes && exec::confirm(&format!("Remove these {} worktrees?", p.removable)) != Answer::Yes {
        println!("Nothing removed.");
        return Ok(ExitCode::SUCCESS);
    }
    let failed = exec::execute(
        &p.plan,
        &Effects {
            zellij: zellij.as_ref(),
            git: &git,
        },
    );
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
