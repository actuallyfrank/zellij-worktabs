# installation Specification

## Purpose
`install.sh` puts the cw-* commands on the PATH and installs the hook as a user-scope Claude Code plugin read in place from this repo. Safe to run again.

## Requirements

### Requirement: Link commands
`install.sh` SHALL symlink the built `worktabs` binary and each legacy shim in `bin/` into `WORKTABS_BIN_DIR` (default `~/.local/bin`), creating the directory if needed. It SHALL remove dangling `worktabs` or `cw-*` links there that point into a `zellij-worktabs/` or `zellij-agent/` folder. It SHALL print a note when that directory is not on the PATH.

#### Scenario: Fresh install
- **WHEN** `install.sh` runs for the first time
- **THEN** `worktabs`, `cw-tab`, `cw-sync`, `cw-done` and `cw-prune` are linked into `~/.local/bin`

#### Scenario: Command removed from the repo
- **WHEN** a linked `cw-*` command no longer exists in `bin/`
- **THEN** its dangling link is removed

### Requirement: Install the plugin in place
`install.sh` SHALL add this repo as a user-scope Claude Code marketplace, by its local path. It SHALL install `zellij-worktabs@zellij-worktabs` at user scope. Before adding the marketplace, it SHALL uninstall and remove any marketplace registered under the old name `zellij-agent` or under `zellij-worktabs`. It SHALL do this without `jq`.

The hook launcher SHALL run the `worktabs` binary found on the PATH, falling back to the one built in the repo. When neither exists, it SHALL exit 0.

#### Scenario: Repo moved
- **WHEN** the repo moved and `install.sh` runs again
- **THEN** the old marketplace entry is removed and the marketplace is re-added from the new path

#### Scenario: Re-run in place
- **WHEN** `install.sh` runs again without changes
- **THEN** the install ends in the same state

#### Scenario: Binary missing
- **WHEN** the plugin is installed but `worktabs` was never built and is not on the PATH
- **THEN** the hook exits 0 and Claude is not blocked

### Requirement: Platform requirements
The system SHALL run on macOS or Linux and SHALL require:
- `zellij` 0.46 or later, for `new-tab --no-focus`;
- `git` 2.38 or later, for `merge-tree --write-tree`;
- `nvim` and `lazygit`;
- Claude Code;
- a Rust toolchain, to build from source.

It SHALL NOT require `jq`.

#### Scenario: Supported environment
- **WHEN** those tools are installed on macOS or Linux
- **THEN** all commands and the hook work

#### Scenario: No jq
- **WHEN** `jq` is not installed
- **THEN** install, every command and the hook still work

### Requirement: Build the binary
`install.sh` SHALL build `worktabs` in release mode from this repo before linking anything. If the build fails, or no Rust toolchain (`cargo`) is found, it SHALL stop with a message and change nothing in `WORKTABS_BIN_DIR` or the Claude plugin setup.

#### Scenario: No Rust toolchain
- **WHEN** `cargo` is not on the PATH and `install.sh` runs
- **THEN** it exits non-zero saying a Rust toolchain is needed, and nothing is linked or installed

#### Scenario: Rebuild on re-run
- **WHEN** the source changed and `install.sh` runs again
- **THEN** the linked `worktabs` is the newly built binary
