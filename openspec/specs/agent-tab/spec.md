# agent-tab Specification

## Purpose
`cw-tab` opens the Claude tab: Claude on top and a shell below for the cw-* commands, in the current directory.

## Requirements

### Requirement: Open the Claude tab
`worktabs tab [name]` SHALL open the agent layout: by default a `claude` pane on top, which has focus, and a `shell` pane below it at 20% height. The `agent_layout` setting can replace this layout.

Inside Zellij it SHALL open a new tab whose working directory is the current directory, named `name` when one is given. Outside Zellij it SHALL start a new Zellij session with that layout.

#### Scenario: Inside Zellij with a name
- **WHEN** the user runs `worktabs tab api` inside a Zellij session
- **THEN** a new tab `api` opens in the current directory with Claude on top and a shell below

#### Scenario: Inside Zellij without a name
- **WHEN** the user runs `worktabs tab` inside Zellij
- **THEN** a new tab opens with Zellij's default name

#### Scenario: Outside Zellij
- **WHEN** the user runs `worktabs tab` outside Zellij
- **THEN** a new Zellij session starts with the agent layout

#### Scenario: Custom agent layout
- **WHEN** `agent_layout` points to a layout file and the user runs `worktabs tab`
- **THEN** the new tab uses that file's layout

### Requirement: Optional
The worktree-tabs hook SHALL work in any Claude session started inside Zellij, whether or not it was opened with `cw-tab`.

#### Scenario: Claude started by hand
- **WHEN** the user starts `claude` in an ordinary Zellij pane
- **THEN** worktree tabs still open
