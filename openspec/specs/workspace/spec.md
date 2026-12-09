# workspace Specification

## Purpose
Defines how the cw-* commands and the hook locate worktrees: the workspace folder whose repos they search, the worktree path convention, and the feature name of a tab.

## Requirements

### Requirement: Worktree path convention
The system SHALL treat a path as part of a worktree only when it lies inside `<repo>/<worktree_dir>/<name>`. `<worktree_dir>` is the configured worktree folder, default `.claude/worktrees`, and `<name>` is a single path segment. Before matching, paths SHALL be resolved to their canonical form, with symlinks resolved. A path that does not exist SHALL be matched as given. Worktrees SHALL be identified by folder name, not by branch name.

#### Scenario: Path inside a worktree
- **WHEN** a path is `/w/app/.claude/worktrees/login/src/main.go`
- **THEN** it resolves to repo `/w/app` and worktree name `login`

#### Scenario: Path outside any worktree
- **WHEN** a path is `/w/app/src/main.go`
- **THEN** it resolves to no worktree

#### Scenario: Symlinked path
- **WHEN** `/tmp` is a symlink to `/private/tmp` and a path is `/tmp/w/app/.claude/worktrees/login`
- **THEN** it resolves to repo `/private/tmp/w/app` and worktree name `login`, the same as for the `/private/tmp` path

#### Scenario: Configured folder
- **WHEN** `worktree_dir` is `.worktrees` and a path is `/w/app/.worktrees/login`
- **THEN** it resolves to repo `/w/app` and worktree name `login`

### Requirement: Workspace resolution
The system SHALL resolve the workspace, in this order:
1. `WORKTABS_WORKSPACE`, or the `workspace` setting, when set.
2. For a directory inside a git repo or one of its worktrees, the folder that holds the main repo.
3. Otherwise, the directory itself.

#### Scenario: WORKTABS_WORKSPACE override
- **WHEN** `WORKTABS_WORKSPACE` is set
- **THEN** the workspace is its value, wherever the command runs

#### Scenario: CW_WORKSPACE override
- **WHEN** `CW_WORKSPACE` is set and `WORKTABS_WORKSPACE` is unset
- **THEN** the workspace is its value, wherever the command runs (legacy name, kept for one release)

#### Scenario: Workspace setting
- **WHEN** the config sets `workspace = "~/work"` and `WORKTABS_WORKSPACE` is unset
- **THEN** the workspace is `~/work`, wherever the command runs

#### Scenario: From the workspace folder
- **WHEN** run in `~/work`, which is not inside a repo
- **THEN** the workspace is `~/work`

#### Scenario: From a repo
- **WHEN** run in `~/work/app`
- **THEN** the workspace is `~/work`

#### Scenario: From a worktree or its subfolder
- **WHEN** run in `~/work/app/.claude/worktrees/x` or a folder below it
- **THEN** the workspace is `~/work`

### Requirement: Feature name of a tab
The system SHALL derive a feature name from the Zellij tab a pane is in.
- For a tab named `<repo>:<name>`, where `<repo>` is a workspace repo, the feature name is `<name>`. When several workspace repo names fit, the longest one counts.
- For any other tab containing `:`, it is the part after the first `:`.
- Otherwise, it is the tab's whole name.

A tab with a default name (`Tab #n`) SHALL have no feature name.

#### Scenario: Claude's renamed tab
- **WHEN** the pane's tab is named `feat-x`
- **THEN** the feature name is `feat-x`

#### Scenario: Worktree tab
- **WHEN** the pane's tab is named `repo-a:feat-x`
- **THEN** the feature name is `feat-x`

#### Scenario: Repo name containing a colon
- **WHEN** the workspace has a repo `a:b` and the pane's tab is named `a:b:feat-x`
- **THEN** the feature name is `feat-x`

#### Scenario: Default tab name
- **WHEN** the pane's tab is named `Tab #3`
- **THEN** there is no feature name

### Requirement: Tab names are the only state
The system SHALL decide which worktrees have tabs solely from Zellij tab names of the form `<repo basename>:<worktree name>`. Beyond the user's config file and a lock file used while tabs are created, it SHALL keep nothing on disk.

#### Scenario: Tab label
- **WHEN** a tab is needed for worktree `login` of repo `/w/api`
- **THEN** its name is `api:login`

#### Scenario: Restart
- **WHEN** the lock file is deleted between hook runs
- **THEN** the next run behaves exactly as before
