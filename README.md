# zellij-worktabs

Gives every git worktree your coding agent works in a Zellij tab of its own, with nvim and lazygit
already open in it. Today the agent is Claude Code, through a plugin hook.

A Zellij tab runs one Claude session. Every git worktree that session works in
(`<repo>/.claude/worktrees/<name>`, folder configurable) gets **a tab of its own**:

- named `<repo>:<name>`, e.g. `api:new-login`;
- nvim on the left and lazygit on the right, both started in the worktree;
- opened **without taking focus**: you stay on whatever tab you were looking at.

Claude's own tab is renamed to the worktree name while it still has its default name (`Tab #n`).
Claude may switch between worktrees and repos as often as it likes. A worktree's tab is closed
once the worktree is removed.
One feature across several repos uses the **same worktree name in every repo**, so
`worktabs sync` and `worktabs done` can find them all.

## Quickstart

Needs, on macOS or Linux:

- `zellij` ≥ 0.46 (for `new-tab --no-focus`);
- `git` ≥ 2.38 (for `merge-tree --write-tree`);
- `nvim` and `lazygit`;
- Claude Code;
- a Rust toolchain ([rustup](https://rustup.rs)), to build `worktabs`.

```sh
git clone https://github.com/actuallyfrank/zellij-worktabs.git
cd zellij-worktabs
./install.sh                    # builds worktabs, links it into ~/.local/bin, installs the plugin
worktabs doctor                 # checks the above
```

Make sure `~/.local/bin` is on your `PATH`. Then, in a terminal:

```sh
cd ~/code/my-project            # a repo, or a folder of repos
worktabs tab                    # Zellij tab with Claude on top and a shell below
```

1. Ask Claude to start a feature in a worktree (`EnterWorktree`, or `git worktree add` under
   `.claude/worktrees/<name>`). A `<repo>:<name>` tab with nvim and lazygit appears next to
   yours; Claude's tab is renamed to `<name>`.
2. Review in that tab while Claude keeps working. Each extra worktree, also in another repo, gets
   its own tab.
3. When the work is merged, run `worktabs done <name>` in the shell: it removes the worktrees,
   their branches and their tabs, and stops if anything is uncommitted.

`worktabs tab` is optional: the hook works in any Claude session started inside Zellij.

## Install

```sh
./install.sh
```

Safe to run again, also after moving the repo or pulling changes.

- Builds `worktabs` with `cargo build --release`. Without `cargo`, or when the build fails, it
  stops and changes nothing.
- Symlinks `worktabs` and the legacy `cw-*` commands into `$WORKTABS_BIN_DIR` (default
  `~/.local/bin`), and removes dangling links to older commands or locations of this repo.
- Installs the hook as a **Claude Code plugin at user scope**, so it runs in every Claude
  session (outside Zellij it exits at once). This repo is its own marketplace
  (`.claude-plugin/marketplace.json`, plugin in `.claude-plugin/plugin.json`), added by its local
  path. `install.sh` first removes any marketplace registered as `zellij-worktabs` or under the
  old name `zellij-agent`, then adds this one again. By hand, from the repo:

  ```sh
  claude plugin marketplace add "$PWD" --scope user
  claude plugin install zellij-worktabs@zellij-worktabs --scope user
  ```

  Check with `claude plugin list`: `zellij-worktabs@zellij-worktabs`, Scope user,
  Status ✔ enabled.

The hook runs `hooks/worktabs-hook.sh`, which hands the payload to the `worktabs` on your `PATH`
(falling back to `target/release/worktabs` in the plugin folder). A rebuilt binary takes effect
on the next hook call. Without any `worktabs` the hook does nothing and never blocks Claude.

## Use

| Command | What it does |
| --- | --- |
| `worktabs tab [name]` | Opens the Claude tab in the current directory: Claude on top, a shell below for these commands. A new tab inside Zellij, a new session outside it. |
| `worktabs sync [name]` | Opens a tab for every worktree called `name` that has none, e.g. after you closed one. `name` defaults to this tab's feature name (Claude's tab name, or the part after `<repo>:` in a worktree tab). |
| `worktabs done [--yes] [--dry-run] [name]` | Finishes a feature: checks every worktree called `name` for uncommitted work and stops if there is any; otherwise closes their tabs, removes the worktrees, and deletes each branch that is merged, empty, or gone. Unmerged branches are kept. `--dry-run` only prints the plan. |
| `worktabs prune [--dry-run] [--no-fetch] [--yes]` | Lists all worktrees in the workspace with a state, and removes the finished ones after asking. |
| `worktabs doctor` | Checks the dependencies and their versions, the config, the layouts and the plugin. |
| `worktabs hook claude` | The hook itself; Claude runs it through `hooks/worktabs-hook.sh`. |

Flags may go before or after the name; `--help` works on every command. An unknown flag fails
with usage and changes nothing.

**The workspace** is the folder whose repos `sync`, `done`, `prune` and the tab cleanup search:
the folder you run them in; inside a repo or one of its worktrees, the folder that holds that repo
(so from `~/work`, `~/work/app` and `~/work/app/.claude/worktrees/x` it is `~/work`). The
`workspace` setting or `WORKTABS_WORKSPACE` overrides it. The hook uses Claude's `cwd` the same
way.

`done` and `prune` ask before removing anything. When Claude runs them there is no terminal to
ask in: they say so and remove nothing, unless given `--yes`.

States used by `done` and `prune` (after `git fetch --prune`):

| State | Meaning | Action |
| --- | --- | --- |
| `merged` | pushed, and every commit is in the default branch | remove worktree + branch |
| `gone` | its remote branch was deleted, and no work would be lost: every commit had been pushed, or its changes are already in the default branch (squash merge) | remove worktree + branch |
| `empty` | never pushed, no commits beyond the default branch | remove worktree + branch |
| `open` | anything else, including a deleted remote branch with commits that were never pushed | keep |
| `dirty` | uncommitted or untracked files | keep |

The default branch is `origin/HEAD`, else the first of `origin/main`, `origin/master`, `main`,
`master` that exists.

## Configuration

An optional TOML file at `$WORKTABS_CONFIG`, else `$XDG_CONFIG_HOME/worktabs/config.toml`, else
`~/.config/worktabs/config.toml`. Every key is optional:

```toml
workspace = "~/work"                     # default: derived from the current directory
worktree_dir = ".claude/worktrees"       # relative to each repo
worktree_layout = "~/layouts/wt.kdl"     # default: built in (nvim + lazygit)
agent_layout = "~/layouts/agent.kdl"     # default: built in (Claude + shell)
```

The built-in layouts are `layouts/worktree.kdl` and `layouts/agent.kdl`, compiled into the
binary. An unknown key, a syntax error or an absolute `worktree_dir` makes every command fail with
the file name and the problem; the hook then changes no tab.

Environment variables override the file (an empty value counts as unset):

| Variable | Overrides |
| --- | --- |
| `WORKTABS_WORKSPACE` | `workspace` |
| `WORKTABS_WORKTREE_DIR` | `worktree_dir` |
| `WORKTABS_WORKTREE_LAYOUT` | `worktree_layout` |
| `WORKTABS_AGENT_LAYOUT` | `agent_layout` |
| `WORKTABS_BIN_DIR` | where `install.sh` links the commands |
| `WORKTABS_CONFIG` | the config file's path |

Besides the config file, the only file `worktabs` keeps is an empty lock file
(`$XDG_RUNTIME_DIR/worktabs/<session>.lock`, else in the temp folder) that stops two hook runs
from opening the same tab. It is safe to delete. The tab names are the only state.

### Renamed from `cw`

The commands used to be called `cw-tab`, `cw-sync`, `cw-done` and `cw-prune`. For one release
they remain as shims that run `worktabs tab`, `sync`, `done` and `prune`, and `CW_WORKSPACE`,
`CW_WORKTREE_LAYOUT` and `CW_BIN_DIR` keep working when the `WORKTABS_*` name is unset.
`worktabs doctor` warns while they are set. Both go away in the next release.

## Limits

- The hook sees a worktree through Claude's `cwd` (it follows `cd` in Bash and
  `EnterWorktree`) and the `file_path` of Edit/Write. A command like `git -C <worktree> …`
  that never touches either is missed: run `worktabs sync`.
- A worktree tab you close comes back the next time Claude works in that worktree.
- A worktree removed outside Claude keeps its tab until Claude's next Bash or `ExitWorktree` call
  from a directory in the same workspace.
- **Any tab named `<workspace repo>:<something>` without a matching worktree is closed, also one
  you named yourself.** Zellij does not report a pane's working directory to the tool, so it
  cannot tell its own tabs from yours. The tab Claude is in is never closed. Unsaved nvim buffers
  in a closed tab are lost.
- `EnterWorktree` creates the worktree in the repo of Claude's **current** directory, and names
  the branch `worktree-<name>`. Worktrees are matched by folder name, not branch.
- `worktabs done` closes worktree tabs like any Zellij tab close: unsaved nvim buffers there are
  lost (nvim keeps its swap file). Save first.
- After `worktabs done`, a Claude session still `cd`'d into a removed worktree should be
  restarted.

## How it works

A Cargo workspace under `crates/`:

- `worktabs-core`: every decision (path matching, workspace, tab names, branch states, and the
  plans for hook, sync, done and prune) as pure code without I/O; it builds for `wasm32-wasip1`.
- `worktabs-zellij`, `worktabs-git`, `worktabs-agent`: adapters for `zellij action`, `git` and
  Claude's hook payload.
- `worktabs`: the command line, config loading, and the executor that runs a plan.

- The hook takes every path in the payload (`cwd`, `tool_input.file_path`,
  `tool_response.worktreePath`), resolves symlinks, keeps those inside
  `<repo>/<worktree_dir>/<name>`, and for each one without a `<repo>:<name>` tab runs
  `zellij action new-tab --no-focus --name <repo>:<name> --cwd <worktree>` with the worktree
  layout. One `list-panes` call describes every tab.
- After `Bash` and `ExitWorktree` the hook also closes each `<repo>:<name>` tab whose worktree
  folder is gone; `<repo>` is matched against the workspace repo names, longest first. Edit and
  Write outside a worktree make no Zellij call.
- `done` and `prune` close tabs by name with `close-tab-by-id`.

## Test

```sh
cargo test                                # unit, fixture and CLI tests; no Zellij needed
cargo test -p worktabs -- --ignored       # end to end, against a real Zellij
```

The end-to-end test uses a throwaway workspace and a throwaway Zellij session with a virtual
220×60 client (a detached session is 50×50 and cannot fit the layouts). It swaps nvim for a
shell that records its start directory, to check the tab opens in the worktree, and runs once
through `worktabs` and once through the `cw-*` shims. Your own sessions and repos are not
touched.
