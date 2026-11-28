#!/bin/sh
# curl -fsSL https://raw.githubusercontent.com/spa77k/enter-guard/main/scripts/install-mac.sh | sh
set -eu
dest=/Applications
[ -w "$dest" ] || { dest="$HOME/Applications"; mkdir -p "$dest"; }
tmp="$(mktemp -d)"
curl -fsSL https://github.com/spa77k/enter-guard/releases/latest/download/EnterGuard-mac.zip -o "$tmp/EnterGuard-mac.zip"
pkill -x enter-guard 2>/dev/null || true
rm -rf "$dest/EnterGuard.app"
ditto -x -k "$tmp/EnterGuard-mac.zip" "$dest"
rm -rf "$tmp"
echo "EnterGuard を $dest に入れました。"
open "$dest/EnterGuard.app"
