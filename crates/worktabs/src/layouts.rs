//! The built-in layouts, and reading the configured ones.

use std::path::Path;

use worktabs_core::config::Layout;
use worktabs_zellij::LayoutSource;

/// nvim (left, 55%, focused) and lazygit (right), both in the worktree.
pub const WORKTREE: &str = include_str!("../../../layouts/worktree.kdl");
/// The agent on top (focused) and a shell below at 20%.
pub const AGENT: &str = include_str!("../../../layouts/agent.kdl");

/// Where Zellij gets `layout` from, given the built-in text.
pub fn source<'a>(layout: &'a Layout, builtin: &'a str) -> LayoutSource<'a> {
    match layout {
        Layout::Builtin => LayoutSource::Kdl(builtin),
        Layout::File(p) => LayoutSource::File(p),
    }
}

/// Checks that a configured layout file can be read.
pub fn check(layout: &Layout) -> Result<String, String> {
    match layout {
        Layout::Builtin => Ok("built in".to_owned()),
        Layout::File(p) => readable(p).map(|()| p.display().to_string()),
    }
}

fn readable(p: &Path) -> Result<(), String> {
    std::fs::read_to_string(p)
        .map(drop)
        .map_err(|e| format!("cannot read {}: {e}", p.display()))
}
