#!/bin/sh
# Claude Code PostToolUse hook: hands stdin to `worktabs hook claude`.
# Runs the worktabs on the PATH, else the one built in this repo; without either, exits 0 so
# Claude is never blocked.
if command -v worktabs >/dev/null 2>&1; then
  exec worktabs hook claude
fi
root="${CLAUDE_PLUGIN_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
if [ -x "$root/target/release/worktabs" ]; then
  exec "$root/target/release/worktabs" hook claude
fi
exit 0
