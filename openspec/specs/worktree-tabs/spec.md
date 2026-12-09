# worktree-tabs Specification

## Purpose
A Claude Code PostToolUse hook gives every git worktree a Claude session works in a Zellij tab of its own, with nvim and lazygit, without taking focus, and closes tabs of worktrees that are gone.

## Requirements

### Requirement: Hook registration
The plugin SHALL register `hooks/worktabs-hook.sh` as a PostToolUse hook for the tools `EnterWorktree`, `ExitWorktree`, `Bash`, `Edit` and `Write`, with a 10 second timeout. The script SHALL hand stdin and control to `worktabs hook claude`.

#### Scenario: Matched tool call
- **WHEN** Claude completes a `Bash`, `Edit`, `Write`, `EnterWorktree` or `ExitWorktree` call
- **THEN** `worktabs hook claude` runs with the tool payload on stdin

### Requirement: Worktree detection from the payload
The hook SHALL collect the payload paths `cwd`, `tool_input.file_path` and `tool_response.worktreePath`, keep those inside a worktree, and handle each distinct worktree once.

#### Scenario: Claude enters a worktree
- **WHEN** an `EnterWorktree` payload has `cwd` and `tool_response.worktreePath` inside `repo-a/.claude/worktrees/feat-x`
- **THEN** the worktree `repo-a:feat-x` is handled once

#### Scenario: Edit in another repo's worktree
- **WHEN** an `Edit` payload has `cwd` at the workspace root and `tool_input.file_path` inside `repo-b/.claude/worktrees/feat-x`
- **THEN** the worktree `repo-b:feat-x` is handled

#### Scenario: Commands that touch neither path
- **WHEN** Claude runs `git -C <worktree> …` from outside the worktree
- **THEN** the hook does not see that worktree

### Requirement: Open a tab per worktree
For each detected worktree that has no tab named `<repo>:<name>` and whose folder exists, the hook SHALL open a new tab with that name. The tab SHALL:
- use the configured worktree layout;
- have the worktree as its working directory;
- open without taking focus.

The default worktree layout SHALL hold nvim (left, 55%, focused) and lazygit (right). Concurrent hook runs in one Zellij session SHALL never open two tabs with the same name.

#### Scenario: First touch of a worktree
- **WHEN** Claude first works in `repo-a/.claude/worktrees/feat-x`
- **THEN** a tab `repo-a:feat-x` opens holding nvim and lazygit, both started in the worktree
- **AND** the user's active tab does not change

#### Scenario: Worktree already has a tab
- **WHEN** Claude works again in a worktree whose tab exists
- **THEN** no second tab opens

#### Scenario: Closed tab comes back
- **WHEN** the user closed a worktree's tab and Claude works in that worktree again
- **THEN** the tab opens again

#### Scenario: Concurrent hook runs
- **WHEN** two hook runs for the same new worktree start at the same moment in one session
- **THEN** exactly one tab `<repo>:<name>` exists afterwards

### Requirement: Rename Claude's tab
When handling a worktree, the hook SHALL rename the tab Claude's pane is in to the worktree name, but only while that tab still has its default name (`Tab #n`).

#### Scenario: Default-named Claude tab
- **WHEN** Claude's tab is `Tab #2` and Claude enters worktree `feat-x`
- **THEN** Claude's tab is renamed to `feat-x`

#### Scenario: Already-named Claude tab
- **WHEN** Claude's tab is `feat-x` and Claude edits a file in worktree `repo-b:other`
- **THEN** Claude's tab name stays `feat-x`

### Requirement: Close orphan tabs
After a `Bash` or `ExitWorktree` call, in the workspace of the payload `cwd`, the hook SHALL close every tab `<repo>:<name>` where `<repo>` is a workspace git repo (longest match) and `<repo>/<worktree_dir>/<name>` is missing. It SHALL never close Claude's own tab or a tab whose prefix is not a workspace repo. `Edit` and `Write` outside a worktree SHALL make no Zellij call.

#### Scenario: Worktree removed then ExitWorktree
- **WHEN** a worktree is removed and Claude calls `ExitWorktree`
- **THEN** its `<repo>:<name>` tab closes
- **AND** tabs of existing worktrees stay open

#### Scenario: Worktree removed via Bash
- **WHEN** a worktree is removed and Claude's next `Bash` call runs in the same workspace
- **THEN** its tab closes

#### Scenario: Claude is inside the orphan tab
- **WHEN** the orphaned tab is the one Claude's pane is in
- **THEN** that tab is not closed

#### Scenario: Unrelated colon tab
- **WHEN** a tab is named `notes:todo` and `notes` is not a repo in the workspace
- **THEN** it is not closed

#### Scenario: User-named tab matching a repo
- **WHEN** the user names a tab `<workspace repo>:<something>` with no such worktree
- **THEN** it is closed

#### Scenario: Repo name containing a colon
- **WHEN** the workspace has a repo `a:b` with an existing worktree `x` and a tab is named `a:b:x`
- **THEN** that tab is not closed

### Requirement: Never block Claude
The hook SHALL always exit 0. It SHALL exit at once, making no Zellij call, when `ZELLIJ_PANE_ID` or `ZELLIJ_SESSION_NAME` is unset. It SHALL ignore payloads that are not valid JSON, and SHALL change no tab when the config is invalid. Any error it hits SHALL be written to stderr and SHALL NOT change the exit status.

#### Scenario: Outside Zellij
- **WHEN** the hook runs without `ZELLIJ_PANE_ID` or `ZELLIJ_SESSION_NAME`
- **THEN** it exits 0 and changes no tabs

#### Scenario: Invalid payload
- **WHEN** stdin is not JSON
- **THEN** it exits 0 and changes no tabs

#### Scenario: Main checkout
- **WHEN** the payload `cwd` is a repo's main checkout, not a worktree
- **THEN** no tab opens

#### Scenario: Zellij call fails
- **WHEN** `zellij action new-tab` fails
- **THEN** the hook writes the error to stderr and exits 0
