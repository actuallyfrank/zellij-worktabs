# Shared helpers for zellij-worktabs. Source this file; don't run it.
#
# Model: a Zellij tab runs one Claude session. Every git worktree that session touches
# (<repo>/.claude/worktrees/<name>) gets a Zellij tab of its own, named "<repo>:<name>", with nvim
# and lazygit opened in the worktree. Tabs open without taking anyone's focus. The tab names are
# the only state: nothing is cached on disk.

CW_HOME="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CW_WORKTREE_LAYOUT="${CW_WORKTREE_LAYOUT:-$CW_HOME/layouts/worktree.kdl}"

cw_die() { echo "$(basename "$0"): $*" >&2; exit 1; }

cw_zj() { zellij --session "$ZELLIJ_SESSION_NAME" action "$@"; }

cw_panes_json() { cw_zj list-panes -a -j; }

cw_tabs_json() { cw_zj list-tabs -j; }

# Prints "<repo_dir><TAB><name>" when the path lies inside <repo>/.claude/worktrees/<name>.
cw_worktree_of() {
  [[ "$1" =~ ^(.+)/\.claude/worktrees/([^/]+)(/|$) ]] || return 1
  printf '%s\t%s\n' "${BASH_REMATCH[1]}" "${BASH_REMATCH[2]}"
}

# The folder whose repos the cw-* commands search: $CW_WORKSPACE if set; else, for a directory
# inside a repo or worktree, the folder that holds the main repo; else the directory itself.
# So from ~/work, ~/work/app or a worktree of ~/work/app it is ~/work.
cw_workspace_of() {
  local dir="${1:-$PWD}" common
  if [ -n "${CW_WORKSPACE:-}" ]; then printf '%s\n' "$CW_WORKSPACE"; return; fi
  if common=$(git -C "$dir" rev-parse --path-format=absolute --git-common-dir 2>/dev/null); then
    dirname "$(dirname "$common")"
    return
  fi
  (cd "$dir" 2>/dev/null && pwd) || printf '%s\n' "$dir"
}

cw_tab_label() { printf '%s:%s' "$(basename "$1")" "$2"; }

cw_tab_of_pane() {
  jq -r --argjson id "$2" 'first(.[] | select(.is_plugin == false and .id == $id) | .tab_id) // empty' <<<"$1"
}

cw_tab_name() {
  jq -r --argjson t "$2" 'first(.[] | select(.tab_id == $t) | .name) // empty' <<<"$1"
}

cw_tab_ids_named() {
  jq -r --arg n "$2" '.[] | select(.name == $n) | .tab_id' <<<"$1"
}

cw_is_default_tab_name() { [[ "$1" =~ ^Tab\ \#[0-9]+$ ]]; }

# The feature name of the tab <pane> is in: the Claude tab's own name, or the part after
# "<repo>:" in a worktree tab. Empty while the tab still has its default name.
cw_feature_of_pane() {
  local tabs name
  tabs=$(cw_tabs_json) || return 1
  name=$(cw_tab_name "$tabs" "$(cw_tab_of_pane "$(cw_panes_json)" "$1")")
  cw_is_default_tab_name "$name" && return 0
  printf '%s\n' "${name#*:}"
}

# Gives the worktree its own tab (if it has none) and names <pane>'s tab after the worktree
# while that tab still has its default name.
# Usage: cw_ensure_worktree <pane_id> <repo_dir> <name>
cw_ensure_worktree() {
  local pane="$1" repo="$2" name="$3"
  local wt="$repo/.claude/worktrees/$name" label tabs tab
  [ -d "$wt" ] || return 1
  label=$(cw_tab_label "$repo" "$name")
  tabs=$(cw_tabs_json) || return 1

  if [ -z "$(cw_tab_ids_named "$tabs" "$label")" ]; then
    cw_zj new-tab --no-focus --layout "$CW_WORKTREE_LAYOUT" \
      --name "$label" --cwd "$wt" >/dev/null
  fi

  tab=$(cw_tab_of_pane "$(cw_panes_json)" "$pane")
  if [ -n "$tab" ] && cw_is_default_tab_name "$(cw_tab_name "$tabs" "$tab")"; then
    cw_zj rename-tab-by-id "$tab" "$name" >/dev/null
  fi
}

cw_close_tab() {
  local label id
  [ -n "$ZELLIJ_SESSION_NAME" ] || return 0
  label=$(cw_tab_label "$1" "$2")
  for id in $(cw_tab_ids_named "$(cw_tabs_json)" "$label"); do
    cw_zj close-tab-by-id "$id" >/dev/null 2>&1
  done
}

# Closes "<repo>:<name>" tabs of the workspace's repos whose worktree folder is gone, except the
# tab <pane_id> is in.
# Usage: cw_close_orphan_tabs <pane_id> <workspace>
cw_close_orphan_tabs() {
  local tabs own="" id label repo
  tabs=$(cw_tabs_json) || return 1
  while IFS=$'\t' read -r id label; do
    repo="$2/${label%%:*}"
    [ -e "$repo/.git" ] && [ ! -d "$repo/.claude/worktrees/${label#*:}" ] || continue
    [ -n "$own" ] || own=$(cw_tab_of_pane "$(cw_panes_json)" "$1")
    [ -n "$own" ] && [ "$id" != "$own" ] && cw_zj close-tab-by-id "$id" >/dev/null 2>&1
  done < <(jq -r '.[] | select(.name | contains(":")) | "\(.tab_id)\t\(.name)"' <<<"$tabs")
}

# Worktree directories named <name> across all repos in the workspace.
# Usage: cw_worktrees_named <name> <workspace>
cw_worktrees_named() {
  local wt
  for wt in "$2"/*/.claude/worktrees/"$1"; do
    [ -d "$wt" ] && printf '%s\n' "$wt"
  done
}

cw_default_branch() {
  local repo="$1" ref
  ref=$(git -C "$repo" symbolic-ref --quiet --short refs/remotes/origin/HEAD 2>/dev/null) && { echo "$ref"; return; }
  for ref in origin/main origin/master main master; do
    git -C "$repo" rev-parse --verify --quiet "$ref" >/dev/null && { echo "$ref"; return; }
  done
}

cw_fetch() { GIT_TERMINAL_PROMPT=0 git -C "$1" fetch --prune --quiet 2>/dev/null; }

# Classifies a clean worktree's branch:
#   empty  never pushed, no commits beyond the default branch
#   merged pushed, and every commit is in the default branch
#   gone   its upstream branch was deleted (PR completed and branch removed)
#   open   anything else: keep it
cw_branch_state() {
  local repo="$1" branch="$2" base
  [ -n "$branch" ] || { echo open; return; }
  base=$(cw_default_branch "$repo")
  if [ -n "$base" ] && git -C "$repo" merge-base --is-ancestor "refs/heads/$branch" "$base" 2>/dev/null; then
    if git -C "$repo" rev-parse --verify --quiet "$branch@{upstream}" >/dev/null 2>&1; then echo merged; else echo empty; fi
    return
  fi
  [ "$(git -C "$repo" for-each-ref --format='%(upstream:track)' "refs/heads/$branch")" = "[gone]" ] && { echo gone; return; }
  echo open
}

cw_is_dirty() { [ -n "$(git -C "$1" status --porcelain 2>/dev/null)" ]; }

cw_branch_of() { git -C "$1" symbolic-ref --quiet --short HEAD 2>/dev/null; }

# Removes a clean worktree; deletes its branch when the state says it is safe.
cw_remove_worktree() {
  local repo="$1" wt="$2" branch="$3" state="$4"
  git -C "$repo" worktree remove "$wt" || return 1
  # -D, not -d: cw_branch_state already checked the branch against the default branch, while -d
  # would compare with whatever the main checkout has checked out.
  case "$state" in
    empty|merged|gone) [ -n "$branch" ] && git -C "$repo" branch -D "$branch" >/dev/null ;;
  esac
  git -C "$repo" worktree prune
}

cw_confirm() {
  local answer
  # No terminal when an agent runs the command: say so instead of failing on /dev/tty.
  if ! { : </dev/tty; } 2>/dev/null; then
    echo "No terminal to ask \"$1\". Run this in a shell, or pass --yes." >&2
    return 1
  fi
  read -r -p "$1 [y/N] " answer </dev/tty
  [[ "$answer" =~ ^[yY]$ ]]
}
