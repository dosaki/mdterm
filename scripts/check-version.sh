#!/bin/sh
# Fails when the version files disagree, or when RELEASE_NOTES.md does not
# lead with that version. Prints the version when all is well.
# Usage: sh scripts/check-version.sh [root folder]
set -eu
cd "${1:-$(dirname "$0")/..}"
tauri="$(node -p "require('./src-tauri/tauri.conf.json').version")"
pkg="$(node -p "require('./package.json').version")"
cargo_version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
# The mdterm package's own entry in Cargo.lock.
lock="$(awk '/^name = "mdterm"$/ { found = 1; next } found && /^version = / { gsub(/version = |"/, ""); print; exit }' Cargo.lock)"
bad=""
[ "$pkg" = "$tauri" ] || bad="$bad package.json=$pkg"
[ "$cargo_version" = "$tauri" ] || bad="$bad Cargo.toml=$cargo_version"
[ "$lock" = "$tauri" ] || bad="$bad Cargo.lock=$lock"
if [ -n "$bad" ]; then
  echo "version mismatch: src-tauri/tauri.conf.json is $tauri, but$bad" >&2
  echo "run: sh scripts/set-version.sh $tauri" >&2
  exit 1
fi
notes="$(sed -n 's/^# \(.*\)$/\1/p' RELEASE_NOTES.md | head -n 1)"
if [ "$notes" != "$tauri" ]; then
  echo "RELEASE_NOTES.md leads with '${notes:-nothing}', not $tauri: add a '# $tauri' section at its top" >&2
  exit 1
fi
echo "$tauri"
