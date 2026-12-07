# zellij-worktabs

Gives every git worktree your coding agent works in a Zellij tab of its own, with nvim and lazygit
already open in it. Today the agent is Claude Code, through a plugin hook.

A Zellij tab runs one Claude session. Every git worktree that session works in
(`<repo>/.claude/worktrees/<name>`) gets **a tab of its own**:

- named `<repo>:<name>`, e.g. `api:new-login`;
- nvim on the left and lazygit on the right, both started in the worktree;
- opened **without taking focus**: you stay on whatever tab you were looking at.

Claude's own tab is renamed to the worktree name while it still has its default name (`Tab #n`).
Claude may switch between worktrees and repos as often as it likes. A worktree's tab is closed
once the worktree is removed.
One feature across several repos uses the **same worktree name in every repo**, so `cw-sync`
and `cw-done` can find them all.

## Quickstart

Needs `zellij` ≥ 0.46, `jq`, `nvim`, `lazygit` and Claude Code, on macOS or Linux.

```sh
git clone https://github.com/actuallyfrank/zellij-worktabs.git
cd zellij-worktabs
./install.sh                    # cw-* commands into ~/.local/bin, plugin into Claude Code
```

Make sure `~/.local/bin` is on your `PATH`. Then, in a terminal:

```sh
cd ~/code/my-project            # a repo, or a folder of repos
cw-tab                          # Zellij tab with Claude on top and a shell below
```

1. Ask Claude to start a feature in a worktree (`EnterWorktree`, or `git worktree add` under
   `.claude/worktrees/<name>`). A `<repo>:<name>` tab with nvim and lazygit appears next to
   yours; Claude's tab is renamed to `<name>`.
2. Review in that tab while Claude keeps working. Each extra worktree, also in another repo, gets
   its own tab.
3. When the work is merged, run `cw-done <name>` in the shell: it removes the worktrees, their
   branches and their tabs, and stops if anything is uncommitted.

`cw-tab` is optional: the hook works in any Claude session started inside Zellij.

## Install

```sh
./install.sh
```

Safe to run again, also after moving the repo.

- Symlinks `bin/*` into `~/.local/bin` (and removes links to commands that no longer exist).
- Installs the hook as a **Claude Code plugin at user scope**, so it runs in every Claude
  session (outside Zellij it exits at once). This repo is its own marketplace
  (`.claude-plugin/marketplace.json`, plugin in `.claude-plugin/plugin.json`), added by its local
  path, so Claude reads the plugin **in place**: edits to `hooks/` and `lib/` apply on the next
  hook call, edits to `plugin.json` after `/reload-plugins` or a new session. By hand, from the
  repo:

  ```sh
  claude plugin marketplace add "$PWD" --scope user
  claude plugin install zellij-worktabs@zellij-worktabs --scope user
  ```

  Both land in `~/.claude/settings.json` (`extraKnownMarketplaces` + `enabledPlugins`). A
  marketplace remembers the path it was added from: after moving this repo, run `install.sh`
  again, which re-adds it from the new path. Check with `claude plugin list`:
  `zellij-worktabs@zellij-worktabs`, Scope user, Status ✔ enabled.

Zellij 0.46 is needed for `new-tab --no-focus`.

## Use

| Command | What it does |
| --- | --- |
| `cw-tab [name]` | Opens the Claude tab in the current directory: Claude on top, a shell below for these commands. A new tab inside Zellij, a new session outside it. |
| `cw-sync [name]` | Opens a tab for every worktree called `name` that has none, e.g. after you closed one. `name` defaults to this tab's feature name (Claude's tab name, or the part after `<repo>:` in a worktree tab). |
| `cw-done [--yes] [name]` | Finishes a feature: checks every worktree called `name` for uncommitted work and stops if there is any; otherwise closes their tabs, removes the worktrees, and deletes each branch that is merged, empty, or whose remote branch is gone. Unmerged branches are kept. |
| `cw-prune [--dry-run] [--no-fetch] [--yes]` | Lists all worktrees in the workspace with a state, and removes the finished ones after asking. |

**The workspace** is the folder whose repos `cw-sync`, `cw-done`, `cw-prune` and the tab cleanup
search: the folder you run them in; inside a repo or one of its worktrees, the folder that holds
that repo (so from `~/work`, `~/work/app` and `~/work/app/.claude/worktrees/x` it is `~/work`).
`CW_WORKSPACE` overrides it. The hook uses Claude's `cwd` the same way.

`cw-done` and `cw-prune` ask before removing anything. When Claude runs them there is no
terminal to ask in: they say so and remove nothing, unless given `--yes`.

States used by `cw-done` and `cw-prune` (after `git fetch --prune`):

| State | Meaning | Action |
| --- | --- | --- |
| `merged` | pushed, and every commit is in the default branch | remove worktree + branch |
| `gone` | its remote branch was deleted (completed PR, squash merge) | remove worktree + branch |
| `empty` | never pushed, no commits beyond the default branch | remove worktree + branch |
| `open` | anything else | keep |
| `dirty` | uncommitted or untracked files | keep |

## Limits

- The hook sees a worktree through Claude's `cwd` (it follows `cd` in Bash and
  `EnterWorktree`) and the `file_path` of Edit/Write. A command like `git -C <worktree> …`
  that never touches either is missed: run `cw-sync`.
- A worktree tab you close comes back the next time Claude works in that worktree.
- A worktree removed outside Claude keeps its tab until Claude's next Bash or `ExitWorktree` call
  from a directory in the same workspace.
- Any tab named `<workspace repo>:<something>` without a matching worktree is closed, also one you
  named yourself. The tab Claude is in is never closed. Unsaved nvim buffers in a closed tab are
  lost.
- `EnterWorktree` creates the worktree in the repo of Claude's **current** directory, and names
  the branch `worktree-<name>`. Worktrees are matched by folder name, not branch.
- `cw-done` closes worktree tabs like any Zellij tab close: unsaved nvim buffers there are lost
  (nvim keeps its swap file). Save first.
- After `cw-done`, a Claude session still `cd`'d into a removed worktree should be restarted.

## How it works

`lib/common.sh` holds all logic; the scripts are thin. The tab names are the only state.

- The hook takes every path in the payload (`cwd`, `tool_input.file_path`,
  `tool_response.worktreePath`), keeps those inside `<repo>/.claude/worktrees/<name>`, and for
  each one without a `<repo>:<name>` tab runs
  `zellij action new-tab --no-focus --layout layouts/worktree.kdl --name <repo>:<name> --cwd <worktree>`.
  `list-tabs` costs ~30 ms.
- After `Bash` and `ExitWorktree` the hook also closes each `<repo>:<name>` tab whose
  `<repo>/.claude/worktrees/<name>` folder is gone. Edit and Write outside a worktree make no
  Zellij call.
- `cw-done` and `cw-prune` close tabs by name with `close-tab-by-id`.

## Test

```sh
test/run.sh
```

End to end, against a throwaway workspace (`CW_WORKSPACE`) and a throwaway Zellij session with a virtual
220×60 client (a detached session is 50×50 and cannot fit the layouts). It swaps nvim for a
shell that records its start directory (`CW_WORKTREE_LAYOUT`), to check the tab opens in the
worktree. Your own sessions and repos are not touched.
