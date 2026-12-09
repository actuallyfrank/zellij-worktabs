//! `worktabs done [--yes] [--dry-run] [name]`.

use std::process::ExitCode;

use anyhow::{anyhow, Result};
use worktabs_core::plan::{feature_of_pane, plan_done, select_done, Ctx, DoneError};
use worktabs_core::workspace::{repo_names, resolve_workspace, workspace_repos};
use worktabs_git::Git;
use worktabs_zellij::Zellij;

use crate::env::{self, StdFs};
use crate::exec::{self, Answer, Effects};

const USAGE: &str = "usage: worktabs done [--yes] [--dry-run] <name>";

pub fn run(name: Option<&str>, yes: bool, dry_run: bool) -> Result<ExitCode> {
    let config = env::load_config()?;
    let cwd = env::cwd()?;
    let git = Git::new();
    let ctx = Ctx {
        config: &config,
        fs: &StdFs,
        vcs: &git,
    };
    let workspace = resolve_workspace(config.workspace.as_deref(), &cwd, &git, &StdFs);
    let zellij_pane = env::zellij_pane();
    let zellij = zellij_pane.as_ref().map(|(s, _)| Zellij::new(s));

    let name = match name {
        Some(n) => n.to_owned(),
        None => {
            let derived = zellij_pane
                .as_ref()
                .zip(super::snapshot(zellij.as_ref()))
                .and_then(|((_, pane), snap)| {
                    feature_of_pane(
                        &snap,
                        *pane,
                        &repo_names(&workspace_repos(&workspace, &StdFs)),
                    )
                });
            derived.ok_or_else(|| anyhow!(USAGE))?
        }
    };

    let wts = match select_done(ctx, &workspace, &name) {
        Ok(wts) => wts,
        Err(DoneError::Dirty(dirty)) => {
            for (repo, files) in &dirty {
                println!("{repo}: uncommitted changes");
                for f in files {
                    println!("    {f}");
                }
            }
            return Err(DoneError::Dirty(dirty).into());
        }
        Err(e) => return Err(e.into()),
    };

    let mut repos: Vec<_> = wts.iter().map(|w| w.repo.clone()).collect();
    repos.dedup();
    let recorded = super::record_and_fetch(&git, &repos, true);
    let snap = super::snapshot(zellij.as_ref());
    let plan = plan_done(ctx, &name, &wts, &recorded, snap.as_ref())?;

    for line in &plan.report {
        println!("{line}");
    }
    if dry_run {
        return Ok(ExitCode::SUCCESS);
    }
    if !yes && exec::confirm("Go ahead?") != Answer::Yes {
        println!("Nothing removed.");
        return Ok(ExitCode::SUCCESS);
    }
    let failed = exec::execute(
        &plan,
        &Effects {
            zellij: zellij.as_ref(),
            git: &git,
        },
    );
    for line in &plan.after {
        println!("{line}");
    }
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
