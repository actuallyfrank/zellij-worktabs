#!/usr/bin/env bash
# Claude Code PostToolUse hook (matcher: EnterWorktree|ExitWorktree|Bash|Edit|Write).
# Gives every worktree Claude works in a Zellij tab of its own (nvim + lazygit, opened without
# taking focus), and names Claude's tab after the worktree while it is still "Tab #n".
# After Bash and ExitWorktree it closes the tabs of worktrees that no longer exist.
# Never blocks Claude: every path ends in exit 0.

[ -n "$ZELLIJ_PANE_ID" ] && [ -n "$ZELLIJ_SESSION_NAME" ] || exit 0
source "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../lib/common.sh"

input=$(cat)
paths=$(jq -r '[.cwd, .tool_input.file_path, .tool_response.worktreePath?] | map(select(type == "string")) | .[]' \
  <<<"$input" 2>/dev/null) || exit 0

while read -r path; do
  [ -n "$path" ] && cw_worktree_of "$path"
done <<<"$paths" | sort -u | while IFS=$'\t' read -r repo name; do
  cw_ensure_worktree "$ZELLIJ_PANE_ID" "$repo" "$name"
done

case "$(jq -r '.tool_name // empty' <<<"$input" 2>/dev/null)" in
  Bash | ExitWorktree)
    cw_close_orphan_tabs "$ZELLIJ_PANE_ID" "$(cw_workspace_of "$(jq -r '.cwd // empty' <<<"$input")")" ;;
esac

exit 0
