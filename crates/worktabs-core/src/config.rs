//! Settings: built-in defaults, then the config file, then `WORKTABS_*`, then legacy `CW_*`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The worktree folder inside a repo when none is configured.
pub const DEFAULT_WORKTREE_DIR: &str = ".claude/worktrees";

/// A Zellij layout: the one built into the binary, or a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    Builtin,
    File(PathBuf),
}

/// A legacy environment variable and the name that replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyVar {
    pub old: &'static str,
    pub new: &'static str,
}

/// Legacy names honoured for one release.
pub const LEGACY_VARS: [LegacyVar; 3] = [
    LegacyVar {
        old: "CW_WORKSPACE",
        new: "WORKTABS_WORKSPACE",
    },
    LegacyVar {
        old: "CW_WORKTREE_LAYOUT",
        new: "WORKTABS_WORKTREE_LAYOUT",
    },
    LegacyVar {
        old: "CW_BIN_DIR",
        new: "WORKTABS_BIN_DIR",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The workspace folder, when set; otherwise it is derived from the working directory.
    pub workspace: Option<PathBuf>,
    /// Relative path of the worktree folder inside each repo.
    pub worktree_dir: PathBuf,
    pub worktree_layout: Layout,
    pub agent_layout: Layout,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            workspace: None,
            worktree_dir: PathBuf::from(DEFAULT_WORKTREE_DIR),
            worktree_layout: Layout::Builtin,
            agent_layout: Layout::Builtin,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Parse(String),
    #[error("worktree_dir must be a relative path, not {0:?}")]
    AbsoluteWorktreeDir(String),
    #[error("worktree_dir must not be empty")]
    EmptyWorktreeDir,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    workspace: Option<String>,
    worktree_dir: Option<String>,
    worktree_layout: Option<String>,
    agent_layout: Option<String>,
}

/// Reads an environment variable; an empty value counts as unset.
fn var(env: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    env(name).filter(|v| !v.is_empty())
}

/// `new` if set, else `old` (a legacy name).
fn var_or_legacy(
    env: &dyn Fn(&str) -> Option<String>,
    new: &str,
    old: Option<&str>,
) -> Option<String> {
    var(env, new).or_else(|| old.and_then(|o| var(env, o)))
}

/// Resolves the settings from the config file's text (if any) and the environment.
///
/// Paths are returned as written: `~` is expanded by [`Config::expand_home`].
pub fn resolve(
    file: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Config, ConfigError> {
    let file: FileConfig = match file {
        Some(text) => toml::from_str(text)
            .map_err(|e| ConfigError::Parse(e.to_string().trim_end().to_owned()))?,
        None => FileConfig::default(),
    };

    let workspace =
        var_or_legacy(env, "WORKTABS_WORKSPACE", Some("CW_WORKSPACE")).or(file.workspace);
    let worktree_dir = var(env, "WORKTABS_WORKTREE_DIR")
        .or(file.worktree_dir)
        .unwrap_or_else(|| DEFAULT_WORKTREE_DIR.to_owned());
    let worktree_layout =
        var_or_legacy(env, "WORKTABS_WORKTREE_LAYOUT", Some("CW_WORKTREE_LAYOUT"))
            .or(file.worktree_layout);
    let agent_layout = var(env, "WORKTABS_AGENT_LAYOUT").or(file.agent_layout);

    if worktree_dir.is_empty() {
        return Err(ConfigError::EmptyWorktreeDir);
    }
    if Path::new(&worktree_dir).has_root() || worktree_dir.starts_with('~') {
        return Err(ConfigError::AbsoluteWorktreeDir(worktree_dir));
    }

    let layout = |v: Option<String>| v.map_or(Layout::Builtin, |p| Layout::File(PathBuf::from(p)));
    Ok(Config {
        workspace: workspace.map(PathBuf::from),
        worktree_dir: PathBuf::from(worktree_dir),
        worktree_layout: layout(worktree_layout),
        agent_layout: layout(agent_layout),
    })
}

/// The legacy variables that are set, for `worktabs doctor` to warn about.
pub fn legacy_vars_in_use(env: &dyn Fn(&str) -> Option<String>) -> Vec<LegacyVar> {
    LEGACY_VARS
        .into_iter()
        .filter(|l| var(env, l.old).is_some())
        .collect()
}

/// Where the config file lives: `WORKTABS_CONFIG`, else `$XDG_CONFIG_HOME/worktabs/config.toml`,
/// else `~/.config/worktabs/config.toml`.
pub fn config_path(env: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = var(env, "WORKTABS_CONFIG") {
        return Some(expand_tilde(&p, home));
    }
    if let Some(xdg) = var(env, "XDG_CONFIG_HOME") {
        return Some(PathBuf::from(xdg).join("worktabs/config.toml"));
    }
    home.map(|h| h.join(".config/worktabs/config.toml"))
}

/// Expands a leading `~` or `~/` to `home`. Other paths are returned unchanged.
pub fn expand_tilde(path: &str, home: Option<&Path>) -> PathBuf {
    match (path, home) {
        ("~", Some(h)) => h.to_path_buf(),
        (p, Some(h)) if p.starts_with("~/") => h.join(&p[2..]),
        (p, _) => PathBuf::from(p),
    }
}

impl Config {
    /// Expands `~` in every path setting.
    pub fn expand_home(mut self, home: Option<&Path>) -> Self {
        let exp = |p: &Path| expand_tilde(&p.to_string_lossy(), home);
        self.workspace = self.workspace.as_deref().map(exp);
        for layout in [&mut self.worktree_layout, &mut self.agent_layout] {
            if let Layout::File(p) = layout {
                *p = exp(p);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k| map.get(k).cloned()
    }

    fn ok(file: Option<&str>, pairs: &[(&str, &str)]) -> Config {
        resolve(file, &env(pairs)).expect("valid config")
    }

    #[test]
    fn no_config_file_gives_defaults() {
        assert_eq!(ok(None, &[]), Config::default());
        assert_eq!(
            Config::default().worktree_dir,
            Path::new(".claude/worktrees")
        );
    }

    #[test]
    fn explicit_config_path() {
        let e = env(&[
            ("WORKTABS_CONFIG", "/tmp/worktabs.toml"),
            ("XDG_CONFIG_HOME", "/x"),
        ]);
        assert_eq!(
            config_path(&e, Some(Path::new("/h"))),
            Some(PathBuf::from("/tmp/worktabs.toml"))
        );
    }

    #[test]
    fn default_config_paths() {
        let e = env(&[("XDG_CONFIG_HOME", "/x")]);
        assert_eq!(
            config_path(&e, Some(Path::new("/h"))),
            Some(PathBuf::from("/x/worktabs/config.toml"))
        );
        let e = env(&[("XDG_CONFIG_HOME", "")]);
        assert_eq!(
            config_path(&e, Some(Path::new("/h"))),
            Some(PathBuf::from("/h/.config/worktabs/config.toml"))
        );
    }

    #[test]
    fn custom_worktree_folder() {
        assert_eq!(
            ok(Some("worktree_dir = \".worktrees\""), &[]).worktree_dir,
            Path::new(".worktrees")
        );
    }

    #[test]
    fn custom_layout_expands_home() {
        let c = ok(Some("worktree_layout = \"~/layouts/wt.kdl\""), &[])
            .expand_home(Some(Path::new("/h")));
        assert_eq!(
            c.worktree_layout,
            Layout::File(PathBuf::from("/h/layouts/wt.kdl"))
        );
        assert_eq!(c.agent_layout, Layout::Builtin);
    }

    #[test]
    fn env_beats_file() {
        let c = ok(
            Some("worktree_dir = \".worktrees\""),
            &[("WORKTABS_WORKTREE_DIR", ".wt")],
        );
        assert_eq!(c.worktree_dir, Path::new(".wt"));
    }

    #[test]
    fn every_env_override() {
        let c = ok(
            Some("workspace = \"/f\"\nagent_layout = \"/f.kdl\""),
            &[
                ("WORKTABS_WORKSPACE", "/w"),
                ("WORKTABS_WORKTREE_LAYOUT", "/wt.kdl"),
                ("WORKTABS_AGENT_LAYOUT", "/a.kdl"),
            ],
        );
        assert_eq!(c.workspace, Some(PathBuf::from("/w")));
        assert_eq!(c.worktree_layout, Layout::File(PathBuf::from("/wt.kdl")));
        assert_eq!(c.agent_layout, Layout::File(PathBuf::from("/a.kdl")));
    }

    #[test]
    fn empty_env_counts_as_unset() {
        let c = ok(
            Some("worktree_dir = \".worktrees\""),
            &[("WORKTABS_WORKTREE_DIR", "")],
        );
        assert_eq!(c.worktree_dir, Path::new(".worktrees"));
    }

    #[test]
    fn old_variable_still_set() {
        let e = env(&[("CW_WORKSPACE", "~/work")]);
        let c = resolve(None, &e)
            .expect("valid")
            .expand_home(Some(Path::new("/h")));
        assert_eq!(c.workspace, Some(PathBuf::from("/h/work")));
        assert_eq!(legacy_vars_in_use(&e), vec![LEGACY_VARS[0]]);
        assert_eq!(LEGACY_VARS[0].new, "WORKTABS_WORKSPACE");
    }

    #[test]
    fn both_set_new_wins() {
        let c = ok(
            None,
            &[("CW_WORKSPACE", "~/a"), ("WORKTABS_WORKSPACE", "~/b")],
        );
        assert_eq!(c.workspace, Some(PathBuf::from("~/b")));
    }

    #[test]
    fn legacy_layout_variable() {
        let c = ok(None, &[("CW_WORKTREE_LAYOUT", "/old.kdl")]);
        assert_eq!(c.worktree_layout, Layout::File(PathBuf::from("/old.kdl")));
    }

    #[test]
    fn workspace_setting() {
        let c = ok(Some("workspace = \"~/work\""), &[]).expand_home(Some(Path::new("/h")));
        assert_eq!(c.workspace, Some(PathBuf::from("/h/work")));
    }

    #[test]
    fn unknown_key_is_named() {
        let err = resolve(Some("worktre_dir = \"x\""), &env(&[])).expect_err("unknown key");
        assert!(err.to_string().contains("worktre_dir"), "{err}");
    }

    #[test]
    fn syntax_error() {
        assert!(matches!(
            resolve(Some("worktree_dir = "), &env(&[])),
            Err(ConfigError::Parse(_))
        ));
    }

    #[test]
    fn absolute_worktree_dir_rejected() {
        let err = resolve(Some("worktree_dir = \"/abs\""), &env(&[])).expect_err("absolute");
        assert_eq!(err, ConfigError::AbsoluteWorktreeDir("/abs".into()));
        assert!(resolve(None, &env(&[("WORKTABS_WORKTREE_DIR", "~/x")])).is_err());
    }
}
