//! [`Mux`] over the Zellij CLI: `zellij --session <S> action …`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use worktabs_core::ports::{Mux, PaneInfo, PortError, Snapshot};

#[derive(Debug, thiserror::Error)]
pub enum ZellijError {
    #[error("cannot run zellij: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("`{cmd}` failed ({status}): {stderr}")]
    Failed {
        cmd: String,
        status: String,
        stderr: String,
    },
    #[error("cannot read `zellij action list-panes -a -j` output ({version}): {msg}")]
    Parse { msg: String, version: String },
    #[error("`zellij action new-tab` printed {0:?}, not a tab id")]
    TabId(String),
}

impl From<ZellijError> for PortError {
    fn from(e: ZellijError) -> Self {
        PortError(e.to_string())
    }
}

/// Where a layout comes from.
#[derive(Debug, Clone, Copy)]
pub enum LayoutSource<'a> {
    File(&'a Path),
    /// KDL text, passed with `--layout-string`.
    Kdl(&'a str),
}

/// The fields of a `list-panes -a -j` entry that are used; others are ignored.
#[derive(Debug, Deserialize)]
struct RawPane {
    id: u32,
    is_plugin: bool,
    tab_id: u32,
    tab_position: u32,
    tab_name: String,
    #[serde(default)]
    title: String,
}

/// Parses `list-panes -a -j` output. On error, the message names the missing or wrong field.
pub fn parse_panes(json: &str) -> Result<Vec<PaneInfo>, serde_json::Error> {
    let raw: Vec<RawPane> = serde_json::from_str(json)?;
    Ok(raw
        .into_iter()
        .map(|p| PaneInfo {
            id: p.id,
            is_plugin: p.is_plugin,
            tab_id: p.tab_id,
            tab_position: p.tab_position,
            tab_name: p.tab_name,
            title: p.title,
        })
        .collect())
}

/// One Zellij session.
#[derive(Debug, Clone)]
pub struct Zellij {
    session: String,
    bin: PathBuf,
}

impl Zellij {
    pub fn new(session: impl Into<String>) -> Self {
        Self {
            session: session.into(),
            bin: PathBuf::from("zellij"),
        }
    }

    fn action(&self, args: &[OsString]) -> Result<String, ZellijError> {
        let out = Command::new(&self.bin)
            .arg("--session")
            .arg(&self.session)
            .arg("action")
            .args(args)
            .output()?;
        if !out.status.success() {
            let cmd = format!(
                "zellij action {}",
                args.first()
                    .map(|a| a.to_string_lossy())
                    .unwrap_or_default()
            );
            return Err(ZellijError::Failed {
                cmd,
                status: out.status.to_string(),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Every pane in every tab.
    pub fn panes(&self) -> Result<Vec<PaneInfo>, ZellijError> {
        let json = self.action(&["list-panes".into(), "-a".into(), "-j".into()])?;
        parse_panes(&json).map_err(|e| ZellijError::Parse {
            msg: e.to_string(),
            version: version(&self.bin),
        })
    }

    /// Opens a tab without taking focus, and returns its id.
    pub fn new_tab(
        &self,
        name: &str,
        cwd: &Path,
        layout: LayoutSource<'_>,
    ) -> Result<u32, ZellijError> {
        let mut args: Vec<OsString> = vec!["new-tab".into(), "--no-focus".into()];
        match layout {
            LayoutSource::File(p) => args.extend(["--layout".into(), p.into()]),
            LayoutSource::Kdl(k) => args.extend(["--layout-string".into(), k.into()]),
        }
        args.extend(["--name".into(), name.into(), "--cwd".into(), cwd.into()]);
        let out = self.action(&args)?;
        out.trim()
            .parse()
            .map_err(|_| ZellijError::TabId(out.trim().to_owned()))
    }

    pub fn rename_tab(&self, id: u32, name: &str) -> Result<(), ZellijError> {
        self.action(&[
            "rename-tab-by-id".into(),
            id.to_string().into(),
            name.into(),
        ])
        .map(drop)
    }

    pub fn close_tab(&self, id: u32) -> Result<(), ZellijError> {
        self.action(&["close-tab-by-id".into(), id.to_string().into()])
            .map(drop)
    }
}

impl Mux for Zellij {
    fn snapshot(&self) -> Result<Snapshot, PortError> {
        Ok(Snapshot::new(self.panes()?))
    }
}

/// `zellij --version`'s output, for error messages.
fn version(bin: &Path) -> String {
    Command::new(bin)
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "zellij version unknown".to_owned())
}

/// Parses `zellij --version` output (`zellij 0.46.1`) into `(major, minor, patch)`.
pub fn parse_version(out: &str) -> Option<(u32, u32, u32)> {
    let v = out
        .split_whitespace()
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut it = v
        .split(|c: char| !c.is_ascii_digit())
        .map(|n| n.parse::<u32>().ok());
    Some((
        it.next()??,
        it.next().flatten().unwrap_or(0),
        it.next().flatten().unwrap_or(0),
    ))
}
