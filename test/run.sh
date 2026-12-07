#!/usr/bin/env bash
# End-to-end test against a throwaway Zellij session and a throwaway workspace.
# Touches none of your own sessions or repos. Usage: test/run.sh
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TMP="$(cd "$(mktemp -d "${TMPDIR:-/tmp}/cw-test.XXXXXX")" && pwd -P)"
SESSION="cw-test-$$"
export CW_WORKSPACE="$TMP/ws"
export CW_WORKTREE_LAYOUT="$TMP/worktree.kdl"
export PATH="$HERE/bin:$PATH"
fails=0

pass() { echo "  ok   $1"; }
fail() { echo "  FAIL $1"; fails=$((fails + 1)); }
check() { if eval "$2"; then pass "$1"; else fail "$1"; fi; }

z() { zellij --session "$SESSION" action "$@"; }
panes() { z list-panes -a -j; }
tabs() { z list-tabs -j; }
pane_id() { panes | jq -r --arg t "$1" 'first(.[] | select(.is_plugin == false and .title == $t) | .id) // empty'; }
count_tabs() { tabs | jq --arg n "$1" '[.[] | select(.name == $n)] | length'; }
tab_id() { tabs | jq -r --arg n "$1" 'first(.[] | select(.name == $n) | .tab_id) // empty'; }
tab_panes() { panes | jq -r --argjson t "$1" '[.[] | select(.is_plugin == false and .tab_id == $t) | .title] | sort | join(",")'; }
active_tab() { tabs | jq -r 'first(.[] | select(.active) | .tab_id)'; }
tab_name() { tabs | jq -r --argjson t "$1" 'first(.[] | select(.tab_id == $t) | .name)'; }
hook() { printf '%s' "$1" | ZELLIJ_SESSION_NAME="$SESSION" ZELLIJ_PANE_ID="$CLAUDE" "$HERE/hooks/cw-track.sh"; }

cleanup() {
  zellij kill-session "$SESSION" >/dev/null 2>&1
  zellij delete-session "$SESSION" >/dev/null 2>&1
  [ -n "${CLIENT_PID:-}" ] && pkill -P "$CLIENT_PID" >/dev/null 2>&1
  rm -rf "$TMP"
}
trap cleanup EXIT

echo "workspace: $CW_WORKSPACE"
mkdir -p "$CW_WORKSPACE"
for r in repo-a repo-b; do
  git -C "$CW_WORKSPACE" init -q -b main "$r"
  git -C "$CW_WORKSPACE/$r" -c user.email=t@t -c user.name=t commit -q --allow-empty -m init
  git -C "$CW_WORKSPACE/$r" worktree add -q ".claude/worktrees/feat-x" -b feat-x
done
git -C "$CW_WORKSPACE/repo-a/.claude/worktrees/feat-x" -c user.email=t@t -c user.name=t commit -q --allow-empty -m work
WT_A="$CW_WORKSPACE/repo-a/.claude/worktrees/feat-x"
WT_B="$CW_WORKSPACE/repo-b/.claude/worktrees/feat-x"

# The real worktree layout, except that "nvim" records the directory it starts in.
sed "s#pane name=\"nvim\" command=\"nvim\" size=\"55%\" focus=true#pane name=\"nvim\" command=\"bash\" size=\"55%\" focus=true { args \"-c\" \"pwd >> $TMP/cwds.txt; exec sleep 600\"; }#" \
  "$HERE/layouts/worktree.kdl" > "$CW_WORKTREE_LAYOUT"
sed 's/command="claude"/command="bash"/' "$HERE/layouts/agent.kdl" > "$TMP/agent.kdl"

# A background session only gets a real size once a client is attached; give it a 220x60 pty.
zellij attach -b "$SESSION" >/dev/null 2>&1
(sleep 600 | script -q /dev/null bash -c "stty cols 220 rows 60; exec zellij attach $SESSION") >/dev/null 2>&1 &
CLIENT_PID=$!
sleep 2

z new-tab --layout "$TMP/agent.kdl" --cwd "$CW_WORKSPACE" >/dev/null
sleep 2
CLAUDE=$(pane_id claude)
SHELL_PANE=$(pane_id shell)
AGENT_TAB=$(panes | jq -r --argjson id "$CLAUDE" 'first(.[] | select(.id == $id and .is_plugin == false) | .tab_id)')
z go-to-tab-by-id 0   # the user is looking at another tab
sleep 0.5

echo "layout"
check "claude and shell panes exist" '[ -n "$CLAUDE" ] && [ -n "$SHELL_PANE" ]'
check "the worktree layout parses" 'grep -q "exec sleep 600" "$CW_WORKTREE_LAYOUT"'

echo "hook: Claude enters repo-a's worktree"
hook "{\"tool_name\":\"EnterWorktree\",\"cwd\":\"$WT_A\",\"tool_response\":{\"worktreePath\":\"$WT_A\"}}"
sleep 1.5
TAB_A=$(tab_id "repo-a:feat-x")
check "a tab named repo-a:feat-x opens" '[ "$(count_tabs "repo-a:feat-x")" = 1 ]'
check "it holds nvim and lazygit" '[ "$(tab_panes "$TAB_A")" = "lazygit,nvim" ]'
check "they start in the worktree" 'grep -qx "$WT_A" "$TMP/cwds.txt"'
check "Claude's tab is renamed to feat-x" '[ "$(tab_name "$AGENT_TAB")" = "feat-x" ]'
check "the user stays on their own tab" '[ "$(active_tab)" = 0 ]'

echo "hook: same worktree again"
hook "{\"tool_name\":\"Bash\",\"cwd\":\"$WT_A/src\"}"
sleep 1
check "no second tab" '[ "$(count_tabs "repo-a:feat-x")" = 1 ]'

echo "hook: Edit in repo-b's worktree from the workspace root"
hook "{\"tool_name\":\"Edit\",\"cwd\":\"$CW_WORKSPACE\",\"tool_input\":{\"file_path\":\"$WT_B/README.md\"}}"
sleep 1.5
check "a tab named repo-b:feat-x opens" '[ "$(count_tabs "repo-b:feat-x")" = 1 ]'
check "Claude's tab name is unchanged" '[ "$(tab_name "$AGENT_TAB")" = "feat-x" ]'
check "the user still stays on their own tab" '[ "$(active_tab)" = 0 ]'

echo "workspace detection (without CW_WORKSPACE)"
ws_of() { (unset CW_WORKSPACE; source "$HERE/lib/common.sh"; cw_workspace_of "$1"); }
check "from the workspace folder: itself" '[ "$(ws_of "$CW_WORKSPACE")" = "$CW_WORKSPACE" ]'
check "from a repo: the folder holding it" '[ "$(ws_of "$CW_WORKSPACE/repo-a")" = "$CW_WORKSPACE" ]'
check "from a worktree: the folder holding its main repo" '[ "$(ws_of "$WT_A")" = "$CW_WORKSPACE" ]'
check "from a subfolder of a worktree: the same" 'mkdir -p "$WT_A/sub" && [ "$(ws_of "$WT_A/sub")" = "$CW_WORKSPACE" ] && rmdir "$WT_A/sub"'

echo "hook: no-ops"
before=$(tabs | jq length)
hook "{\"tool_name\":\"Bash\",\"cwd\":\"$CW_WORKSPACE/repo-a\"}"
printf '{"cwd":"%s"}' "$WT_A" | env -u ZELLIJ_PANE_ID -u ZELLIJ_SESSION_NAME "$HERE/hooks/cw-track.sh"; rc=$?
hook 'not json'; rc2=$?
sleep 1
check "main checkout, outside Zellij and bad input change nothing" '[ "$(tabs | jq length)" = "$before" ]'
check "hook always exits 0" '[ "$rc" = 0 ] && [ "$rc2" = 0 ]'

echo "cw-sync"
z close-tab-by-id "$(tab_id "repo-b:feat-x")"
sleep 1
ZELLIJ_SESSION_NAME="$SESSION" ZELLIJ_PANE_ID="$SHELL_PANE" cw-sync >/dev/null
sleep 1.5
check "reopens the closed tab" '[ "$(count_tabs "repo-b:feat-x")" = 1 ]'
check "leaves the open one single" '[ "$(count_tabs "repo-a:feat-x")" = 1 ]'
check "takes the feature name from a worktree tab too" \
  '(source "$HERE/lib/common.sh"; ZELLIJ_SESSION_NAME="$SESSION"; [ "$(cw_feature_of_pane "$(pane_id lazygit)")" = feat-x ])'

echo "hook: worktree removed"
WT_DOOMED="$CW_WORKSPACE/repo-a/.claude/worktrees/doomed"
git -C "$CW_WORKSPACE/repo-a" worktree add -q "$WT_DOOMED" -b doomed
hook "{\"tool_name\":\"EnterWorktree\",\"cwd\":\"$WT_DOOMED\"}"
z new-tab --no-focus --name "notes:todo" >/dev/null
sleep 1.5
DOOMED_PANE=$(panes | jq -r --argjson t "$(tab_id "repo-a:doomed")" 'first(.[] | select(.is_plugin == false and .tab_id == $t) | .id)')
git -C "$CW_WORKSPACE/repo-a" worktree remove "$WT_DOOMED"

printf '{"tool_name":"Bash","cwd":"%s"}' "$CW_WORKSPACE" \
  | ZELLIJ_SESSION_NAME="$SESSION" ZELLIJ_PANE_ID="$DOOMED_PANE" "$HERE/hooks/cw-track.sh"
sleep 1
check "never closes the tab Claude is in" '[ "$(count_tabs "repo-a:doomed")" = 1 ]'

hook "{\"tool_name\":\"ExitWorktree\",\"cwd\":\"$CW_WORKSPACE/repo-a\"}"
sleep 1
check "closes the tab after ExitWorktree" '[ "$(count_tabs "repo-a:doomed")" = 0 ]'
check "keeps tabs of existing worktrees" '[ "$(count_tabs "repo-a:feat-x")" = 1 ] && [ "$(count_tabs "repo-b:feat-x")" = 1 ]'
check "keeps tabs that are not about a workspace repo" '[ "$(count_tabs "notes:todo")" = 1 ]'
check "keeps Claude's tab" '[ "$(tab_name "$AGENT_TAB")" = "feat-x" ]'

git -C "$CW_WORKSPACE/repo-a" worktree add -q "$WT_DOOMED" doomed
hook "{\"tool_name\":\"EnterWorktree\",\"cwd\":\"$WT_DOOMED\"}"
sleep 1.5
git -C "$CW_WORKSPACE/repo-a" worktree remove "$WT_DOOMED"
hook "{\"tool_name\":\"Bash\",\"cwd\":\"$CW_WORKSPACE\"}"
sleep 1
check "closes the tab after a Bash removal" '[ "$(count_tabs "repo-a:doomed")" = 0 ]'
git -C "$CW_WORKSPACE/repo-a" branch -q -D doomed
z close-tab-by-id "$(tab_id "notes:todo")"

echo "cw-done"
touch "$WT_A/wip.txt"
ZELLIJ_SESSION_NAME="$SESSION" ZELLIJ_PANE_ID="$SHELL_PANE" cw-done --yes >/dev/null 2>&1
check "refuses with uncommitted work" '[ -d "$WT_A" ] && [ -d "$WT_B" ] && [ "$(count_tabs "repo-a:feat-x")" = 1 ]'
rm "$WT_A/wip.txt"
ZELLIJ_SESSION_NAME="$SESSION" ZELLIJ_PANE_ID="$SHELL_PANE" cw-done --yes >/dev/null 2>&1
sleep 1
check "removes both worktrees" '[ ! -d "$WT_A" ] && [ ! -d "$WT_B" ]'
check "closes their tabs" '[ "$(count_tabs "repo-a:feat-x")" = 0 ] && [ "$(count_tabs "repo-b:feat-x")" = 0 ]'
check "keeps Claude's tab" '[ -n "$(tab_name "$AGENT_TAB")" ]'
check "keeps repo-a branch (unmerged commit)" 'git -C "$CW_WORKSPACE/repo-a" rev-parse --verify -q feat-x >/dev/null'
check "deletes repo-b branch (empty)" '! git -C "$CW_WORKSPACE/repo-b" rev-parse --verify -q feat-x >/dev/null'

echo "cw-prune"
A="$CW_WORKSPACE/repo-a"
WTS="$A/.claude/worktrees"
commit() { git -C "$1" -c user.email=t@t -c user.name=t commit -q --allow-empty -m "$2"; }
git init -q --bare "$TMP/origin-a.git"
git -C "$A" remote add origin "$TMP/origin-a.git"
git -C "$A" push -q -u origin main
# merged: pushed, then merged into origin/main
git -C "$A" worktree add -q "$WTS/merged" -b merged
commit "$WTS/merged" m
git -C "$WTS/merged" push -q -u origin merged
git -C "$A" merge -q --ff-only merged && git -C "$A" push -q origin main
# gone: pushed, then the remote branch was deleted (a completed, squashed PR)
git -C "$A" worktree add -q "$WTS/gone" -b gone
commit "$WTS/gone" g
git -C "$WTS/gone" push -q -u origin gone
git -C "$A" push -q origin --delete gone
# empty: never got a commit
git -C "$A" worktree add -q "$WTS/empty" -b empty
# open: unmerged work that was never pushed
git -C "$A" worktree add -q "$WTS/open" -b open
commit "$WTS/open" o
# dirty: uncommitted work
git -C "$A" worktree add -q "$WTS/dirty" -b dirty
touch "$WTS/dirty/wip.txt"
out=$(cw-prune --dry-run)
row() { grep -Eq "^repo-a +$1 +$2 +$3\$" <<<"$out"; }
check "merged -> remove" 'row merged merged remove'
check "gone -> remove (after fetch --prune)" 'row gone gone remove'
check "empty -> remove" 'row empty empty remove'
check "open -> keep" 'row open open keep'
check "dirty -> keep" 'row dirty dirty keep'
check "dry run removes nothing" '[ -d "$WTS/merged" ] && [ -d "$WTS/gone" ]'
cw-prune --yes >/dev/null
check "removes merged, gone and empty" '[ ! -d "$WTS/merged" ] && [ ! -d "$WTS/gone" ] && [ ! -d "$WTS/empty" ]'
check "keeps open and dirty" '[ -d "$WTS/open" ] && [ -d "$WTS/dirty" ]'
check "deletes branches of removed worktrees" '[ -z "$(git -C "$A" branch --list merged gone empty)" ]'
check "keeps branches of kept worktrees" '[ -n "$(git -C "$A" branch --list open)" ] && [ -n "$(git -C "$A" branch --list dirty)" ]'

echo
if [ "$fails" = 0 ]; then echo "all passed"; else echo "$fails failed"; exit 1; fi
