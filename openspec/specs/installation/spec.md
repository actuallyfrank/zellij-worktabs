# installation Specification

## Purpose
`install.sh` puts the cw-* commands on the PATH and installs the hook as a user-scope Claude Code plugin read in place from this repo. Safe to run again.

## Requirements

### Requirement: Link commands
`install.sh` SHALL symlink each file in `bin/` into `CW_BIN_DIR` (default `~/.local/bin`), creating it if needed, and SHALL remove dangling `cw-*` links there that point into a `zellij-worktabs/bin/` or `zellij-agent/bin/` folder. It SHALL print a note when that directory is not on `PATH`.

#### Scenario: Fresh install
- **WHEN** `install.sh` runs for the first time
- **THEN** `cw-tab`, `cw-sync`, `cw-done` and `cw-prune` are linked into `~/.local/bin`

#### Scenario: Command removed from the repo
- **WHEN** a linked `cw-*` command no longer exists in `bin/`
- **THEN** its dangling link is removed

### Requirement: Install the plugin in place
`install.sh` SHALL add this repo as a user-scope Claude Code marketplace by its local path and install `zellij-worktabs@zellij-worktabs` at user scope, so edits to `hooks/` and `lib/` take effect on the next hook call. Before adding, it SHALL uninstall and remove a marketplace registered under the old name `zellij-agent`, or under `zellij-worktabs` from a different path.

#### Scenario: Repo moved
- **WHEN** the repo moved and `install.sh` runs again
- **THEN** the old marketplace entry is removed and the marketplace is re-added from the new path

#### Scenario: Re-run in place
- **WHEN** `install.sh` runs again without changes
- **THEN** the install ends in the same state

### Requirement: Platform requirements
The system SHALL require `zellij` 0.46 or later (for `new-tab --no-focus`), `jq`, `nvim`, `lazygit`, `git` and Claude Code, on macOS or Linux.

#### Scenario: Supported environment
- **WHEN** those tools are installed on macOS or Linux
- **THEN** all commands and the hook work
