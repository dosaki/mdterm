# mdterm

A terminal that covers each finished Claude Code reply with its rendered
Markdown. The design is in
`docs/superpowers/specs/2026-12-20-markdown-terminal-design.md`.

## Pull requests

- PR titles are plain `type: description`. PR bodies say what changed for
  the user and list the hand checks still owed.
- Never push `main`. Every change goes through a pull request, pushed as
  `git push origin <branch>`.
- Never run `cargo fmt` on files you didn't write. Never request Copilot
  reviews.

## Pull requests bump the version

Every pull request that changes what ships bumps the version, in the same
pull request, so that merging it publishes a release. Merging to `main`
publishes `v<version>` whenever no release with that version exists yet;
a pull request that leaves the version alone releases nothing.

- Bump from the version on `main` (it may have moved since the branch was
  made), following semver and the pull request's commits:
  - a breaking change: the major version (minor before 1.0);
  - any `feat`: the minor version;
  - only `fix` or `perf`: the patch version;
  - only `docs`, `ci`, `test` or `chore`: no bump, since nothing ships.
- Set it with `sh scripts/set-version.sh <major.minor.patch>`, which keeps
  `src-tauri/tauri.conf.json`, `package.json`, `Cargo.toml` and
  `Cargo.lock` in step (CI fails when they disagree, via
  `sh scripts/check-version.sh`), and commit it on its own as
  `chore(release): <version>`.
- Bump once per pull request. If `main` moves on before the merge, redo
  the bump against `main`'s new version.

## Release notes

`RELEASE_NOTES.md` holds the notes for every version of the current major
release, newest first, each under a `# <version>` line. The release on
GitHub carries the top version's notes.

- With the bump, add a section at the top of `RELEASE_NOTES.md` for the
  new version: a line `# <version>`, then `## New` and `## Fixed` (leave
  out a group with nothing in it). Each bullet says what changed for the
  people who use mdterm, in plain words, not commit subjects, and together
  they cover everything the version ships. Leave the older sections as
  they are.
- A new major version starts the file afresh with its own section (0.x
  counts as one major, so the file starts afresh at 1.0.0).
- Commit it in the same `chore(release): <version>` commit as the bump.
  When the bump is redone, redo the top section with it.
- Before every push, check the top section still names the version and
  describes everything the branch ships. CI fails when its version
  differs from the version files.
- Write `\<word>`, not `<word>`, for a placeholder: Markdown drops an
  unescaped one as a tag.

## Commits

Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
PR bodies end with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.

## Building

- `pnpm install`, then `pnpm tauri build --debug --no-bundle` for a debug
  binary at `target/debug/mdterm`.
- Tests: `cargo test --workspace`, `pnpm test` (the app) and `pnpm -r test`
  (the packages), then `pnpm exec tsc --noEmit`.

## Lore

- **Pitfall:** `style-src 'unsafe-inline'` works only while `index.html` has no inline `<style>`; Tauri adds a nonce/hash for inline styles in the built HTML, which disables `'unsafe-inline'` for xterm's injected styles. (2026-12-21)
- **Tip:** Tauri applies the CSP only to assets served via `tauri://`; `pnpm tauri dev` loads from devUrl with no CSP, so check CSP changes in a built binary (`pnpm tauri build --debug --no-bundle`). `script-src` needs `'wasm-unsafe-eval'` for the Sixel decoder. (2026-12-21)
