//! `worktabs sync [name]`.

use std::process::ExitCode;

use anyhow::{anyhow, Result};
use worktabs_core::plan::{plan_sync, Ctx};
use worktabs_core::ports::Mux;
use worktabs_git::Git;
use worktabs_zellij::Zellij;

use crate::env::{self, StdFs};
use crate::exec::Effects;

pub fn run(name: Option<&str>) -> Result<ExitCode> {
    let (session, pane) =
        env::zellij_pane().ok_or_else(|| anyhow!("run this inside a Zellij pane"))?;
    let config = env::load_config()?;
    let cwd = env::cwd()?;
    let (zellij, git) = (Zellij::new(&session), Git::new());
    let ctx = Ctx {
        config: &config,
        fs: &StdFs,
        vcs: &git,
    };
    let fx = Effects {
        zellij: Some(&zellij),
        git: &git,
    };
    let failed = super::plan_and_run_locked(&session, &fx, || {
        Ok(plan_sync(ctx, &zellij.snapshot()?, pane, name, &cwd)?)
    })?;
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
