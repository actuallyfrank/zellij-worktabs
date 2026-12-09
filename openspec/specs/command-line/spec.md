# command-line Specification

## Purpose
Defines the single `worktabs` command through which users and the agent hook reach every zellij-worktabs feature: its subcommands, argument handling, the legacy `cw-*` names and the `doctor` self-check.

## Requirements

### Requirement: Single binary with subcommands
The system SHALL provide one executable `worktabs` with the subcommands `hook`, `tab`, `sync`, `done`, `prune` and `doctor`. Running `worktabs` with no subcommand, or with `--help`, SHALL print usage listing them and exit 0 for `--help` and non-zero otherwise. `worktabs --version` SHALL print the version.

#### Scenario: Help
- **WHEN** the user runs `worktabs --help`
- **THEN** usage listing `hook`, `tab`, `sync`, `done`, `prune` and `doctor` is printed and the exit status is 0

#### Scenario: No subcommand
- **WHEN** the user runs `worktabs`
- **THEN** usage is printed to stderr and the exit status is non-zero

### Requirement: Flags in any position
Each subcommand SHALL accept its flags before or after its positional arguments. An unknown flag SHALL fail with a usage message and change nothing, and SHALL never be taken as a feature name.

#### Scenario: Flag after the name
- **WHEN** the user runs `worktabs done feat-x --yes`
- **THEN** it behaves exactly as `worktabs done --yes feat-x`

#### Scenario: Unknown flag
- **WHEN** the user runs `worktabs done --force feat-x`
- **THEN** it exits non-zero with usage and nothing is removed

#### Scenario: Subcommand help
- **WHEN** the user runs `worktabs done --help`
- **THEN** the usage of `worktabs done` is printed and nothing is removed

### Requirement: Legacy command names
For one release, `cw-tab`, `cw-sync`, `cw-done` and `cw-prune` SHALL remain on the PATH and behave exactly as `worktabs tab`, `worktabs sync`, `worktabs done` and `worktabs prune` with the same arguments, including exit status.

#### Scenario: Old name still works
- **WHEN** the user runs `cw-prune --dry-run`
- **THEN** the output and exit status equal those of `worktabs prune --dry-run`

### Requirement: Doctor
`worktabs doctor` SHALL check, and print one line per check with its result:
- that `zellij` ≥ 0.46, `git` ≥ 2.38, `nvim` and `lazygit` are present;
- that the config file, if present, is valid;
- that both layouts can be read;
- that the Claude Code plugin is installed.

It SHALL exit non-zero when a required check fails.

#### Scenario: All present
- **WHEN** every dependency is installed at a supported version and the config is valid
- **THEN** every line reports ok and the exit status is 0

#### Scenario: Old Zellij
- **WHEN** `zellij --version` reports 0.45
- **THEN** the zellij line reports that 0.46 or later is required and the exit status is non-zero

#### Scenario: Broken config
- **WHEN** the config file has a syntax error
- **THEN** the config line names the file and the error and the exit status is non-zero
