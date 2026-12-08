# workspace Specification

## Purpose
Defines how the cw-* commands and the hook locate worktrees: the workspace folder whose repos they search, the worktree path convention, and the feature name of a tab.

## Requirements

### Requirement: Worktree path convention
The system SHALL treat a path as belonging to a worktree only when it lies inside `<repo>/.claude/worktrees/<name>`, where `<name>` is a single path segment. Worktrees SHALL be identified by folder name, not by branch name.

#### Scenario: Path inside a worktree
- **WHEN** a path is `/w/app/.claude/worktrees/login/src/main.go`
- **THEN** it resolves to repo `/w/app` and worktree name `login`

#### Scenario: Path outside any worktree
- **WHEN** a path is `/w/app/src/main.go`
- **THEN** it resolves to no worktree

### Requirement: Workspace resolution
The system SHALL resolve the workspace as follows: `CW_WORKSPACE` when set; otherwise, for a directory inside a git repo or one of its worktrees, the folder that holds the main repo; otherwise the directory itself.

#### Scenario: CW_WORKSPACE override
- **WHEN** `CW_WORKSPACE` is set
- **THEN** the workspace is its value, wherever the command runs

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
The system SHALL derive a feature name from the Zellij tab a pane is in: the part after the first `:` for a worktree tab named `<repo>:<name>`, otherwise the tab's whole name. A tab with a default name (`Tab #n`) SHALL have no feature name.

#### Scenario: Claude's renamed tab
- **WHEN** the pane's tab is named `feat-x`
- **THEN** the feature name is `feat-x`

#### Scenario: Worktree tab
- **WHEN** the pane's tab is named `repo-a:feat-x`
- **THEN** the feature name is `feat-x`

#### Scenario: Default tab name
- **WHEN** the pane's tab is named `Tab #3`
- **THEN** there is no feature name

### Requirement: Tab names are the only state
The system SHALL keep no state on disk; which worktrees have tabs SHALL be determined solely from Zellij tab names of the form `<repo basename>:<worktree name>`.

#### Scenario: Tab label
- **WHEN** a tab is needed for worktree `login` of repo `/w/api`
- **THEN** its name is `api:login`
