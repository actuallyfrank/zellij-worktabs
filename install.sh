#!/usr/bin/env bash
# Installs zellij-worktabs. Safe to run again.
#  1. Builds the worktabs binary from this repo (needs a Rust toolchain).
#  2. Symlinks worktabs and the legacy cw-* commands into $WORKTABS_BIN_DIR (default ~/.local/bin).
#  3. Installs the hook as a Claude Code plugin at user scope, so it runs in every Claude session.
#     This repo is its own marketplace, added by its local path. Outside Zellij the hook exits at once.
set -euo pipefail
here="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"

die() { echo "install.sh: $*" >&2; exit 1; }

if [ -z "${WORKTABS_BIN_DIR:-}" ] && [ -n "${CW_BIN_DIR:-}" ]; then
  echo "note: CW_BIN_DIR is deprecated, use WORKTABS_BIN_DIR"
fi
bin_dir="${WORKTABS_BIN_DIR:-${CW_BIN_DIR:-$HOME/.local/bin}}"

# Build first: if this fails, nothing is linked or installed.
command -v cargo >/dev/null 2>&1 \
  || die "a Rust toolchain is needed to build worktabs: install it from https://rustup.rs, then run this again"
cargo build --release --locked --manifest-path "$here/Cargo.toml" -p worktabs \
  || die "building worktabs failed; nothing was installed"

mkdir -p "$bin_dir"
# Drop dangling links of ours: removed commands, or an older name or location of this repo.
for link in "$bin_dir"/worktabs "$bin_dir"/cw-*; do
  [ -L "$link" ] && [ ! -e "$link" ] || continue
  case "$(readlink "$link")" in
    */zellij-worktabs/* | */zellij-agent/*) rm "$link" && echo "removed stale $link" ;;
  esac
done
for f in "$here/target/release/worktabs" "$here"/bin/cw-*; do
  ln -sfn "$f" "$bin_dir/$(basename "$f")"
  echo "linked $bin_dir/$(basename "$f")"
done
case ":$PATH:" in *":$bin_dir:"*) ;; *) echo "note: $bin_dir is not on your PATH" ;; esac

# A marketplace keeps the path it was added from. Drop any registered under the old name
# (zellij-agent) or under this name, then add this repo again from where it is now.
command -v claude >/dev/null 2>&1 || die "claude not found: install Claude Code, then run this again"
for mk in zellij-agent zellij-worktabs; do
  claude plugin uninstall "$mk@$mk" --scope user >/dev/null 2>&1 || true
  claude plugin marketplace remove "$mk" >/dev/null 2>&1 || true
done
claude plugin marketplace add "$here" --scope user
claude plugin install zellij-worktabs@zellij-worktabs --scope user
