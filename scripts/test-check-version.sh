#!/bin/sh
# Tests scripts/check-version.sh against copies of the version files.
# Usage: sh scripts/test-check-version.sh
set -u
here="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
failed=0

# A folder with the four version files and the notes, all at 0.0.1.
fresh() {
  rm -rf "$tmp/root"
  mkdir -p "$tmp/root/src-tauri"
  cp "$here/Cargo.toml" "$here/Cargo.lock" "$here/package.json" "$here/RELEASE_NOTES.md" "$tmp/root/"
  cp "$here/src-tauri/tauri.conf.json" "$tmp/root/src-tauri/"
  printf '# 0.0.1\n' > "$tmp/root/RELEASE_NOTES.md"
  sed -i.bak -E 's/^(version = ")[^"]+(")$/\10.0.1\2/' "$tmp/root/Cargo.toml" "$tmp/root/Cargo.lock"
  sed -i.bak -E 's/^(  "version": ")[^"]+(",)$/\10.0.1\2/' "$tmp/root/package.json" "$tmp/root/src-tauri/tauri.conf.json"
  rm -f "$tmp"/root/*.bak "$tmp"/root/src-tauri/*.bak
}

# expect <name> <exit code> <text the output must hold, or empty>
expect() {
  name="$1"; want="$2"; text="$3"
  out="$(sh "$here/scripts/check-version.sh" "$tmp/root" 2>&1)"
  code=$?
  if [ "$code" -ne "$want" ]; then
    echo "FAIL $name: exit $code, wanted $want"; echo "$out"; failed=1; return
  fi
  if [ -n "$text" ] && ! printf '%s' "$out" | grep -q "$text"; then
    echo "FAIL $name: output lacks '$text'"; echo "$out"; failed=1; return
  fi
  echo "ok   $name"
}

fresh
expect "all at 0.0.1" 0 ""

fresh
sed -i.bak -E 's/^(  "version": ")[^"]+(",)$/\10.0.2\2/' "$tmp/root/package.json"
expect "package.json at 0.0.2" 1 "package.json"

fresh
sed -i.bak -E 's/^(version = ")[^"]+(")$/\10.0.2\2/' "$tmp/root/Cargo.lock"
expect "Cargo.lock at another version" 1 "Cargo.lock"

fresh
printf '# 0.0.0\n' > "$tmp/root/RELEASE_NOTES.md"
expect "notes for 0.0.0" 1 "RELEASE_NOTES.md"

exit "$failed"
