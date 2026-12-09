# feature-sync Specification

## Purpose
`cw-sync` is the manual fallback that opens tabs for every worktree of a feature the hook did not see or whose tab was closed.

## Requirements

### Requirement: Sync tabs for a feature
`worktabs sync [name]` SHALL find every worktree named `name` across the workspace repos (`<workspace>/*/<worktree_dir>/<name>`). It SHALL make sure each one has a tab, exactly as the hook does, including renaming the caller's tab while it still has its default name. It SHALL print `+ <repo>:<name>` for each worktree it handles. `name` SHALL default to the feature name of the caller's tab.

#### Scenario: Reopen a closed tab
- **WHEN** `repo-b:feat-x`'s tab was closed and the user runs `worktabs sync` in a tab whose feature name is `feat-x`
- **THEN** `repo-b:feat-x` opens again
- **AND** the still-open `repo-a:feat-x` is not duplicated

#### Scenario: Run from a worktree tab
- **WHEN** `worktabs sync` runs in a pane of tab `repo-a:feat-x`
- **THEN** the feature name is `feat-x`

### Requirement: Sync errors
`worktabs sync` SHALL fail with a message in three cases:
- it is run outside a Zellij pane;
- no name is given and the tab has no feature name;
- no worktree with that name exists in the workspace.

#### Scenario: Outside Zellij
- **WHEN** `ZELLIJ_PANE_ID` is unset
- **THEN** it exits non-zero with "run this inside a Zellij pane"

#### Scenario: No feature name
- **WHEN** no name is passed and the tab is still `Tab #n`
- **THEN** it exits non-zero asking for a name

#### Scenario: Unknown feature
- **WHEN** no repo in the workspace has a worktree with that name
- **THEN** it exits non-zero with "no worktree called '<name>' in <workspace>"
