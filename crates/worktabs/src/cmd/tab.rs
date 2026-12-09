//! `worktabs tab [name]`: the agent tab.

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use anyhow::{anyhow, Result};
use worktabs_core::config::Layout;

use crate::env;
use crate::layouts;

pub fn run(name: Option<&str>) -> Result<ExitCode> {
    let config = env::load_config()?;
    let mut cmd = Command::new("zellij");
    let layout = |cmd: &mut Command| {
        match &config.agent_layout {
            Layout::Builtin => cmd.arg("--layout-string").arg(layouts::AGENT),
            Layout::File(p) => cmd.arg("--layout").arg(p),
        };
    };
    if env::var("ZELLIJ_SESSION_NAME").is_some() {
        cmd.args(["action", "new-tab"]);
        layout(&mut cmd);
        cmd.arg("--cwd").arg(env::cwd()?);
        if let Some(name) = name {
            cmd.arg("--name").arg(name);
        }
    } else {
        layout(&mut cmd);
    }
    // Only returns on failure.
    Err(anyhow!("cannot run zellij: {}", cmd.exec()))
}
