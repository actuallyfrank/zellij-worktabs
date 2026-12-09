# Design

## Context

See `proposal.md` (Why) for the motivation. The facts below constrain the approach. They come from running Zellij 0.46.1 on the development machine.

- **`list-panes -a -j` returns each pane's `tab_id`, `tab_name` and `tab_position`,** alongside `id`, `is_plugin`, `title` and `terminal_command`. A single call therefore describes both panes and tabs, so the per-worktree `list-tabs` calls the prototype makes are no longer needed.
- **No pane reports a working directory.**
- **`new-tab` accepts `--layout-string <KDL>` and prints the new tab's id.** The top-level `zellij` command also accepts `--layout-string`.
- **git 2.38 added `merge-tree --write-tree`.** The development machine has 2.54.
- **The hook has a 10 s timeout and must always exit 0.** Each hook run is a new process, so nothing stays in memory between runs.
- **`test/run.sh` remains the acceptance test.** It runs about 45 checks against a real session.

## Goals / Non-Goals

**Goals:**
- `worktabs-core` contains every decision the tool makes: path matching, workspace resolution, tab-name parsing, branch classification and the plans for hook, sync, done and prune. It contains these as pure, unit-tested code.
- `worktabs-core` does no I/O and does not use `std::process`, so it compiles to `wasm32-wasip1`.
- One `list-panes` call per hook run. The hook should finish in well under 100 ms when it has no tab to create.
- Errors are typed and carry context. No error is silently discarded.

**Non-Goals:**
- A Zellij WASM plugin. The core is only kept ready for one.
- Agents other than Claude. The adapter interface exists, but only Claude implements it.
- Release packaging: Homebrew, prebuilt binaries, `cargo install` from crates.io. For now, `install.sh` builds from source.
- Telling tabs the user named apart from tabs the tool created. See Risks.

## Decisions

### D1. Cargo workspace with five crates

```
Cargo.toml                (workspace, edition 2021, shared lints, MSRV pinned in rust-toolchain.toml)
crates/worktabs-core      domain + ports (traits) + planners; deps: serde (derive) only
crates/worktabs-zellij    impl Mux over `zellij --session S action …`
crates/worktabs-git       impl Vcs over `git -C <dir> …`
crates/worktabs-agent     impl AgentHook for Claude (stdin JSON → HookEvent)
crates/worktabs           clap binary, Config loading, executor, terminal prompts, output
```

Separate adapter crates keep `std::process` out of the core at compile time. A single crate with modules would depend on discipline alone. The cost is that a few small crates add a little build boilerplate.

### D2. Ports in core; plan first, then execute

The core defines read-only traits: `Mux` (snapshot of panes and tabs), `Vcs` (repo facts) and `Fs` (exists, is directory, canonicalize). The core also defines `Action`:
- `OpenTab { name, cwd, layout }`
- `RenameTab { id, name }`
- `CloseTab { id }`
- `RemoveWorktree { repo, path }`
- `DeleteBranch { repo, branch }`
- `PruneWorktrees { repo }`

The planners (`plan_hook`, `plan_sync`, `plan_done`, `plan_prune`) read through the traits and return a `Plan` (a list of `Action`s plus rows to report). The binary's executor runs the actions one by one. When one fails, it reports the error and continues, as the Removal requirement says. `--dry-run` prints the plan and does not run it.

`done` and `prune` share `classify_all`, `plan_removal` and the executor. Only selection differs: one feature name for `done`, every worktree for `prune`. This replaces the code duplicated between `cw-done:32-59` and `cw-prune:19-60`.

The alternative was a core that calls adapters directly. It is less code at first, but tests would then need a mock for every effect. With a plan, tests compare `Vec<Action>` values.

### D3. Zellij adapter: one snapshot per run, typed JSON

`list-panes -a -j` is parsed into `Vec<PaneInfo { id, is_plugin, tab_id, tab_name, title }>`. Only the fields used are declared, and unknown fields are ignored, so new Zellij fields cause no failure. A missing required field is an error that names the field and the Zellij version.

The tab list is derived from the pane list. After every `OpenTab`, `CloseTab` or `RenameTab`, the snapshot is updated from the action's result: the tab id `new-tab` prints, or the known id. This avoids listing again.

Built-in layouts are passed with `--layout-string`. A layout file named in the config is passed with `--layout`.

### D4. Lock against duplicate tabs

The lock is an exclusive `flock` on `$XDG_RUNTIME_DIR/worktabs/<session>.lock`, or `$TMPDIR/worktabs-<uid>/<session>.lock` when that variable is unset. It uses the `fs4` crate. The lock is held from the re-snapshot through every `OpenTab`. The hook waits at most 3 s for it. On timeout it logs to stderr and skips opening tabs, which keeps it within the 10 s budget. The rest of the run continues: renames and orphan closing do not need the lock.

The lock file is empty and safe to delete. An advisory lock is released when the process dies, so a crashed hook cannot leave the lock stuck.

### D5. TabName: plain text, parsed by longest repo prefix

Tab names stay `<repo basename>:<name>`, so users see no change. They are parsed against the set of workspace repo basenames, trying the longest first. This fixes repo names that contain `:` without escaping anything. When nothing matches, the name is split at the first `:`, as the spec says.

Escaping, for example `%3A`, would make tab names ugly and would break any tab named by hand.

### D6. `gone` only when no work can be lost

Before fetching, `worktabs-git` records each branch's upstream ref and its commit, with `for-each-ref --format='%(refname) %(upstream) %(upstream:track)'` plus `rev-parse`. After `fetch --prune`, a branch whose upstream disappeared is `gone` in two cases:
- (a) the recorded upstream commit exists and `merge-base --is-ancestor <tip> <recorded>` succeeds, meaning everything was pushed;
- (b) `git merge-tree --write-tree <default> <tip>` succeeds and its tree equals `<default>^{tree}`, meaning the branch's changes are already in the default branch. This covers squash merges, including remotes pruned by an earlier fetch.

Otherwise the branch is `open`. Classification is a pure function in core. Git supplies the facts (`BranchFacts`).

`git cherry` was considered and rejected because it misses squash merges. Using only check (a) was also rejected: a branch whose remote was pruned earlier could then never be removed automatically.

### D7. Configuration

A `Config` struct is deserialized from TOML with `#[serde(deny_unknown_fields)]`. Resolution order: built-in defaults, then the file, then `WORKTABS_*`, then the legacy `CW_*` (only when the matching `WORKTABS_*` is unset).

Resolving the config is a pure function in core, `resolve(file: Option<&str>, env: &dyn Fn(&str) -> Option<String>)`. The binary reads the file and the environment. Paths starting with `~` are expanded in the binary. An absolute `worktree_dir` is rejected.

### D8. Paths

Every path from the payload or the command line is canonicalized through `Fs::canonicalize`. When that fails because the path does not exist, the path is made lexically absolute instead. Matching then uses path components, not a regex, as follows: find the last `<worktree_dir>` component sequence followed by exactly one more component, then take the parent of that sequence as the repo. This replaces the greedy `(.+)` regex.

### D9. CLI, shims and hook launcher

- **CLI:** `clap` derive is used, with flags allowed anywhere. That is clap's default; the prototype only lacked it. Each subcommand has `--help`.
- **Legacy shims:** `bin/cw-{tab,sync,done,prune}` are 2-line `sh` scripts that run `exec worktabs <sub> "$@"`. A multicall binary dispatching on `argv[0]` was considered. It is cleaner, but it ties the legacy names to the binary forever. Shims are easier to delete in the next release.
- **Hook launcher:** `hooks/worktabs-hook.sh` looks for `worktabs` on the PATH. If it is not there, it uses `$CLAUDE_PLUGIN_ROOT/target/release/worktabs`. If neither exists, it exits 0. It then runs `exec … hook claude`. `plugin.json` keeps its matcher and timeout and changes only the path. A launcher is used instead of putting `worktabs hook claude` directly in `plugin.json`, because the PATH Claude passes to hooks may not include `~/.local/bin`.

### D10. Errors and output

- **Errors:** library crates use `thiserror` enums. The binary uses `anyhow` with `.context()`.
- **Hook output:** `worktabs hook` catches every error at the top level, prints one line per error to stderr prefixed `worktabs:`, and exits 0.
- **Command output:** text stays exactly as the specs say. `+ repo:name`, the prune table, "Nothing removed." and the error messages are checked by the ported end-to-end test.

### D11. Tests

- **`worktabs-core`:** table-driven unit tests covering every spec scenario that needs no Zellij. That includes path matching, workspace resolution, feature names, classification and planners, run against in-memory `Mux`/`Vcs`/`Fs` fakes.
- **`worktabs-zellij`:** fixtures in `tests/fixtures/zellij-0.46.1/*.json`, recorded from a real session.
- **`worktabs-agent`:** sample payloads for each tool name, plus one invalid payload.
- **`worktabs-git`:** tests against temporary repos created with `tempfile`, using a bare repo as the remote. They need only `git`, so they run in CI.
- **End-to-end:** `crates/worktabs/tests/e2e.rs` ports `test/run.sh`. It is marked `#[ignore]` and run with `cargo test -- --ignored`. A `wait_until(|| …, 5s)` polling helper replaces the sleeps. `test/run.sh` is deleted once the port passes.
- **CI:** GitHub Actions on macOS and Ubuntu runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build -p worktabs-core --target wasm32-wasip1`. The last step guards the no-I/O rule in core.

## Risks / Trade-offs

- **[Risk] User-named tabs that look like `<repo>:<x>` are still closed as orphans.** Zellij does not report a pane's working directory, so the tool cannot tell its own tabs from tabs the user named. → The behaviour is unchanged from today and stays in the spec. A possible later fix is to tag tool-created panes through the layout's pane `name` and check `title`, but programs can overwrite pane titles, so that needs testing first.
- **[Risk] Zellij may change its JSON or CLI.** → Typed parsing gives clear errors. `worktabs doctor` checks the version. A new fixture set is added for each Zellij version tested.
- **[Risk] Requiring a Rust toolchain makes installation harder.** → `install.sh` checks for `cargo` and explains what to do. Prebuilt release binaries are a planned follow-up.
- **[Trade-off] The stricter `gone` rule may keep branches the user expected to be deleted.** → `prune` prints the state of every branch, so kept branches are visible. The change is marked **BREAKING** in the proposal.
- **[Risk] The 3 s lock timeout could drop a tab under heavy contention.** → The next hook run, or `worktabs sync`, opens it, and the skip is logged to stderr.

## Migration Plan

1. Build the crates and the binary next to the existing Bash. `lib/common.sh` stays until the end-to-end port passes.
2. Port `test/run.sh` to `e2e.rs`. It must pass against the binary using the new names, and through the legacy shims.
3. In one commit:
   - switch `plugin.json` to `hooks/worktabs-hook.sh`;
   - make `bin/cw-*` the shims;
   - rewrite `install.sh`;
   - delete `lib/common.sh`, `hooks/cw-track.sh` and `test/run.sh`;
   - update the README.
4. Users re-run `install.sh`. To roll back, check out the previous tag and re-run its `install.sh`, which restores the Bash scripts. No on-disk state needs migrating.
5. In the next release, remove the `cw-*` shims and the `CW_*` environment-variable fallback.

## Open Questions

- Should `worktabs doctor` also check that `~/.local/bin` is on the PATH Claude hands to hooks? This can be decided during implementation, because the launcher's fallback makes it non-critical.
