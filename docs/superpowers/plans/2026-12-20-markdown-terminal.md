# Markdown Terminal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A macOS terminal app (tabs, login shell, any program) that covers each finished Claude Code reply with its rendered Markdown, read from Claude's transcript, and ships through GitHub releases like Maya.

**Architecture:** There are three parts.
- **The `swap` library** (`packages/swap`, TypeScript, no Tauri imports). It finds a reply's rows in an xterm.js buffer and lays rendered Markdown over them.
- **The Rust backend** (`src-tauri`). It hosts a pty per tab, recognises Claude in a tab's foreground process, watches that Claude's transcripts, streams replies to the tab, and serves the image files those replies name.
- **The app shell** (`src`). It joins one xterm and one `swap` instance per tab to the backend.

**Tech Stack:**
- Tauri 2; Rust with `portable-pty` 0.9, `notify` 8, `serde_json` and `libc`.
- TypeScript built with Vite, managed with pnpm.
- `@xterm/xterm` 6, `@xterm/addon-fit`, `@xterm/addon-image` and `@xterm/headless`.
- `marked`, `dompurify` and `highlight.js` (`lib/common`).
- vitest and jsdom for unit tests, `@playwright/test` for the overlay checks.

**Spec:** `docs/superpowers/specs/2026-12-20-markdown-terminal-design.md`

## Global Constraints

**Platform and scope**
- macOS first; the code must also build on Linux. Windows is out of scope.
- Claude only. Codex isn't built, but nothing may assume there is a single agent (`Reply.agent` is `"claude"`).

**Copy and keys**
- The user-facing copy is:
  - the setting: "Render Claude replies" (on by default);
  - the raw-view shortcut: Cmd+Shift+R, or Ctrl+Shift+R elsewhere;
  - the badge: "N rendered".
- Shell keys: Cmd+C and Cmd+V copy and paste on macOS, Ctrl+Shift+C and Ctrl+Shift+V elsewhere. Plain Ctrl+C goes to the program. Cmd+T opens a tab, Cmd+W closes one, and Cmd+1 to Cmd+9 switch tabs.

**The shell's environment**
- Scrollback is 10,000 lines.
- `TERM=xterm-256color` and `COLORTERM=truecolor`.
- Remove `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_EFFORT` and every `CLAUDE_CODE_*` variable.
- The flag added to every `claude`: `--settings '{"tui":"default"}'`, placed before the user's own arguments.

**Matching**
- Start pattern: `/^\s{0,2}[⏺●]\s?/`.
- Key: the first 40 characters of `alnum(visibleText)`. Tail: the last 20.
- Re-check debounce: 120 ms.
- When a reply is found more than once, the last hit wins.
- A reply that can't be matched is never covered.

**Images**
- PNG, JPEG, GIF or WebP, judged by the file's first bytes, and at most 10 MB.
- Only paths named in a reply the backend sent.
- After joining a relative path to `cwd`, no `..` may remain.
- `https://` images load only when clicked.

**Transcripts and agents**
- The projects folder is `$CLAUDE_CONFIG_DIR/projects`, with `CLAUDE_CONFIG_DIR` read from the Claude process's own environment, or `~/.claude/projects`.
- History: the last 200 assistant text blocks from each of the slug's 3 most recently modified transcripts.
- Agent check: after 300 ms of quiet output, at most once a second.

**Repo rules (as in Maya)**
- Never push `main`, except the one-time first push in Task 0. Everything else goes through pull requests, pushed as `git push origin <branch>`.
- PR titles are plain `type: description`.
- Bump the version once per PR with `sh scripts/set-version.sh <x.y.z>`. Commit the bump on its own as `chore(release): <x.y.z>`, with the new `RELEASE_NOTES.md` section (`# <version>`, `## New`, `## Fixed`).
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. PR bodies end with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
- Never run `cargo fmt` on files you didn't write. Never request Copilot reviews.

## Review Focus

1. **The tail never appears on screen.** This happens when Claude reflows a wide table, or a reply has wide characters. Expected: no cover; Claude's own text stays. Tested in Task 3 (`never covers when the tail is missing`).
2. **Two replies with the same short text** ("Done.") in one session. Expected: each gets its own rows; no row is covered twice. Tested in Task 3 (`duplicate replies claim different rows`).
3. **`clear`, Ctrl+L or a scrollback trim removes rows under a cover.** Expected: the cover disappears and is not left floating over other text. Tested in Task 4 (`covers vanish when the screen is cleared`).
4. **An image path with spaces or percent-encoding** (`![s](my%20shot.png)`, `![s](<my shot.png>)`). Expected: it loads. Tested in Task 7 (`resolves encoded and bracketed paths`).
5. **A transcript of tens of MB** (a long Claude session). Expected: opening a tab with it and resuming takes well under a second. History reads only the last 4 MB of each file. Tested in Task 6 (`history reads only the tail of a large file`).

## File structure

```
Cargo.toml                    workspace; [workspace.package] version
package.json                  root app (name "mdterm"); pnpm workspace root
pnpm-workspace.yaml           packages: ["packages/*"]
index.html, vite.config.ts, vitest.config.ts, tsconfig.json
src/main.ts                   boot: tab bar, settings menu events
src/tab.ts                    one tab: xterm + addons + swap + backend channel
src/tabs.ts                   tab list, switching, titles, badge
src/keys.ts (+ keys.test.ts)  app shortcuts → actions
src/theme.ts                  light/dark xterm themes following the system
src/backend.ts                typed wrappers for the Tauri commands and frames
src/styles.css
packages/swap/src/normalise.ts   alnum, visibleText, signatures
packages/swap/src/match.ts       finding replies in a buffer (pure, no DOM)
packages/swap/src/render.ts      Markdown → sanitised element
packages/swap/src/overlay.ts     the layer, blocks, positioning, wheel, pop-over
packages/swap/src/index.ts       attach()
packages/swap/src/styles.css
packages/swap/test/fixtures/*.jsonl   recordings copied from spike/recordings
packages/swap/test/replay.ts          replays a recording into @xterm/headless
packages/swap/test/page/              Vite page for the Playwright overlay checks
src-tauri/src/lib.rs          Tauri setup, commands, protocol registration
src-tauri/src/tabs.rs         pty per tab, frames, agent loop
src-tauri/src/env.rs          the shell's environment
src-tauri/src/integration.rs  zsh ZDOTDIR files and the claude shim
src-tauri/src/procinfo.rs     foreground process: path, argv, env, cwd, start
src-tauri/src/agent.rs        is this Claude; its projects folder; slug
src-tauri/src/transcript.rs   reading transcripts into replies
src-tauri/src/images.rs       mdimg:// protocol, allow-list, checks
src-tauri/src/settings.rs     settings.json in the app config folder
scripts/set-version.sh, scripts/check-version.sh
.github/workflows/ci.yml, build.yml, release.yml
CLAUDE.md, README.md, RELEASE_NOTES.md
```

## Pull requests

| PR | Branch | Tasks | Version |
|---|---|---|---|
| 1 | `feat/plain-terminal` | 1–2 | 0.1.0 |
| 2 | `feat/render-replies` | 3–9 | 0.2.0 |
| 3 | `feat/updater` | 10 | 0.3.0 |

Each PR is opened when its tasks are done, with the version bump as its
last commit. The PR body says what changed for the user and lists the
hand checks still owed.

---

### Task 0: Publish the repo

**Files:** none new (the repo has the spec, the spike and this plan).

- [ ] **Step 1:** Commit this plan:
  `git add -- docs/superpowers/plans && git commit -m "docs: build plan for the Markdown terminal"`.
- [ ] **Step 2:** `gh repo create dosaki/mdterm --public --source . --remote origin --push`.
  Expected: the repo exists with `main` holding the docs and the spike. This is the only push to `main`.
- [ ] **Step 3:** In the repo settings, protect `main`: require a pull request to merge.
  `gh api -X PUT repos/dosaki/mdterm/branches/main/protection` with `required_pull_request_reviews: null`, `enforce_admins: false`, `required_status_checks: null`, `restrictions: null` (or tell the user if the API refuses).

### Task 1: Scaffold, version tooling and CI

**Files:**
- Create: `Cargo.toml`, `src-tauri/**` (Tauri 2 template: `tauri.conf.json` with productName `mdterm`, identifier `com.dosaki.mdterm`), `package.json`, `pnpm-workspace.yaml`, `index.html`, `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `src/main.ts`, `src/styles.css`, `packages/swap/package.json` (name `@mdterm/swap`), `packages/swap/src/index.ts` (empty export for now)
- Create: `scripts/set-version.sh`, `scripts/check-version.sh`, `scripts/test-check-version.sh`
- Create: `.github/workflows/ci.yml`, `build.yml`, `release.yml`
- Create: `CLAUDE.md`, `README.md`, `RELEASE_NOTES.md` (empty for now; the bump commit fills it)

**Interfaces:**
- Produces:
  - `sh scripts/set-version.sh <x.y.z>`: sets `[workspace.package] version` in `Cargo.toml`, `version` in `package.json` and in `src-tauri/tauri.conf.json`, and refreshes `Cargo.lock` (`cargo update -w --offline`).
  - `sh scripts/check-version.sh`: exits 1 with a message when those four disagree, or when the first `# ` line of `RELEASE_NOTES.md` names another version.

- [ ] **Step 1: Write the failing test.** `scripts/test-check-version.sh` copies the four files and `RELEASE_NOTES.md` into a temp folder and runs `check-version.sh` there (the script takes an optional root folder argument). It runs three cases:
  - all at `0.0.1` with notes `# 0.0.1`: exits 0;
  - `package.json` at `0.0.2`: exits 1, and the output names `package.json`;
  - notes `# 0.0.0`: exits 1, and the output names `RELEASE_NOTES.md`.
- [ ] **Step 2:** Run `sh scripts/test-check-version.sh`. Expected: it fails (the script is missing).
- [ ] **Step 3:** Scaffold the app with `pnpm create tauri-app` settings equivalent to: vanilla TS and Vite; the Rust crate `mdterm` in `src-tauri`; the workspace `Cargo.toml` at the root with `members = ["src-tauri"]` and `[workspace.package] version = "0.0.1"`. Write both scripts. Model `set-version.sh` on Maya's `/Users/tiagocorreia/dev/maya/scripts/set-version.sh`.
- [ ] **Step 4:** Run `sh scripts/test-check-version.sh`. Expected: three passes.
- [ ] **Step 5: CI.** Adapt Maya's `/Users/tiagocorreia/dev/maya/.github/workflows/{ci.yml,build.yml,release.yml}`. Keep only the macOS (aarch64 and x86_64) and Linux (x86_64) desktop jobs; drop Android, Windows, the relay, `ear` and `chatterbox`.
  - **`ci.yml`, on pull requests:**
    - `sh scripts/check-version.sh`;
    - `sh scripts/test-check-version.sh`;
    - `cargo test --workspace`;
    - `pnpm -r test`;
    - `pnpm exec tsc --noEmit`;
    - a debug build through `build.yml` with `sign: false`.
  - **`release.yml`, on a push to `main`:** when `gh release view v<version>` fails, build through `build.yml` with `sign: true`, then create release `v<version>`. Its text is the top section of `RELEASE_NOTES.md`, and the bundles are attached.
  - **Signing:** `build.yml` keeps Maya's rule: it signs only when the `APPLE_*` secrets are set, and otherwise builds unsigned.
- [ ] **Step 6: `CLAUDE.md`.** Write the repo rules from Global Constraints ("Repo rules") in Maya's wording (`/Users/tiagocorreia/dev/maya/CLAUDE.md`, the "Pull requests bump the version" and "Release notes" sections), with the version files named for this repo.
- [ ] **Step 7:** Run `pnpm install && pnpm tauri build --debug --no-bundle`. Expected: it builds, and the binary opens an empty window titled "mdterm".
- [ ] **Step 8: Commit** on branch `feat/plain-terminal`: `chore: scaffold the app, version scripts and CI`.

### Task 2: Tabs and the shell

**Files:**
- Create: `src-tauri/src/tabs.rs`, `src-tauri/src/env.rs`, `src-tauri/src/settings.rs`
- Modify: `src-tauri/src/lib.rs`
- Create: `src/backend.ts`, `src/tab.ts`, `src/tabs.ts`, `src/keys.ts`, `src/keys.test.ts`, `src/theme.ts`
- Test: `src-tauri/src/env.rs` (unit tests), `src/keys.test.ts`

**Interfaces:**
- Produces, Rust:
  - `env::shell_env(base: Vec<(String, String)>, extra: &[(String, String)]) -> Vec<(String, String)>`: the inherited environment minus the removed variables, plus `TERM` and `COLORTERM`, plus `extra`. Task 8 passes the integration variables through `extra`.
  - Tauri commands:
    - `tab_open(cwd: Option<String>, rows: u16, cols: u16, on_frame: Channel<TabFrame>) -> Result<u32, String>`;
    - `tab_write(id: u32, data: String /* base64 */)`;
    - `tab_resize(id: u32, rows: u16, cols: u16)`;
    - `tab_close(id: u32)`.
  - `tabs::spawn(cmd: portable_pty::CommandBuilder, rows: u16, cols: u16, on_frame: impl Fn(TabFrame) + Send + 'static) -> io::Result<Tab>`: the Tauri-free core that `tab_open` wraps, so tests can open a tab. `Tab` has `write(&[u8])`, `resize(rows, cols)` and `close()`.
  - `#[serde(tag = "kind", rename_all = "camelCase")] enum TabFrame { Output { data: String /* base64 */ }, Exit, Agent { agent: Option<String>, cwd: Option<String> }, Reply { reply: Reply } }`. `Agent` and `Reply` are only declared here; Task 9 sends them.
  - `settings::Settings { render_claude: bool }`, serialised as `{"renderClaude": true}` in `<app config dir>/settings.json`, with commands `settings_get` and `settings_set`.
- Produces, TS:
  - `backend.ts` exports `openTab`, `writeTab`, `resizeTab`, `closeTab`, `getSettings`, `setSettings` and the `TabFrame` type.
  - `keys.ts` exports `type AppAction = "copy" | "paste" | "newTab" | "closeTab" | "rawView" | { tab: number }` and `appKey(ev: KeyboardEvent, mac: boolean): AppAction | null`.

- [ ] **Step 1: Write the failing tests.**
  - Rust `env.rs`:
    - `removes_claude_vars`: the input has `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_EFFORT`, `CLAUDE_CODE_ENTRYPOINT`, `CLAUDE_CONFIG_DIR` and `PATH`. The output keeps only `CLAUDE_CONFIG_DIR` and `PATH` of those, plus `TERM=xterm-256color` and `COLORTERM=truecolor`.
    - `extra_wins`: an `extra` `PATH` replaces the inherited one.
  - TS `keys.test.ts`, one case per mapping:
    - mac: `Cmd+C` → copy, `Cmd+V` → paste, `Cmd+T` → newTab, `Cmd+W` → closeTab, `Cmd+Shift+R` → rawView, `Cmd+3` → `{tab: 2}`, plain `Ctrl+C` → null;
    - not mac: `Ctrl+Shift+C` → copy, `Ctrl+Shift+V` → paste, `Ctrl+Shift+R` → rawView, plain `Ctrl+C` → null.
- [ ] **Step 2:** Run `cargo test -p mdterm env::` and `pnpm vitest run src/keys.test.ts`. Expected: both fail.
- [ ] **Step 3:** Implement `env.rs` and `keys.ts`.
- [ ] **Step 4:** Run both again. Expected: they pass.
- [ ] **Step 5: Implement the tabs.**
  - **Backend.** `tab_open` spawns `$SHELL -l` (falling back to `/bin/zsh`) through `portable-pty` in `cwd`, or in `$HOME` when there is none, with `shell_env`. A reader thread sends `Output` frames as base64 and `Exit` when the child ends.
  - **Frontend.** `tab.ts` creates the xterm with:
    - `allowProposedApi: true` and `scrollback: 10000`;
    - Menlo 13;
    - `FitAddon` and `ImageAddon` (default options);
    - the theme from `theme.ts`, light and dark following `prefers-color-scheme`.

    It wires keys through `appKey`, closes the tab on `Exit`, and fits on window resize, then calls `tab_resize`. Model the base64 framing on Maya's `/Users/tiagocorreia/dev/maya/src/live.ts`.
  - **Tab bar.** `tabs.ts` shows one tab button per tab, with a "+" button. A new tab opens in the current tab's folder (its foreground cwd, once Task 9 provides it; until then `$HOME`). The window closes when the last tab closes.
- [ ] **Step 6: Live check.**
  - Run `pnpm tauri dev`.
  - In the first tab, run:
    - `printf '\e[38;2;255;100;0mtruecolor\e[0m\n'`;
    - `ls -G`;
    - `vim` (then `:q`);
    - `imgcat` on a PNG, if `imgcat` is installed (otherwise `printf` an OSC 1337 image of a tiny PNG).
  - Open three tabs and switch between them with Cmd+2. Copy and paste with the keys.
  - Screenshot with `screencapture -l$(osascript -e 'tell app "System Events" to id of window 1 of process "mdterm"')`, or with `screencapture -w`.
  - Expected: colours, vim and the image show, and the keys work.
- [ ] **Step 7: Commit** `feat: a terminal with tabs and a login shell`.
- [ ] **Step 8: Release commit.** `sh scripts/set-version.sh 0.1.0` and `RELEASE_NOTES.md`:
  ```
  # 0.1.0

  ## New

  - A terminal with tabs: each tab runs your login shell, with copy and paste, true colour and 10,000 lines of scrollback.
  - Pictures drawn by programs (Sixel and iTerm2 inline images, as `imgcat` prints) show in the terminal.
  ```
  Commit as `chore(release): 0.1.0`. Push with `git push origin feat/plain-terminal` and open PR `feat: a terminal with tabs and a login shell`.

### Task 3: The matcher (swap library, no DOM)

**Files:**
- Create: `packages/swap/src/normalise.ts`, `packages/swap/src/match.ts`
- Create: `packages/swap/test/replay.ts`, `packages/swap/test/normalise.test.ts`, `packages/swap/test/match.test.ts`
- Create the fixtures by copying from `spike/recordings/`:
  - `test/fixtures/default-mode-tools.jsonl` ← `rec-2026-12-19T21-57-53-229Z.jsonl`;
  - `test/fixtures/fullscreen-then-default-resize.jsonl` ← `rec-2026-12-19T21-54-57-899Z.jsonl`;
  - `test/fixtures/unrelated-replies.jsonl` ← `rec-2026-12-19T17-41-15-743Z.jsonl`.

**Interfaces:**
- Consumes: none.
- Produces:
  ```ts
  // normalise.ts
  export const KEY_LEN = 40, TAIL_LEN = 20;
  export function alnum(s: string): string;            // letters and digits (\p{L}\p{N}), lower-cased, joined
  export function visibleText(markdown: string): string; // links → their text, images → their alt text (marked's lexer)
  export interface Wanted { key: string; tail: string; full: string } // full = alnum(visibleText(text))
  export function wanted(text: string): Wanted;
  // match.ts
  export interface Lines { length: number; text(i: number): string; wrapped(i: number): boolean }
  export interface Hit { start: number; end: number }  // buffer rows, inclusive
  export const START: RegExp; // /^\s{0,2}[⏺●]\s?/
  export function findHits(lines: Lines, w: Wanted, from?: number): Hit[];
  export function assign(lines: Lines, replies: { id: string; w: Wanted }[], from?: number): Map<string, Hit>;
  export function linesOf(buffer: IBuffer): Lines;     // xterm buffer → Lines (translateToString(true), isWrapped)
  ```
  `assign` gets the replies in transcript order (oldest first). It goes from newest to oldest, and each reply takes its last hit whose start row no newer reply has claimed. A reply with no free hit is left out of the map.

**The algorithm for `findHits`**, which the tests don't fully determine:

```
for each row i >= from where START matches text(i):
  acc = alnum(text(i) without the START prefix); j = i
  loop:
    if acc.length >= w.key.length and !acc.startsWith(w.key): not a hit (break)
    if acc.startsWith(w.key) and acc.endsWith(w.tail) and acc.length + 40 >= w.full.length: hit {start: i, end: j} (break)
    j++; if j >= lines.length: not a hit
    t = text(j)
    if t.trim() === "": continue
    if !t.startsWith("  ") and !lines.wrapped(j): not a hit (the reply's block ended before its text did)
    acc += alnum(t)
    if acc.length > 2 * w.full.length + 200: not a hit
```

**`replay.ts`:** `replay(file: string, opts?: { until?: number }): Promise<{ term: Terminal /* @xterm/headless */; replies: { id: string; text: string; cwd: string }[] }>`.
- It creates a headless terminal with `allowProposedApi: true`, `scrollback: 10000`, at the first `resize` event's size.
- It applies `out` (`term.write`, awaited) and `resize` events in order, up to `until` ms.
- It collects the `reply` events, de-duplicated by id.

- [ ] **Step 1: Write the failing tests.** `normalise.test.ts`:
  - `alnum("⏺ Hello, *world* 42!") === "helloworld42"`;
  - `visibleText("see [the docs](https://x.y/z) ![a fruit](/tmp/f.png)")` contains `the docs` and `a fruit`, and contains neither `https` nor `tmp`;
  - `wanted(t).key.length === 40` for a long `t`, and `wanted("Done.").key === "done"`.

  `match.test.ts` uses `replay` on the fixtures. The pinned values come from `spike/spike.log`, at 86 columns. **If the replay disagrees with a pinned height, don't change the test to fit: report it with a dump of the rows.**
  - `finds every reply in default mode`, on `default-mode-tools`, replayed to the end:
    - `assign` gives a hit for `eff47cb4…`, `92f0d2e3…`, `a27b6569…` and `c16cebf6…`;
    - each hit's start row matches `START`;
    - each hit's end row's `alnum` ends with that reply's tail.
  - `heights match the spike`: in `default-mode-tools` at the end, `eff47cb4` spans 22 rows, `92f0d2e3` 41, `c16cebf6` 15, and `a27b6569` 1.
  - `a tool line stays outside the reply before it`: the row after `a27b6569`'s end is blank or starts a new `START` row, and no row in `a27b6569`'s hit contains `Listed`.
  - `after a resize the replies are found at the new width`: `fullscreen-then-default-resize`, replayed until `t = 113000` (after the resize to 84 columns at 111052). `term.cols === 84`, and both `eff47cb4` and `92f0d2e3` have hits.
  - `full screen: a reply whose first line is visible is found`: the same fixture until `t = 12000`. `term.buffer.active.type === "alternate"`, and `eff47cb4` has a hit.
  - `replies from other sessions are not found`: `unrelated-replies`, replayed to the end. `assign` returns an empty map.
  - Review Focus 1, `never covers when the tail is missing`: take `92f0d2e3`'s text with the sentence `"Zebras are secretly purple."` appended. That reply gets no hit in `default-mode-tools`.
  - Review Focus 2, `duplicate replies claim different rows`, on a synthetic `Lines`:
    ```
    ⏺ Done.
    (blank)
    > next
    (blank)
    ⏺ Done.
    ```
    Two replies, `a` (older) and `b` (newer), both `"Done."`. `assign` gives `b` row 4 and `a` row 0.
  - `the last copy wins` (the Ctrl+O case): a synthetic `Lines` with the same reply printed twice. A single reply's hit is the second copy.
- [ ] **Step 2:** Run `pnpm --filter @mdterm/swap vitest run`. Expected: the tests fail.
- [ ] **Step 3:** Implement `normalise.ts`, `match.ts` and `replay.ts`.
- [ ] **Step 4:** Run the tests again. Expected: all pass.
- [ ] **Step 5: Commit** on branch `feat/render-replies`: `feat(swap): find Claude's replies on screen`.

### Task 4: Covers, rendering and the overlay (swap library)

**Files:**
- Create: `packages/swap/src/render.ts`, `packages/swap/src/overlay.ts`, `packages/swap/src/styles.css`
- Modify: `packages/swap/src/index.ts`
- Test: `packages/swap/test/render.test.ts` (vitest, jsdom), `packages/swap/test/overlay.spec.ts` (Playwright), `packages/swap/test/page/index.html` and `page/main.ts`, `packages/swap/playwright.config.ts`

**Interfaces:**
- Consumes: `wanted`, `assign`, `linesOf` (Task 3).
- Produces, as the spec says:
  ```ts
  export interface Reply { id: string; text: string; cwd: string; agent: "claude" }
  export interface SwapOptions { imageUrl(src: string, reply: Reply): string | null; onLog?(line: string): void; onCount?(rendered: number): void }
  export interface SwapHandle { addReply(r: Reply): void; setRaw(raw: boolean): void; clear(): void; dispose(): void }
  export function attach(term: Terminal, opts: SwapOptions): SwapHandle;
  // render.ts
  export function renderMarkdown(text: string, reply: Reply, imageUrl: SwapOptions["imageUrl"]): HTMLElement;
  ```
  - `imageUrl` gets the `src` exactly as written in the Markdown. The app decides how to load it; `null` means the image shows as its alt text.
  - `onCount` reports how many covers are showing, for the badge.
  - Import `@mdterm/swap/styles.css` once.

**Rules that the signatures don't settle:**
- **Rendering:**
  - `marked.parse`, then `DOMPurify.sanitize`. Code blocks are highlighted with `highlight.js/lib/common`, synchronously.
  - Links open in the browser: `target="_blank"` with `rel="noopener"`. The app makes `_blank` open externally.
  - `https://` images are replaced by `<button class="swap-load-img">Load image</button>`; a click swaps in the `<img>`.
- **The layer:** a `div` appended to `.xterm-screen`, `position:absolute; inset:0; overflow:hidden; pointer-events:none; z-index:5`. Each block is `pointer-events:auto`.
  - `top = (markerLine − viewportY) × rowH`, `height = rows × rowH`, where `rowH = screen.clientHeight / term.rows`.
  - A block outside the viewport gets `display:none`.
  - Blocks are repositioned on `onRender` and `onScroll`.
- **The text:** `line-height` = `rowH` px, the paragraph gap is one row, and the background is the terminal's own background colour.
- **Overflow:**
  - When `scrollHeight − clientHeight > 2`, the block gets the class `swap-over`: `overflow-y:auto`, a bottom fade, and an "Expand" button.
  - Expand opens the whole rendered reply in a pop-over `.swap-pop` over the terminal; Esc or a click outside closes it.
  - Images are capped at `max(160px, block height)`, and clicking one opens it in the pop-over.
- **The wheel:** over a block, when the block can scroll in that direction, let the block scroll. Otherwise `preventDefault` and call `term.scrollLines(sign(deltaY) × max(1, round(|deltaY| / rowH)))`. On the alternate screen, write the wheel to the program instead: `term.input("\x1b[A")` or `"\x1b[B"` once per line, which xterm.js would also send when no mouse mode is on. If a mouse mode is on, dispatch the wheel event to `.xterm-screen` so xterm reports it.
- **Copy:** hovering a block shows a "Copy" button that copies `reply.text`.
- **Re-checking** (debounced 120 ms after `onWriteParsed` and `onResize`):
  - For a placed reply: when the columns changed, or the signature of its rows (`alnum` of the rows' text) changed, drop the cover and search again.
  - The search covers the rows from `from = buffer.baseY` after ordinary output, and from `0` after a resize or when the buffer got shorter. That's because rows above `baseY` change only when Claude reprints everything.
  - A marker's `onDispose` (rows trimmed or cleared) drops the cover.
- **`setRaw(true)`** hides the layer, and `setRaw(false)` shows it again. **`clear()`** drops all replies and covers. **`dispose()`** also removes the layer and its listeners.

- [ ] **Step 1: Write the failing tests.**

  `render.test.ts`:
  - `sanitises`: for `<img src=x onerror=alert(1)>` and `<script>`, the output has no `onerror` attribute and no `script` element;
  - `asks the app for local images`: `![a](shot.png)` calls `imageUrl("shot.png", reply)` and uses its result as `src`;
  - `null keeps the alt text`: an image with `imageUrl` returning `null` shows its alt text `a` and has no `<img>`;
  - `web images wait for a click`: `![w](https://e.x/p.png)` renders a `.swap-load-img` button and no `<img>`; after a click, there is an `<img src="https://e.x/p.png">`;
  - `highlights code`: a fenced ```` ```ts ```` block contains a `.hljs-keyword` span.

  `overlay.spec.ts`: the page replays `default-mode-tools.jsonl` into a real xterm, with `attach`, and exposes `window.t = { term, swap, blocks() }`.
  - `covers sit on their rows`: for each block, `top === (markerLine − viewportY) × rowH` within 1 px.
  - `covers follow a scroll`: after `term.scrollLines(-10)`, the same holds.
  - `the wheel over a short block scrolls the terminal`: `viewportY` changes.
  - `the wheel over an overflowing block scrolls the block first`: its `scrollTop` changes and `viewportY` doesn't.
  - `expand and Esc`: clicking Expand shows `.swap-pop`, and Esc removes it.
  - `raw view hides covers`: `setRaw(true)` leaves no visible block, and `setRaw(false)` brings them back.
  - Review Focus 3, `covers vanish when the screen is cleared`: write `"\x1b[H\x1b[2J\x1b[3J"`, wait 200 ms, and there are no blocks.
- [ ] **Step 2:** Run `pnpm --filter @mdterm/swap vitest run test/render.test.ts` and `pnpm --filter @mdterm/swap exec playwright test`. Expected: both fail.
- [ ] **Step 3:** Implement `render.ts`, `overlay.ts`, `styles.css` and `attach` in `index.ts`.
- [ ] **Step 4:** Run both again. Expected: all pass. Also screenshot the page (`page.screenshot`) to `packages/swap/test-results/overlay.png`, and look at it: the replies are rendered over Claude's rows, and the tool line stays visible.
- [ ] **Step 5: Commit** `feat(swap): cover each found reply with its rendered Markdown`.

### Task 5: The foreground process and recognising Claude

**Files:**
- Create: `src-tauri/src/procinfo.rs`, `src-tauri/src/agent.rs`
- Test: unit tests in both

**Interfaces:**
- Produces:
  ```rust
  pub struct ProcInfo { pub pid: i32, pub path: PathBuf, pub argv: Vec<String>, pub env: Vec<(String, String)>, pub cwd: Option<PathBuf>, pub start: SystemTime }
  pub fn proc_info(pid: i32) -> Option<ProcInfo>;              // macOS: KERN_PROCARGS2 + proc_pidinfo(PROC_PIDVNODEPATHINFO) + KERN_PROC_PID start; Linux: /proc
  pub fn parse_procargs2(buf: &[u8]) -> Option<(PathBuf, Vec<String>, Vec<(String, String)>)>; // argc, exec path, padding, argv, env
  // agent.rs
  pub fn is_claude(p: &ProcInfo) -> bool;
  pub fn projects_dir(p: &ProcInfo, home: &Path) -> PathBuf;  // $CLAUDE_CONFIG_DIR/projects from p.env, else home/.claude/projects
  pub fn slug(cwd: &Path) -> String;                          // every char not [A-Za-z0-9] → '-'
  ```
  The foreground pid comes from `MasterPty::process_group_leader()` (portable-pty).

- [ ] **Step 1: Write the failing tests.**
  - `parse_procargs2_reads_args_and_env`: a hand-built buffer:
    - `argc = 2` (as a little-endian i32);
    - `/Users/u/.local/share/claude/versions/2.1.332\0\0\0`;
    - `claude\0--continue\0`;
    - `CLAUDE_CONFIG_DIR=/Users/u/.claude-max\0HOME=/Users/u\0\0`.

    It gives that path, `["claude", "--continue"]`, and the two env pairs.
  - `is_claude`:
    - true for argv[0] `claude`;
    - true for argv[0] `/opt/homebrew/bin/claude`;
    - true for the path `/Users/u/.local/share/claude/versions/2.1.332` with argv[0] `2.1.332`;
    - true for path `/usr/local/bin/node` with argv `["node", "/usr/local/lib/node_modules/@anthropic-ai/claude-code/cli.js"]`;
    - false for `zsh`, `vim` and `node server.js`.
  - `projects_dir`: `/h/.claude-max/projects` when `p.env` has `CLAUDE_CONFIG_DIR=/h/.claude-max`, and `/h/.claude/projects` without it.
  - `slug`: `/Users/u/dev/my proj.v2` → `-Users-u-dev-my-proj-v2`.
  - `proc_info_of_self` (unix): `proc_info(std::process::id() as i32)` has a non-empty argv, a `cwd` equal to `std::env::current_dir()`, and an env containing `PATH`.
- [ ] **Step 2:** Run `cargo test -p mdterm procinfo:: agent::`. Expected: the tests fail.
- [ ] **Step 3:** Implement both. For macOS, adapt the `KERN_PROCARGS2` reading in `/Users/tiagocorreia/dev/maya/core/src/procs.rs` (same author), extended to keep the environment strings that follow argv.
- [ ] **Step 4:** Run the tests again. Expected: they pass on macOS. On Linux they pass in CI.
- [ ] **Step 5: Commit** `feat: recognise Claude running in a tab`.

### Task 6: Reading transcripts into replies

**Files:**
- Create: `src-tauri/src/transcript.rs`
- Test: unit tests in it, with temp folders

**Interfaces:**
- Consumes: `slug`, `projects_dir` (Task 5).
- Produces:
  ```rust
  #[derive(Serialize, Clone)] #[serde(rename_all = "camelCase")]
  pub struct Reply { pub id: String, pub text: String, pub cwd: String, pub agent: &'static str /* "claude" */ }
  pub fn parse_line(line: &str, since: Option<SystemTime>) -> Vec<Reply>; // assistant entries, text blocks, id = uuid:index; skips entries older than `since`
  pub struct Reader { /* offset and the partial last line per file, seen ids */ }
  impl Reader {
      pub fn new() -> Self;
      pub fn read_new(&mut self, file: &Path, since: Option<SystemTime>) -> Vec<Reply>; // from the last offset; a line without "\n" waits
      pub fn history(&mut self, dir: &Path) -> Vec<Reply>; // 3 newest .jsonl, last 200 text blocks each, reading at most the last 4 MB of each
  }
  pub struct Watch; // notify watcher on dir (non-recursive) + a 2 s poll; calls back with new replies
  pub fn watch(dir: PathBuf, since: SystemTime, on_replies: impl Fn(Vec<Reply>) + Send + 'static) -> Watch; // dropping stops it
  ```
  - `history` marks its ids as seen, and ids are never sent twice.
  - `watch` waits for `dir` to appear, because Claude creates it at its first message.
  - Blank or whitespace-only text blocks are skipped.

- [ ] **Step 1: Write the failing tests.**
  - `parse_line_takes_text_blocks`: an assistant line with content `[text "A", tool_use, text "B"]` and uuid `u` gives ids `u:0` and `u:2`, with texts `A` and `B` and the line's `cwd`.
  - `parse_line_skips_users_and_old`: a `"type":"user"` line gives `[]`. An assistant line whose `timestamp` is before `since` gives `[]`.
  - `partial_lines_wait`: write half a line and call `read_new`, which gives `[]`. Write the rest with `\n`: it gives 1 reply. Call again: it gives `[]`.
  - `history_takes_three_newest`: 4 files with set mtimes, holding replies `f1..f4`. The result has only the three newest files' replies, and each file's last 200 at most (a file with 250 gives 200).
  - Review Focus 5, `history reads only the tail of a large file`: a 30 MB file of padding entries, with the last line an assistant reply. `history` returns that reply in under 300 ms (assert with `Instant`).
  - `watch_sends_new_replies`: start `watch` on an empty temp dir, then create the dir's file and append an assistant line. The callback gets the reply within 3 s.
- [ ] **Step 2:** Run `cargo test -p mdterm transcript::`. Expected: the tests fail.
- [ ] **Step 3:** Implement `transcript.rs`.
- [ ] **Step 4:** Run the tests again. Expected: they pass.
- [ ] **Step 5: Commit** `feat: read Claude's replies from its transcripts`.

### Task 7: Serving images that replies name

**Files:**
- Create: `src-tauri/src/images.rs`
- Modify: `src-tauri/src/lib.rs` (register the protocol `mdimg`)
- Test: unit tests in `images.rs`

**Interfaces:**
- Consumes: `Reply` (Task 6).
- Produces:
  ```rust
  pub fn resolve(src: &str, cwd: &Path) -> Option<PathBuf>;     // file:// and absolute as is; relative joined to cwd; percent-decoded; <…> brackets stripped; None if ".." remains or http(s)
  pub fn image_srcs(markdown: &str) -> Vec<String>;              // the src of every ![..](..) and <img src>
  pub struct Allowed; impl Allowed { pub fn add_reply(&mut self, r: &Reply); pub fn contains(&self, p: &Path) -> bool; }
  pub fn load(path: &Path) -> Result<(Vec<u8>, &'static str /* mime */), ImageError>; // first bytes say PNG/JPEG/GIF/WebP; > 10 MB → TooBig
  ```
  - **The URL:** `mdimg://localhost/<percent-encoded src>?cwd=<percent-encoded cwd>`, built by the frontend with `convertFileSrc(src, "mdimg") + "?cwd=" + encodeURIComponent(cwd)`.
  - **The handler:** it resolves, checks `Allowed`, then calls `load`. It returns 404 for anything not allowed, not found, or not an image, and 413 for a file that's too big.
  - **`Allowed`** is shared app state, filled by Task 9 as replies are sent.

- [ ] **Step 1: Write the failing tests.**
  - `resolve`:
    - `shot.png` with cwd `/w` → `/w/shot.png`;
    - `/a/b.png` → `/a/b.png`;
    - `file:///a/b.png` → `/a/b.png`;
    - `../x.png` → None;
    - `a/../../x.png` → None;
    - `https://e/x.png` → None.
  - Review Focus 4, `resolves encoded and bracketed paths`: `my%20shot.png` → `/w/my shot.png`, and `<my shot.png>` → `/w/my shot.png`.
  - `image_srcs`: `"![a](x.png) text <img src=\"y.gif\"> [link](z.png)"` → `["x.png", "y.gif"]`.
  - `allowed_only_named`: after `add_reply` with `![a](x.png)` and cwd `/w`, `contains("/w/x.png")` is true and `contains("/w/y.png")` is false.
  - `load_checks_bytes`: a `.png` file containing text → `NotImage`; a real 1×1 PNG → `"image/png"`; an 11 MB file with a PNG header → `TooBig`.
- [ ] **Step 2:** Run `cargo test -p mdterm images::`. Expected: the tests fail.
- [ ] **Step 3:** Implement `images.rs` and register the protocol with `register_uri_scheme_protocol("mdimg", …)`. Add `mdimg:` to the CSP's `img-src` in `tauri.conf.json`.
- [ ] **Step 4:** Run the tests again. Expected: they pass.
- [ ] **Step 5: Commit** `feat: show the image files that replies name`.

### Task 8: Starting Claude in default mode

**Files:**
- Create: `src-tauri/src/integration.rs`
- Modify: `src-tauri/src/tabs.rs` (pass `extra` env from the integration and settings)
- Test: unit tests in `integration.rs`

**Interfaces:**
- Consumes: `env::shell_env` (Task 2), `Settings` (Task 2).
- Produces:
  ```rust
  pub struct Integration { pub zdotdir: PathBuf, pub shim_dir: PathBuf }
  pub fn install(data_dir: &Path) -> io::Result<Integration>; // (re)writes the files at start-up
  pub fn extra_env(i: &Integration, shell: &Path, render_claude: bool, inherited: &[(String, String)]) -> Vec<(String, String)>;
  ```
  `extra_env` sets the following:
  - **Always:** `MDTERM_RENDER_CLAUDE=1` or `0`.
  - **For zsh** (the shell's file name is `zsh`) with `render_claude`:
    - `ZDOTDIR=<zdotdir>`;
    - `MDTERM_ZDOTDIR=<zdotdir>`;
    - `MDTERM_USER_ZDOTDIR` = the inherited `ZDOTDIR`, or unset;
    - `MDTERM_USER_ZDOTDIR_SET=1` when it was set.
  - **Other shells** with `render_claude`: `PATH=<shim_dir>:<inherited PATH>`.
  - **With `render_claude` off:** nothing but `MDTERM_RENDER_CLAUDE=0`.

**The zsh files**, the part the tests can't fully determine. In `<zdotdir>`, each of `.zshenv`, `.zprofile`, `.zshrc` and `.zlogin` follows this pattern, with `<name>` being its own file name:

```zsh
ZDOTDIR="${MDTERM_USER_ZDOTDIR:-$HOME}"
[[ -f "$ZDOTDIR/<name>" ]] && source "$ZDOTDIR/<name>"
MDTERM_USER_ZDOTDIR="$ZDOTDIR"; ZDOTDIR="$MDTERM_ZDOTDIR"
```

Then:
- `.zshrc` also defines, after the source:
  ```zsh
  if [[ "$MDTERM_RENDER_CLAUDE" == 1 ]]; then claude() { command claude --settings '{"tui":"default"}' "$@" }; fi
  ```
- `.zlogin`, the last stage, ends by setting `ZDOTDIR` back to the user's original value: `$MDTERM_USER_ZDOTDIR` when `MDTERM_USER_ZDOTDIR_SET=1`, otherwise `unset ZDOTDIR`.

**The shim**, `<shim_dir>/claude` (mode 755):

```sh
#!/bin/sh
self=$(cd "$(dirname "$0")" && pwd)
PATH=$(printf '%s' "$PATH" | tr ':' '\n' | grep -vxF "$self" | paste -sd: -)
exec claude --settings '{"tui":"default"}' "$@"
```

- [ ] **Step 1: Write the failing tests.**
  - `zsh_gets_zdotdir`: `extra_env` for `/bin/zsh`, with render on and no inherited `ZDOTDIR`, has `ZDOTDIR=<zdotdir>` and no `MDTERM_USER_ZDOTDIR_SET`.
  - `bash_gets_shim_path`: for `/bin/bash`, `PATH` starts with `<shim_dir>:`.
  - `off_changes_nothing`: render off gives only `MDTERM_RENDER_CLAUDE=0`.
  - `zsh_runs_user_files_then_wraps_claude`, an integration test that runs zsh:
    - A temp `$HOME` has a `.zshrc` that does `export PATH="$HOME/bin:$PATH"` and `alias claude-x='CLAUDE_CONFIG_DIR=/cfg claude'`.
    - `$HOME/bin/claude` is a script that prints `$CLAUDE_CONFIG_DIR|$*`.
    - Run `zsh -l -i -c 'claude a b; claude-x c; echo "Z=$ZDOTDIR"'`, with `extra_env` and `HOME` set (use `script`, or set `-i` with stdin from `/dev/null`).
    - The output contains `|--settings {"tui":"default"} a b`, `/cfg|--settings {"tui":"default"} c` and `Z=`, with `ZDOTDIR` empty again.
  - `shim_removes_itself`: run the shim with a `PATH` of `<shim_dir>:<dir with a fake claude>`. The fake prints its args, which are `--settings {"tui":"default"} x`.
- [ ] **Step 2:** Run `cargo test -p mdterm integration::`. Expected: the tests fail.
- [ ] **Step 3:** Implement `integration.rs`. In `tabs.rs`, at `tab_open`, pass `extra_env(…)` with the current setting.
- [ ] **Step 4:** Run the tests again. Expected: they pass.
- [ ] **Step 5: Commit** `feat: start Claude in its default mode so replies can be rendered`.

### Task 9: Wiring replies into the tabs, and the live check

**Files:**
- Modify: `src-tauri/src/tabs.rs` (the agent loop), `src-tauri/src/lib.rs` (the settings menu, opening links externally)
- Modify: `src/tab.ts`, `src/tabs.ts`, `src/main.ts`, `src/backend.ts`

**Interfaces:**
- Consumes: `proc_info`, `is_claude`, `projects_dir`, `slug` (Task 5); `Reader`, `watch`, `Reply` (Task 6); `Allowed` (Task 7); `extra_env` (Task 8); `attach`, `SwapHandle` (Task 4).
- Produces: none for later tasks.

**The agent loop, per tab**, a thread in `tabs.rs`:
- **The tick:** every 100 ms. When the output has been quiet for at least 300 ms since the last output, the last check was at least 1 s ago, and output arrived since that check: read the foreground pid with `process_group_leader()` and run `proc_info`. Each check also sends `Agent { agent, cwd }`; the frontend uses `cwd` for the tab title and for new tabs.
- **A new Claude** (or a different pid): drop any previous `Watch`, and send `Agent { agent: Some("claude") }`.
  - `dir = projects_dir/<slug(cwd)>`.
  - Send `history(dir)` first, then `watch(dir, start, …)`.
  - Every reply is added to `Allowed`, then sent as a `Reply` frame.
- **No longer Claude:** drop the `Watch` and send `Agent { agent: None }`.

**The frontend:**
- **Replies:** `Reply` frames go to `swap.addReply`. `imageUrl = (src, r) => /^https?:/i.test(src) ? src : convertFileSrc(src, "mdimg") + "?cwd=" + encodeURIComponent(r.cwd)`.
- **A new session:** `Agent` with a new Claude session calls nothing on `swap`, because the old covers stay. A screen clear removes them (Task 4).
- **Raw view:** the `rawView` key toggles `swap.setRaw` for the active tab.
- **The badge:** the tab button shows "N rendered" from `onCount` when N > 0, and "raw" while raw view is on.
- **The setting:** a "Render Claude replies" check item in the app menu calls `settings_set`. It applies to new tabs. When it's off, `Reply` frames are still drawn, since it changes only the launch flag. It is on by default.
- **Links:** `target=_blank` links open with `tauri-plugin-opener`.

- [ ] **Step 1: Write the failing test.** Rust `agent_loop_reports_claude`: a tab opened with `tabs::spawn` running `sh -c 'echo hi; exec "$0" 5' <tmp>/claude`, where `<tmp>/claude` is a symlink to `/bin/sleep`. The `echo` gives the output the check waits for. It reports `Agent { agent: Some("claude"), .. }` within 2 s.
- [ ] **Step 2:** Run `cargo test -p mdterm tabs::`. Expected: it fails.
- [ ] **Step 3:** Implement the loop and the frontend wiring.
- [ ] **Step 4:** Run `cargo test --workspace && pnpm -r test && pnpm exec tsc --noEmit`. Expected: all pass.
- [ ] **Step 5: Live check.** Claude may start and end Claude sessions for this.
  - Make a scratch folder holding `fruit.png` (any small PNG).
  - Run `pnpm tauri dev`. In a tab, `cd` there and run `claude`.
  - Ask: "Reply with a heading, a 3-row table, a TypeScript code block, and the image fruit.png shown with Markdown image syntax."
  - Screenshot each of these:
    1. the reply rendered;
    2. Cmd+Shift+R (raw), then back;
    3. a narrower window, after which the reply is re-found;
    4. Ctrl+O and back;
    5. `/exit`, then `claude --continue`: history is rendered;
    6. `claude-max` (the user's alias), if `~/.claude-max` exists: the reply is rendered.

  Close Claude and the app afterwards. If UI scripting (`osascript` keystrokes) is refused, stop and ask the user to run the steps.
- [ ] **Step 6: Commit** `feat: render Claude's replies in each tab`.
- [ ] **Step 7: Release commit.** `sh scripts/set-version.sh 0.2.0`, with `RELEASE_NOTES.md`:
  ```
  # 0.2.0

  ## New

  - Claude's replies show formatted in the terminal: headings, tables, highlighted code, lists, links and pictures, in place of the plain text Claude prints.
  - Cmd+Shift+R shows Claude's own text again, and pressing it again goes back to the formatted view.
  - A reply too long for its space scrolls inside, and Expand shows all of it.
  - Claude starts in its default mode in this terminal, so its replies can be formatted. Turn this off with "Render Claude replies" in the menu.
  ```
  Commit as `chore(release): 0.2.0`. Push and open PR `feat: render Claude's replies in the terminal`.

### Task 10: The updater

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json`, `src/tabs.ts`, `.github/workflows/build.yml`

**Interfaces:** none.

- [ ] **Step 1:** Add `tauri-plugin-updater` with the endpoint `https://github.com/dosaki/mdterm/releases/latest/download/latest.json`.
  - **The public key:** a placeholder that CI replaces. Follow Maya's handling of the `TAURI_SIGNING_*` secrets in `/Users/tiagocorreia/dev/maya/.github/workflows/build.yml` and the updater set-up in Maya's `src-tauri`.
  - **Checking:** check once at start-up and then every 6 hours. When an update exists, the tab bar shows "Update to v<version>", which installs and restarts.
- [ ] **Step 2:** `build.yml` uploads `latest.json` and the updater bundles when signing, as Maya's does.
- [ ] **Step 3:** Run `pnpm tauri build --debug --no-bundle`. Expected: it builds. The updater check fails quietly (no release has a `latest.json` yet), and nothing shows in the tab bar.
- [ ] **Step 4: Commit** `feat: update the app from GitHub releases`, then `chore(release): 0.3.0` with:
  ```
  # 0.3.0

  ## New

  - The terminal updates itself: when a new version is out, "Update to v…" appears in the tab bar.
  ```
  Push and open PR `feat: update the app from GitHub releases`.
- [ ] **Step 5:** Tell the user which secrets the repo needs before releases are signed and updates work:
  - `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, and the notarisation secrets, with the same names as in Maya;
  - `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, from `pnpm tauri signer generate`, with the public key committed in `tauri.conf.json`.
