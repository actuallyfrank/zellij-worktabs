# Tasks

## 1. Workspace scaffold

- [x] 1.1 Create the root `Cargo.toml` workspace and `rust-toolchain.toml`, and add the crates `worktabs-core`, `worktabs-zellij`, `worktabs-git`, `worktabs-agent` and `worktabs` (bin) under `crates/`, with shared lints. Verify that `cargo build --workspace` succeeds and `cargo run -p worktabs -- --version` prints the version.
- [x] 1.2 Add `target/` to `.gitignore`, and add CI (`.github/workflows/ci.yml`) on macOS and Ubuntu: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build -p worktabs-core --target wasm32-wasip1`. Verify that every step passes locally on the empty crates.

## 2. Core domain (`worktabs-core`)

- [x] 2.1 Implement `Config` and its pure `resolve(file, env)`, per D7. This covers the defaults, `deny_unknown_fields`, the `WORKTABS_*` overrides, the legacy `CW_*` fallback, and rejecting an absolute `worktree_dir`. Verify with unit tests for every scenario in `specs/configuration`.
- [x] 2.2 Define the ports `Mux`, `Vcs` and `Fs`, plus the snapshot types `PaneInfo`, `TabInfo` and `BranchFacts`. Add in-memory fakes under `#[cfg(test)]`, or as a `testing` feature. Verify that the core compiles with the fakes and has no dependency on `std::process` (the wasm build from 1.2 passes).
- [x] 2.3 Implement worktree path matching by component, with a configurable `worktree_dir`, and canonicalize through `Fs`, per D8. Verify with unit tests for every "Worktree path convention" scenario, including symlinked paths and a configured folder.
- [x] 2.4 Implement workspace resolution, per the `specs/workspace` "Workspace resolution" requirement. Verify with unit tests for the env, setting, workspace-folder, repo and worktree scenarios.
- [x] 2.5 Implement the TabName functions: build a label, parse it by longest repo prefix, derive the feature name, and detect default names (D5). Verify with unit tests for every "Feature name of a tab" scenario, including a repo name containing `:`.
- [x] 2.6 Implement the pure `classify(BranchFacts) -> BranchState` and default-branch selection, per D6. Verify with unit tests for every "Branch state" and "Default branch" scenario, including commits added after the remote was deleted and a remote pruned earlier whose content is already merged.
- [x] 2.7 Implement `Action` and `Plan`, plus `plan_hook`: open missing tabs, rename the default-named Claude tab, and close orphans except Claude's own tab and non-repo prefixes. Verify with unit tests using the fakes for every `specs/worktree-tabs` scenario that needs no live Zellij.
- [x] 2.8 Implement `plan_sync` and the shared `plan_removal` used by `plan_done` (dirty check, feature selection) and `plan_prune` (all worktrees, remove or keep). Verify with unit tests for the `specs/feature-sync` and `specs/worktree-cleanup` planner scenarios: mixed states, dirty anywhere, unknown feature, nothing found.

## 3. Adapters

- [x] 3.1 `worktabs-agent`: parse the Claude PostToolUse payload into `HookEvent { tool, cwd, paths }`, deduplicating the paths. Invalid JSON must give a typed error. Verify with fixture tests for `EnterWorktree`, `ExitWorktree`, `Bash`, `Edit`, `Write` and a payload that is not JSON.
- [x] 3.2 `worktabs-zellij`: implement `Mux` over `zellij --session S action`: snapshot via `list-panes -a -j`, then `new-tab --no-focus` with `--layout` or `--layout-string` (taking the id it prints), `rename-tab-by-id` and `close-tab-by-id`, per D3. Record the fixtures from Zellij 0.46.1 in `tests/fixtures/zellij-0.46.1/`. Verify with fixture parse tests, and a clear error when a required field is missing.
- [x] 3.3 `worktabs-git`: implement `Vcs`:
  - the repo's common dir;
  - listing worktrees;
  - the default branch;
  - the upstream recorded before fetch;
  - `fetch --prune`, run in parallel across repos with `std::thread::scope`;
  - ancestry, `merge-tree --write-tree` and dirty files;
  - `worktree remove`, `branch -D` and `worktree prune`.

  Verify with tests against temporary repos and a bare remote, covering each `BranchState`: merged, squash-merged gone, gone with unpushed commits, empty, open and dirty.

## 4. Binary (`worktabs`)

- [x] 4.1 Add the clap CLI with the subcommands `hook <agent>`, `tab [name]`, `sync [name]`, `done [--yes] [--dry-run] [name]`, `prune [--dry-run] [--no-fetch] [--yes]` and `doctor`. Flags go anywhere, and each subcommand has `--help`. Verify with CLI tests (`assert_cmd`) for the "Single binary with subcommands" and "Flags in any position" scenarios.
- [x] 4.2 Load the config: read the file and environment, expand `~`, and report errors with the file name. Verify that a test with an unknown key makes `worktabs prune` exit non-zero naming `worktre_dir`.
- [x] 4.3 Implement the executor: run the `Plan` actions, report each failure, and continue; `--dry-run` prints only. Add the `[y/N]` prompt on `/dev/tty`, with the no-terminal message. Verify with tests for "User declines" and "Run by an agent", run without a tty.
- [x] 4.4 Implement `worktabs hook claude`:
  - exit at once when the Zellij environment is unset;
  - take the lock (D4, 3 s timeout);
  - plan and execute;
  - catch every error to stderr and always exit 0.

  Verify with tests: the hook exits 0 for a missing environment, an invalid payload and an invalid config.
- [x] 4.5 Implement `tab`, `sync`, `done` and `prune`, with the exact output text from the specs. Embed `layouts/*.kdl` with `include_str!`. Verify with CLI tests against temporary repos for the `done`/`prune` messages ("Nothing removed.", "No worktrees found.", "no worktree called …").
- [x] 4.6 Implement `worktabs doctor`: version checks for Zellij ≥ 0.46 and git ≥ 2.38, `nvim` and `lazygit` present, config validity, layouts readable, plugin installed, and warnings for legacy `CW_*` variables. Verify with tests for the "Old Zellij" and "Broken config" scenarios, using a fake `zellij` on the PATH.

## 5. Install, shims and cut-over

- [x] 5.1 Port `test/run.sh` to `crates/worktabs/tests/e2e.rs` (`#[ignore]`), polling with `wait_until` instead of sleeping. Verify that `cargo test -p worktabs -- --ignored` passes against a real Zellij session, with the same checks as `test/run.sh`.
- [x] 5.2 Replace `bin/cw-{tab,sync,done,prune}` with `exec worktabs <sub> "$@"` shims. Add `hooks/worktabs-hook.sh` (PATH, then the repo build, then exit 0), and point `.claude-plugin/plugin.json` at it. Verify that the e2e test also passes through the shims, and that the launcher exits 0 when no binary is found.
- [x] 5.3 Rewrite `install.sh`:
  - check for `cargo` and run `cargo build --release`;
  - link `worktabs` and the shims into `WORKTABS_BIN_DIR`, falling back to `CW_BIN_DIR`;
  - remove dangling links;
  - re-register the marketplace without `jq`.

  Verify by running it twice with a temporary `WORKTABS_BIN_DIR`, and by running it with `cargo` removed from the PATH; the result must match the "installation" scenarios.
- [x] 5.4 Delete `lib/common.sh`, `hooks/cw-track.sh` and `test/run.sh`. Update `README.md`: the `worktabs` commands, config file, environment variables, requirements (no `jq`, git ≥ 2.38, Rust), the legacy-name notice and the known orphan-tab limitation. Verify that `grep -rn 'jq\|common.sh\|cw-track' --exclude-dir=openspec .` finds no live references, and that the README's install steps work as written.

## 6. Integration check

- [x] 6.1 Run the full check:
  - `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test -- --ignored`;
  - `worktabs doctor`;
  - in a live Claude session in Zellij: create a worktree and see the tab open without taking focus, run `worktabs done <name> --dry-run`, then `worktabs done <name>`.

  Verify that every step passes and that `openspec validate rewrite-in-rust --strict` is still valid.

## Workflow follow-up

- Archive the change once it has been reviewed: `openspec archive rewrite-in-rust`. This moves the delta specs into `openspec/specs/`.
- Next release: remove the `cw-*` shims and the `CW_*` fallback (new change).
