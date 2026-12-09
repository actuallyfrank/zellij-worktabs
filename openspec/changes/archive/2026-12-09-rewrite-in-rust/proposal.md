# Proposal

## Why

The prototype is about 1,170 lines of Bash plus `jq`, and it has reached its limits:
- **Hard-coded path.** The worktree path `.claude/worktrees` appears in about 10 places.
- **Duplicated code.** `cw-done` and `cw-prune` repeat each other.
- **Fragile parsing.** Zellij's JSON is parsed with untyped `jq` filters.
- **Hidden errors.** Errors are silenced with `2>/dev/null`.
- **Race.** Two hook runs at the same time can open duplicate tabs.
- **Data-loss risk.** A `gone` branch is deleted with `git branch -D` even when it has commits that were never pushed.
- **Slow, timing-dependent tests.** The only tests need a live Zellij session and use `sleep`.

Now that the behaviour is captured in baseline specs, it is the right time to rebuild the tool on an architecture that can be tested and extended.

## What Changes

- **Replace the Bash library and scripts with one Rust binary, `worktabs`.** It has the subcommands `hook`, `tab`, `sync`, `done`, `prune` and `doctor`, and is built from a Cargo workspace:
  - `worktabs-core`: the pure domain logic, with no I/O.
  - `worktabs-zellij`, `worktabs-git` and `worktabs-agent`: adapters behind traits.
  - `worktabs`: the command-line front end.
- **Rename the command from `cw` to `worktabs`.** The name `cw` pointed at Claude. The new name matches the repo and plugin. Config, environment variables and crates follow the new name (`~/.config/worktabs/`, `WORKTABS_*`, `worktabs-*`).
- **Keep `cw-tab`, `cw-sync`, `cw-done` and `cw-prune`** as thin shims that forward to `worktabs <subcommand>` for one release. The old `CW_WORKSPACE`, `CW_WORKTREE_LAYOUT` and `CW_BIN_DIR` variables also keep working for one release.
- **The Claude hook runs `worktabs hook claude`.** `hooks/worktabs-hook.sh` becomes a one-line launcher that exits 0 when `worktabs` is not installed.
- **Add a config file**, `$XDG_CONFIG_HOME/worktabs/config.toml` (default `~/.config/worktabs/config.toml`), with environment-variable overrides. It sets the workspace, the worktree folder (default `.claude/worktrees`), and the worktree and agent layouts. Both layouts are also built into the binary as defaults.
- **Lock tab creation per Zellij session,** so concurrent hook runs never open the same tab twice.
- **Keep branches that have commits never pushed.** A worktree whose remote branch was deleted is classified `gone` only if all its commits were pushed, or if its changes are already in the default branch. Otherwise it is `open`, and its branch is kept. **BREAKING** for users who relied on `cw-prune` deleting such branches.
- **Canonicalize paths** before matching the worktree convention, so symlinked paths such as `/tmp` and `/private/tmp` resolve to the same worktree.
- **Match orphan tabs against workspace repo names** (longest match), rather than splitting at the first `:`.
- **Accept flags anywhere on the command line.** `worktabs done` gains `--dry-run` and `--help`. Unknown flags fail with usage instead of being taken as feature names.
- **Add `worktabs doctor`.** It reports which dependencies are missing or too old, whether the config is valid, and whether the hook is installed.
- **Drop the `jq` dependency.** The git requirement rises to ≥ 2.38, for `merge-tree --write-tree`. Building from source needs a Rust toolchain. **BREAKING** for the platform requirements.
- **Not in scope:** a Zellij WASM plugin. The core crate stays free of I/O so that a plugin can reuse it later.

## Capabilities

### New Capabilities
- `command-line`: the `worktabs` binary and its subcommands, argument handling (flags in any position, `--help`, unknown-flag errors), the legacy `cw-*` shims, and `worktabs doctor`.
- `configuration`: the config file's location and keys, environment-variable overrides, the built-in default layouts, and how invalid config is reported.

### Modified Capabilities
- `agent-tab`: the tab is opened by `worktabs tab`, and the agent layout comes from config or the built-in default.
- `feature-sync`: sync is run as `worktabs sync`.
- `installation`:
  - The installer builds and links the `worktabs` binary and the shims.
  - The hook launcher calls `worktabs hook claude`.
  - The platform requirements change: no `jq`, git ≥ 2.38, and a Rust toolchain to build.
- `workspace`:
  - The worktree folder can be configured.
  - Paths are canonicalized.
  - The feature name is parsed against known repos.
  - The only files kept on disk are the config file and a lock file. Tab state still lives only in tab names.
- `worktree-tabs`:
  - The hook is registered through the launcher.
  - Tab creation is locked against concurrent runs.
  - The worktree layout comes from config.
  - Orphan tabs are matched against workspace repo names.
- `worktree-cleanup`:
  - `gone` requires every commit to have been pushed, or the changes to already be in the default branch.
  - `worktabs done` and `worktabs prune` accept flags in any position.
  - `worktabs done --dry-run` is added.

## Impact

- **Code:**
  - New: `Cargo.toml` (workspace) and `crates/{worktabs-core,worktabs-zellij,worktabs-git,worktabs-agent,worktabs}/`.
  - Removed: `lib/common.sh`.
  - Reduced to shims: `bin/cw-*` and `hooks/worktabs-hook.sh`.
  - Rewritten: `install.sh`.
  - Updated: `README.md`.
- **Tests:**
  - Unit tests in `worktabs-core`.
  - JSON fixture tests in `worktabs-zellij` and `worktabs-agent`.
  - `test/run.sh` ported to a Rust integration test, ignored by default because it needs Zellij.
  - New CI workflow running `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test`.
- **Dependencies:**
  - Added: Rust crates `clap`, `serde`, `serde_json`, `toml`, `anyhow`/`thiserror`, `fs4` (file lock) and `tempfile` (tests).
  - Removed: `jq`.
  - Raised: git minimum to 2.38.
  - Unchanged: Zellij minimum 0.46.
- **Users:**
  - They must re-run `install.sh`, which now needs `cargo`.
  - Existing `cw-*` commands keep working through the shims.
  - Behaviour changes only for `gone` branches that have commits never pushed.
