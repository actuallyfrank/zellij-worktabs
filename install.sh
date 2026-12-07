#!/usr/bin/env bash
# Installs zellij-worktabs. Safe to run again.
#  1. Symlinks bin/* into ~/.local/bin, so edits here take effect at once.
#  2. Installs the hook as a Claude Code plugin at user scope, so it runs in every Claude session.
#     This repo is its own marketplace, added by its local path, so Claude reads the plugin in
#     place. Outside Zellij the hook exits at once.
set -e
source "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/lib/common.sh"

bin_dir="${CW_BIN_DIR:-$HOME/.local/bin}"
mkdir -p "$bin_dir"
# Drop dangling links to cw-* commands: removed commands, or an older name or location of this repo.
for link in "$bin_dir"/cw-*; do
  if [ -L "$link" ] && [[ "$(readlink "$link")" == */zellij-agent/bin/* || "$(readlink "$link")" == */zellij-worktabs/bin/* ]] && [ ! -e "$link" ]; then
    rm "$link" && echo "removed stale $link"
  fi
done
for f in "$CW_HOME"/bin/*; do
  ln -sfn "$f" "$bin_dir/$(basename "$f")"
  echo "linked $bin_dir/$(basename "$f")"
done
case ":$PATH:" in *":$bin_dir:"*) ;; *) echo "note: $bin_dir is not on your PATH" ;; esac

# A marketplace keeps the path it was added from. Drop one still registered under the old name
# (zellij-agent), or under this name from another path, before adding this repo.
for mk in zellij-agent zellij-worktabs; do
  known=$(jq -r --arg m "$mk" '.[$m].source.path // empty' "$HOME/.claude/plugins/known_marketplaces.json" 2>/dev/null || true)
  if [ -n "$known" ] && { [ "$mk" != zellij-worktabs ] || [ "$known" != "$CW_HOME" ]; }; then
    claude plugin uninstall "$mk@$mk" --scope user >/dev/null 2>&1 || true
    claude plugin marketplace remove "$mk"
  fi
done
claude plugin marketplace add "$CW_HOME" --scope user
claude plugin install zellij-worktabs@zellij-worktabs --scope user
