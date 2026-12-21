#!/bin/sh
# Fails when the version files disagree, or when RELEASE_NOTES.md does not
# lead with that version. Prints the version when all is well.
# Usage: sh scripts/check-version.sh [root folder]
set -eu
cd "${1:-$(dirname "$0")/..}"
tauri="$(node -p "require('./src-tauri/tauri.conf.json').version")"
pkg="$(node -p "require('./package.json').version")"
cargo_version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
if [ "$tauri" != "$pkg" ] || [ "$tauri" != "$cargo_version" ]; then
  echo "version mismatch: src-tauri/tauri.conf.json=$tauri package.json=$pkg Cargo.toml=$cargo_version" >&2
  echo "run: sh scripts/set-version.sh $tauri" >&2
  exit 1
fi
notes="$(sed -n 's/^# \(.*\)$/\1/p' RELEASE_NOTES.md | head -n 1)"
if [ "$notes" != "$tauri" ]; then
  echo "RELEASE_NOTES.md leads with '${notes:-nothing}', not $tauri: add a '# $tauri' section at its top" >&2
  exit 1
fi
echo "$tauri"
