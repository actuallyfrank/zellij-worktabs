//! The command line.

use clap::{Parser, Subcommand, ValueEnum};

/// Zellij tabs for the git worktrees an agent works in.
///
/// Every worktree under <repo>/<worktree_dir>/<name> that the agent touches gets a tab named
/// <repo>:<name>, with nvim and lazygit, opened without taking focus.
#[derive(Debug, Parser)]
#[command(name = "worktabs", version, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Run as an agent's hook: reads the hook payload on stdin and always exits 0
    Hook {
        /// The agent whose payload is on stdin
        agent: Agent,
    },
    /// Open the agent tab (agent on top, a shell below) in the current directory
    Tab {
        /// Name of the new tab
        name: Option<String>,
    },
    /// Open the missing tabs of every worktree called <NAME> in the workspace
    Sync {
        /// Worktree name [default: the feature name of this tab]
        name: Option<String>,
    },
    /// Finish a feature: remove every worktree called <NAME> in the workspace
    Done {
        /// Don't ask before removing
        #[arg(long)]
        yes: bool,
        /// Only print what would be removed
        #[arg(long)]
        dry_run: bool,
        /// Worktree name [default: the feature name of this tab]
        name: Option<String>,
    },
    /// List every worktree in the workspace and remove the finished ones
    Prune {
        /// Only list
        #[arg(long)]
        dry_run: bool,
        /// Don't run `git fetch --prune` first
        #[arg(long)]
        no_fetch: bool,
        /// Don't ask before removing
        #[arg(long)]
        yes: bool,
    },
    /// Check dependencies, config, layouts and the Claude Code plugin
    Doctor,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Agent {
    /// Claude Code's PostToolUse hook
    Claude,
}
