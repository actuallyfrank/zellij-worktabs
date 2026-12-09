# configuration Specification

## Purpose
Defines where `worktabs` reads its settings from: an optional config file, the environment variables that override it, and the built-in defaults, so that every path and layout is set in one place.

## Requirements

### Requirement: Config file location
The system SHALL read an optional TOML file at `WORKTABS_CONFIG` when that is set, otherwise `$XDG_CONFIG_HOME/worktabs/config.toml`, otherwise `~/.config/worktabs/config.toml`. A missing file SHALL mean all defaults.

#### Scenario: No config file
- **WHEN** no config file exists
- **THEN** every setting has its default value

#### Scenario: Explicit path
- **WHEN** `WORKTABS_CONFIG=/tmp/worktabs.toml` is set
- **THEN** that file is read and the default location is ignored

### Requirement: Settings and defaults
The config SHALL support these keys:

| Key | Default |
|---|---|
| `workspace` | unset |
| `worktree_dir` | `.claude/worktrees` |
| `worktree_layout` | the built-in nvim + lazygit layout |
| `agent_layout` | the built-in Claude + shell layout |

`worktree_dir` SHALL be a relative path. A `~` at the start of a path value SHALL expand to the home directory.

#### Scenario: Custom worktree folder
- **WHEN** the config sets `worktree_dir = ".worktrees"`
- **THEN** worktrees are found at `<repo>/.worktrees/<name>`

#### Scenario: Custom layout
- **WHEN** the config sets `worktree_layout = "~/layouts/wt.kdl"`
- **THEN** new worktree tabs open with that file's layout

### Requirement: Environment overrides
`WORKTABS_WORKSPACE`, `WORKTABS_WORKTREE_DIR`, `WORKTABS_WORKTREE_LAYOUT` and `WORKTABS_AGENT_LAYOUT` SHALL override `workspace`, `worktree_dir`, `worktree_layout` and `agent_layout` respectively. An empty variable SHALL count as unset.

#### Scenario: Env beats file
- **WHEN** the config sets `worktree_dir = ".worktrees"` and `WORKTABS_WORKTREE_DIR=.wt` is set
- **THEN** worktrees are found at `<repo>/.wt/<name>`

### Requirement: Legacy environment names
For one release, `CW_WORKSPACE`, `CW_WORKTREE_LAYOUT` and `CW_BIN_DIR` SHALL be honoured whenever the matching `WORKTABS_*` variable is unset. The matching variables are `WORKTABS_WORKSPACE`, `WORKTABS_WORKTREE_LAYOUT` and `WORKTABS_BIN_DIR`. `worktabs doctor` SHALL report a legacy name in use as a warning that does not fail the check.

#### Scenario: Old variable still set
- **WHEN** only `CW_WORKSPACE=~/work` is set
- **THEN** the workspace is `~/work`
- **AND** `worktabs doctor` warns that `CW_WORKSPACE` is deprecated in favour of `WORKTABS_WORKSPACE`

#### Scenario: Both set
- **WHEN** `CW_WORKSPACE=~/a` and `WORKTABS_WORKSPACE=~/b` are set
- **THEN** the workspace is `~/b`

### Requirement: Invalid configuration
An unreadable or invalid config file, an unknown key, or an absolute `worktree_dir` SHALL make every command except `hook` exit non-zero with a message naming the file and the problem. `hook` SHALL instead exit 0 without changing any tab.

#### Scenario: Unknown key
- **WHEN** the config contains `worktre_dir = "x"`
- **THEN** `worktabs prune` exits non-zero naming the file and the unknown key `worktre_dir`

#### Scenario: Hook with broken config
- **WHEN** the config file is not valid TOML and the hook runs
- **THEN** it exits 0 and no tab changes
