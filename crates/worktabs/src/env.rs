//! The process environment: config loading, the file system, Zellij variables.

use std::io;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use worktabs_core::config::{self, Config};
use worktabs_core::ports::Fs;

/// The real file system.
#[derive(Debug, Clone, Copy)]
pub struct StdFs;

impl Fs for StdFs {
    fn exists(&self, p: &Path) -> bool {
        p.exists()
    }
    fn is_dir(&self, p: &Path) -> bool {
        p.is_dir()
    }
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        p.canonicalize()
    }
    fn read_dir(&self, p: &Path) -> io::Result<Vec<PathBuf>> {
        std::fs::read_dir(p)?.map(|e| e.map(|e| e.path())).collect()
    }
}

/// An environment variable; empty counts as unset.
pub fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn home() -> Option<PathBuf> {
    var("HOME").map(PathBuf::from)
}

/// The config file path, whether or not it exists.
pub fn config_path() -> Option<PathBuf> {
    config::config_path(&var, home().as_deref())
}

/// Reads the config file (if any) and the environment. Errors name the file.
pub fn load_config() -> Result<Config> {
    let path = config_path();
    let text = match &path {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", p.display())),
        },
        None => None,
    };
    let name = path
        .as_ref()
        .map_or_else(|| "environment".to_owned(), |p| p.display().to_string());
    let config = config::resolve(text.as_deref(), &var).map_err(|e| anyhow!("{name}: {e}"))?;
    Ok(config.expand_home(home().as_deref()))
}

/// The Zellij session and pane this process runs in, when both are set.
pub fn zellij_pane() -> Option<(String, u32)> {
    let session = var("ZELLIJ_SESSION_NAME")?;
    let pane = var("ZELLIJ_PANE_ID")?.parse().ok()?;
    Some((session, pane))
}

pub fn cwd() -> Result<PathBuf> {
    std::env::current_dir().context("cannot read the current directory")
}
