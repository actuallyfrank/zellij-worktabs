//! `worktabs`: Zellij tabs for the git worktrees an agent works in.

mod cli;
mod cmd;
mod env;
mod exec;
mod layouts;
mod lock;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, Cmd};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.cmd {
        // The hook never fails: it handles its own errors and always exits 0.
        Cmd::Hook { agent } => return cmd::hook::run(agent),
        Cmd::Tab { name } => cmd::tab::run(name.as_deref()),
        Cmd::Sync { name } => cmd::sync::run(name.as_deref()),
        Cmd::Done { yes, dry_run, name } => cmd::done::run(name.as_deref(), yes, dry_run),
        Cmd::Prune {
            dry_run,
            no_fetch,
            yes,
        } => cmd::prune::run(dry_run, !no_fetch, yes),
        Cmd::Doctor => cmd::doctor::run(),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("worktabs: {e:#}");
            ExitCode::FAILURE
        }
    }
}
