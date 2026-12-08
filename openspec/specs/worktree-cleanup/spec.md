# worktree-cleanup Specification

## Purpose
`cw-done` finishes one feature across all workspace repos and `cw-prune` clears every finished worktree. Both classify branches, never touch uncommitted work, close the worktrees' tabs, and ask before removing anything.

## Requirements

### Requirement: Default branch
The default branch SHALL be `origin/HEAD`, else the first of `origin/main`, `origin/master`, `main`, `master` that exists.

#### Scenario: No origin/HEAD
- **WHEN** a repo has no `origin/HEAD` but has `main`
- **THEN** `main` is the default branch

### Requirement: Branch state
After `git fetch --prune`, each worktree SHALL be classified as `dirty`, `merged`, `empty`, `gone` or `open` by comparing its branch with the repo's default branch. A failed fetch SHALL be reported and local state used.

#### Scenario: Merged branch
- **WHEN** a pushed branch was merged into `origin/main`
- **THEN** its state is `merged`

#### Scenario: Squash-merged and deleted remote
- **WHEN** a pushed branch's remote branch was deleted
- **THEN** its state is `gone` after fetch

#### Scenario: Never committed
- **WHEN** a branch was never pushed and has no commits beyond the default branch
- **THEN** its state is `empty`

#### Scenario: Unmerged work
- **WHEN** a branch has unpushed commits not in the default branch
- **THEN** its state is `open`

#### Scenario: Uncommitted files
- **WHEN** a worktree has uncommitted or untracked files
- **THEN** its state is `dirty`

### Requirement: Removal
Removing a worktree SHALL close its `<repo>:<name>` tabs, run `git worktree remove`, delete the branch with `git branch -D` only when the state is `merged`, `empty` or `gone`, and run `git worktree prune`. Branches in state `open` SHALL be kept. A failed removal SHALL be reported and the remaining worktrees still processed.

#### Scenario: Remove with branch
- **WHEN** a clean worktree in state `empty` is removed
- **THEN** its tab closes, the worktree is gone and its branch is deleted

#### Scenario: Remove keeping branch
- **WHEN** a clean worktree in state `open` is removed by `cw-done`
- **THEN** the worktree is gone and its branch is kept

### Requirement: Confirmation
`cw-done` and `cw-prune` SHALL ask `[y/N]` on the terminal before removing anything and remove nothing unless the answer is `y` or `Y`. `--yes` SHALL skip the question. With no terminal (e.g. run by Claude) and no `--yes`, they SHALL say so and remove nothing.

#### Scenario: User declines
- **WHEN** the user answers anything but `y`
- **THEN** "Nothing removed." is printed and nothing changes

#### Scenario: Run by an agent
- **WHEN** there is no `/dev/tty` and `--yes` is not given
- **THEN** a message says there is no terminal to ask and nothing is removed

### Requirement: Finish a feature
`cw-done [--yes] [name]` SHALL act on every worktree named `name` across the workspace repos, with `name` defaulting to the feature name of the caller's tab. If any of them is dirty it SHALL list the dirty files and stop with nothing removed. Otherwise it SHALL print each worktree's repo, branch and planned action, confirm, then remove each worktree, and finally advise restarting a Claude session that worked in them.

#### Scenario: Uncommitted work anywhere
- **WHEN** one of the feature's worktrees has an untracked file
- **THEN** no worktree, tab or branch is removed and the command exits non-zero

#### Scenario: Clean feature across two repos
- **WHEN** `cw-done --yes` runs for `feat-x` with a clean `open` worktree in repo-a and a clean `empty` worktree in repo-b
- **THEN** both worktrees and both tabs are removed
- **AND** repo-a's branch is kept and repo-b's branch is deleted
- **AND** Claude's own tab stays

#### Scenario: Missing name
- **WHEN** no name is given and none can be derived from the tab
- **THEN** it exits non-zero with usage

#### Scenario: Unknown feature
- **WHEN** no worktree has that name
- **THEN** it exits non-zero with "no worktree called '<name>' in <workspace>"

### Requirement: Prune finished worktrees
`cw-prune [--dry-run] [--no-fetch] [--yes]` SHALL list every worktree under `<repo>/.claude/worktrees/` of every workspace repo with its repo, name, state and `remove` (for `merged`, `empty`, `gone`) or `keep`, followed by a count. It SHALL then remove the `remove` ones after confirmation. `--dry-run` SHALL only list. `--no-fetch` SHALL skip the fetch. Unknown arguments SHALL fail with usage.

#### Scenario: Mixed states
- **WHEN** worktrees in states merged, gone, empty, open and dirty exist and `cw-prune --yes` runs
- **THEN** merged, gone and empty worktrees and their branches are removed
- **AND** open and dirty worktrees and their branches are kept

#### Scenario: Dry run
- **WHEN** `cw-prune --dry-run` runs
- **THEN** the table is printed and nothing is removed

#### Scenario: Nothing found
- **WHEN** no repo in the workspace has worktrees
- **THEN** "No worktrees found." is printed
