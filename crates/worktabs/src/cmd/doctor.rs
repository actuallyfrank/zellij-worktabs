//! `worktabs doctor`: one line per check; non-zero when a required check fails.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::Result;
use worktabs_core::config::legacy_vars_in_use;
use worktabs_zellij::parse_version;

use crate::env;
use crate::layouts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Default)]
struct Report {
    failed: bool,
}

impl Report {
    fn line(&mut self, status: Status, text: impl AsRef<str>) {
        let tag = match status {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Fail => {
                self.failed = true;
                "FAIL"
            }
        };
        println!("{tag:<5} {}", text.as_ref());
    }
}

pub fn run() -> Result<ExitCode> {
    let mut r = Report::default();
    version(&mut r, "zellij", (0, 46), "for new-tab --no-focus");
    version(&mut r, "git", (2, 38), "for merge-tree --write-tree");
    for tool in ["nvim", "lazygit"] {
        match which(tool) {
            Some(p) => r.line(Status::Ok, format!("{tool} ({})", p.display())),
            None => r.line(Status::Fail, format!("{tool}: not found on PATH")),
        }
    }

    let path = env::config_path();
    let shown = path.as_ref().map_or_else(
        || "(no config path)".to_owned(),
        |p| p.display().to_string(),
    );
    match env::load_config() {
        Ok(config) => {
            let exists = path.as_deref().is_some_and(Path::exists);
            let note = if exists {
                ""
            } else {
                " (not present, using defaults)"
            };
            r.line(Status::Ok, format!("config {shown}{note}"));
            for (what, layout) in [
                ("worktree layout", &config.worktree_layout),
                ("agent layout", &config.agent_layout),
            ] {
                match layouts::check(layout) {
                    Ok(src) => r.line(Status::Ok, format!("{what}: {src}")),
                    Err(e) => r.line(Status::Fail, format!("{what}: {e}")),
                }
            }
        }
        Err(e) => r.line(Status::Fail, format!("config: {e:#}")),
    }

    for l in legacy_vars_in_use(&env::var) {
        r.line(
            Status::Warn,
            format!("{} is deprecated in favour of {}", l.old, l.new),
        );
    }

    match plugin_installed() {
        Some(true) => r.line(Status::Ok, "Claude Code plugin zellij-worktabs installed"),
        _ => r.line(
            Status::Warn,
            "Claude Code plugin zellij-worktabs is not installed: run install.sh",
        ),
    }

    Ok(if r.failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Checks that `tool --version` reports at least `min`.
fn version(r: &mut Report, tool: &str, min: (u32, u32), why: &str) {
    let out = match Command::new(tool).arg("--version").output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
        Err(_) => return r.line(Status::Fail, format!("{tool}: not found on PATH")),
    };
    let need = format!("{}.{} or later is required ({why})", min.0, min.1);
    match parse_version(&out) {
        Some((maj, min_, patch)) if (maj, min_) >= min => {
            r.line(Status::Ok, format!("{tool} {maj}.{min_}.{patch}"))
        }
        Some((maj, min_, patch)) => {
            r.line(Status::Fail, format!("{tool} {maj}.{min_}.{patch}: {need}"))
        }
        None => r.line(
            Status::Fail,
            format!("{tool}: cannot read version from {out:?}; {need}"),
        ),
    }
}

/// The first executable called `name` on the PATH.
fn which(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Whether Claude Code lists the plugin as installed; `None` when that cannot be read.
fn plugin_installed() -> Option<bool> {
    let dir = env::var("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| env::home().map(|h| h.join(".claude")))?;
    let text = std::fs::read_to_string(dir.join("plugins/installed_plugins.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let plugins = json.get("plugins").unwrap_or(&json);
    Some(plugins.get("zellij-worktabs@zellij-worktabs").is_some())
}
