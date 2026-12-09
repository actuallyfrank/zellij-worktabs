//! `worktabs hook <agent>`: never blocks the agent.

use std::io::Read;
use std::process::ExitCode;

use anyhow::{Context, Result};
use worktabs_agent::{AgentHook, Claude};
use worktabs_core::plan::{plan_hook, Ctx};
use worktabs_git::Git;
use worktabs_zellij::Zellij;

use crate::cli::Agent;
use crate::env::{self, StdFs};
use crate::exec::Effects;

/// Always exits 0; every error goes to stderr.
pub fn run(agent: Agent) -> ExitCode {
    // Outside Zellij: nothing to do, and no Zellij call.
    let Some((session, pane)) = env::zellij_pane() else {
        return ExitCode::SUCCESS;
    };
    if let Err(e) = handle(agent, &session, pane) {
        eprintln!("worktabs: {e:#}");
    }
    ExitCode::SUCCESS
}

fn handle(agent: Agent, session: &str, pane: u32) -> Result<()> {
    let mut payload = String::new();
    std::io::stdin()
        .read_to_string(&mut payload)
        .context("cannot read the hook payload")?;
    let event = match agent {
        Agent::Claude => Claude.parse(&payload)?,
    };
    let config = env::load_config()?;
    let (zellij, git) = (Zellij::new(session), Git::new());
    let ctx = Ctx {
        config: &config,
        fs: &StdFs,
        vcs: &git,
    };
    let fx = Effects {
        zellij: Some(&zellij),
        git: &git,
    };
    super::plan_and_run_locked(session, &fx, || Ok(plan_hook(ctx, &zellij, &event, pane)?))?;
    Ok(())
}
