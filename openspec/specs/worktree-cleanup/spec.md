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
After `git fetch --prune`, each worktree SHALL be classified as `dirty`, `merged`, `empty`, `gone` or `open` by comparing its branch with the repo's default branch. A failed fetch SHALL be reported, and the local state used instead.

A branch whose remote branch was deleted SHALL be `gone` only in two cases:
- its tip was contained in the remote branch's last known tip;
- merging it into the default branch would change nothing.

Otherwise it SHALL be `open`.

#### Scenario: Merged branch
- **WHEN** a pushed branch was merged into `origin/main`
- **THEN** its state is `merged`

#### Scenario: Squash-merged and deleted remote
- **WHEN** a pushed branch's remote branch was deleted after a squash merge
- **THEN** its state is `gone` after fetch

#### Scenario: Commits added after the remote was deleted
- **WHEN** a branch's remote branch was deleted and the branch has a local commit that was never pushed and whose change is not in the default branch
- **THEN** its state is `open` and its branch is kept

#### Scenario: Remote pruned earlier, content already merged
- **WHEN** a branch's remote branch was pruned by an earlier fetch and merging the branch into the default branch would change nothing
- **THEN** its state is `gone`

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
`worktabs done` and `worktabs prune` SHALL ask `[y/N]` on the terminal before removing anything. They SHALL remove nothing unless the answer is `y` or `Y`. `--yes` SHALL skip the question, wherever it appears on the command line. With no terminal (for example when run by Claude) and no `--yes`, they SHALL say so and remove nothing.

#### Scenario: User declines
- **WHEN** the user answers anything but `y`
- **THEN** "Nothing removed." is printed and nothing changes

#### Scenario: Run by an agent
- **WHEN** there is no `/dev/tty` and `--yes` is not given
- **THEN** a message says there is no terminal to ask and nothing is removed

#### Scenario: --yes after the name
- **WHEN** the user runs `worktabs done feat-x --yes`
- **THEN** no question is asked and the worktrees are removed

### Requirement: Finish a feature
`worktabs done [--yes] [--dry-run] [name]` SHALL act on every worktree named `name` across the workspace repos. `name` defaults to the feature name of the caller's tab.
- If any of them is dirty, it SHALL list the dirty files and stop with nothing removed.
- Otherwise it SHALL print each worktree's repo, branch and planned action, then confirm. With `--dry-run` it SHALL stop after printing.
- It SHALL then remove each worktree and advise restarting any Claude session that worked in them.

#### Scenario: Uncommitted work anywhere
- **WHEN** one of the feature's worktrees has an untracked file
- **THEN** no worktree, tab or branch is removed and the command exits non-zero

#### Scenario: Clean feature across two repos
- **WHEN** `worktabs done --yes` runs for `feat-x` with a clean `open` worktree in repo-a and a clean `empty` worktree in repo-b
- **THEN** both worktrees and both tabs are removed
- **AND** repo-a's branch is kept and repo-b's branch is deleted
- **AND** Claude's own tab stays

#### Scenario: Dry run
- **WHEN** `worktabs done --dry-run feat-x` runs
- **THEN** the planned actions are printed, no question is asked and nothing is removed

#### Scenario: Missing name
- **WHEN** no name is given and none can be derived from the tab
- **THEN** it exits non-zero with usage

#### Scenario: Unknown feature
- **WHEN** no worktree has that name
- **THEN** it exits non-zero with "no worktree called '<name>' in <workspace>"

### Requirement: Prune finished worktrees
`worktabs prune [--dry-run] [--no-fetch] [--yes]` SHALL list every worktree under `<repo>/<worktree_dir>/` of every workspace repo. Each line SHALL show the repo, the name, the state, and `remove` (for `merged`, `empty` and `gone`) or `keep`. A count SHALL follow the list. It SHALL then remove the `remove` ones after confirmation.
- `--dry-run` SHALL only list.
- `--no-fetch` SHALL skip the fetch.
- Unknown arguments SHALL fail with usage.

#### Scenario: Mixed states
- **WHEN** worktrees in states merged, gone, empty, open and dirty exist and `worktabs prune --yes` runs
- **THEN** merged, gone and empty worktrees and their branches are removed
- **AND** open and dirty worktrees and their branches are kept

#### Scenario: Dry run
- **WHEN** `worktabs prune --dry-run` runs
- **THEN** the table is printed and nothing is removed

#### Scenario: Nothing found
- **WHEN** no repo in the workspace has worktrees
- **THEN** "No worktrees found." is printed
