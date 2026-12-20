# Markdown terminal: design

Working name **mdterm**: the user has not named it yet. The name shows up
only in the repo, the window title and the bundle id, so a rename later
is cheap.

## Intent

A terminal app that works like any other terminal: a shell, any program,
tabs. When a coding agent runs in it, each finished reply is shown as
rendered Markdown, with headings, tables, code, lists and images, instead
of the raw text the agent printed. The agent's own input box, menus and
shortcuts stay exactly as they are.

**Why.** A terminal is a grid of characters. It has no layout engine, so
an agent's reply shows as raw Markdown: tables are rows of pipes, and
images don't show at all. Maya already shows replies rendered in its
"chat look", but that view drops Claude's own input box, menus and
shortcuts. This app keeps the real agent and renders only the replies.

It is built **independently of Maya**, and is meant to be embedded in
Maya later, both in the desktop app and on the phone. That goal shapes
how the code is split (see Structure).

## Goals

1. A usable everyday terminal on macOS: tabs, a login shell, copy and
   paste, scrollback, resize, the usual 256-colour and true-colour
   programs. It should never be worse than a plain terminal.
2. In a tab running Claude Code, each finished reply is replaced in place
   by the rendered Markdown of that reply, read from Claude's transcript.
   This covers headings, tables, code blocks (with highlighting), lists,
   links and images, including local image files.
3. One keystroke shows Claude's own text again, per tab, and the same
   keystroke goes back to the rendered view.
4. Programs that draw images with the common terminal image protocols
   (Sixel, and iTerm2's inline images) work, so `imgcat` and similar
   tools work.
5. The rendering part is a library that knows nothing about this app's
   backend, so Maya can use it with its own terminals.

## Non-goals (v1)

- **Codex.** The design keeps room for it (see Agent adapters), but v1
  ships Claude only. Codex's screen format has not been tested yet.
- **The Kitty graphics protocol.** xterm.js's image add-on doesn't
  support it.
- **Embedding in Maya and the phone.** That is a later project. v1 only
  has to make it possible: the library has no dependency on this app's
  backend.
- **Windows.** See Platforms.
- Split panes, themes beyond light and dark, settings sync, a plugin
  system.

## Anti-goals

- **Changing the agent's behaviour.** The app never alters what the agent
  sees or receives, apart from the display-mode setting described under
  Launching Claude in default mode.
- **Losing text.** If a reply can't be matched with confidence, Claude's
  own text stays visible. A wrong swap is worse than no swap.
- **A slow terminal.** Typing and output must feel the same as in a plain
  terminal while replies are matched and rendered.
- **Serving arbitrary files.** Image loading must not give the web view
  (or anything else) a way to read any file on disk.

## What the spike showed (2026-12-19)

The spike is kept, as throwaway code, in `spike/`: a node-pty and xterm.js
page, the matcher (`spike/swap.js`), the log, and four recordings of real
sessions (`spike/recordings/*.jsonl`: output, resize and reply events
with timestamps).

- **In Claude's default mode it works.** Every reply was found and
  covered, including one with an image. The covers stay in place while
  scrolling back. After a resize, narrower or wider, Claude reprints
  everything and the replies were found again within about 0.1 s. Ctrl+O
  (Claude's expanded view) and back worked: the reply was found twice,
  the last copy was used, and everything came back afterwards.
  `claude --continue` history renders too. Tool-call lines (`⏺ Bash(…)`)
  aren't mistaken for replies.
- **In full-screen mode (`"tui": "fullscreen"`, which the user has set),
  it only half works.** Claude scrolls its own screen there, so a long
  reply's first line is often off the top, and the reply can't be
  recognised until that line is visible.
- **Heights rarely match exactly.** With the rendered line height equal
  to the terminal row height, plain text fits exactly (a 30-item list
  filled exactly Claude's 41 rows). Images need more room than Claude
  left, and compact tables need less. The terminal can't make Claude
  leave more rows.
- **The spike's rule for where a reply ends was too loose.** It swallowed
  a tool summary indented like reply text ("Listed 1 directory (ctrl+o
  to expand)").
- **Practical lessons:**
  - xterm.js hides its decorations while a program uses the alternate
    screen, so the covers need their own layer.
  - A Claude started with an inherited `CLAUDECODE` or `CLAUDE_CODE_*`
    variable keeps no transcript, so those variables are removed from
    the shell's environment.
  - Wrapped rows must be followed (`isWrapped`) when measuring a reply.
  - node-pty's `spawn-helper` needed `chmod +x`. That is moot here, since
    the backend is Rust.

## Approaches considered

| Approach | Trade-off | Verdict |
|---|---|---|
| **A. Swap in place.** Keep the real agent in a real terminal. Read each finished reply from its transcript, find it on screen, and lay rendered Markdown over exactly those rows. | Keeps Claude's input box, menus and shortcuts. Heights can differ. It depends on Claude's screen format, which can change between versions. | **Chosen.** The spike proved it in default mode. |
| B. Own chat UI over a headless agent (`claude -p --output-format stream-json`). | Rendering is perfect, but Claude's own input box, slash-command menus, permission prompts and shortcuts are lost. That is Maya's chat look again. | Rejected: it loses what the user wants to keep. |
| C. Re-render the printed text. Parse the characters Claude printed as Markdown. | No transcript is needed, but Claude has already reflowed and styled the text: table structure, link targets and image paths are gone. | Rejected: it can't render tables or images. |
| D. A side panel. Show the rendered reply next to the terminal, as Maya's "Latest reply" panel does. | Simple and robust, but the reply is not in place, and the history in the terminal stays raw. | Rejected as the main view. It could be a fallback later. |

## Decisions

### Stack (builder's call, made here)

The same stack as Maya, so the pieces move into Maya without rewrites:

- **Tauri 2** desktop app.
- **Rust backend:**
  - `portable-pty` 0.9 for the shells (Maya uses it in `src-tauri`);
  - `notify` 8 to watch transcripts;
  - `serde_json`.
- **TypeScript frontend, built with Vite:**
  - `@xterm/xterm` 6, `@xterm/addon-fit` and `@xterm/addon-image`;
  - `marked` and `dompurify` (Maya uses both);
  - a code highlighter (the builder picks one; it must be light and run
    synchronously).
- vitest for unit tests, Playwright for the overlay checks.

### Repository and delivery (the user chose "GitHub and CI from day one", 2026-12-20)

- **The repo:** `~/dev/mdterm`, pushed to a new GitHub repository,
  `dosaki/mdterm`. It is public, like `dosaki/maya` (my call; the user
  can make it private). The first commit holds this design and the
  spike.
- **The rules are Maya's:**
  - nothing is pushed to `main` directly, only pull requests;
  - PR titles are plain `type: description`;
  - each pull request that ships something bumps the semver version (a
    `feat` bumps the minor, a `fix` the patch), starting at 0.1.0;
  - `RELEASE_NOTES.md` gets a `# <version>` section with `## New` and
    `## Fixed`.
- **A script keeps the version files in step:**
  `scripts/set-version.sh <version>` sets `tauri.conf.json`,
  `package.json`, `Cargo.toml` and `Cargo.lock`. CI fails when they
  disagree, or when the top section of the release notes names another
  version.
- **CI** (GitHub Actions), modelled on Maya's `.github/workflows/ci.yml`,
  `build.yml` and `release.yml`:
  - on each pull request: Rust tests, vitest, a type check, and a macOS
    build;
  - on a merge to `main` with a version that has no release yet: a signed
    and notarised macOS build, published as GitHub release `v<version>`
    with the top release-notes section as its text;
  - Linux builds in CI too, without signing.
- **An in-app updater** (the Tauri updater plugin), reading the latest
  GitHub release, as Maya does.
- **Secrets the user must add.** Builds stay unsigned until they exist,
  as Maya's `build.yml` already allows.
  - The `APPLE_*` secrets: the same values as Maya's.
  - A new Tauri updater key pair: `TAURI_SIGNING_PRIVATE_KEY` and
    `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, with the public key in
    `tauri.conf.json`.

### Structure

Three parts with narrow boundaries:

1. **`swap`: the rendering library**, `packages/swap/`, TypeScript, with
   no Tauri imports. Its interface:

   ```ts
   interface Reply {
     id: string;        // stable: transcript entry uuid + ":" + block index
     text: string;      // the Markdown of one text block
     cwd: string;       // the session's folder, for relative image paths
     agent: "claude";   // later "codex"
   }
   interface SwapOptions {
     imageUrl(path: string, reply: Reply): string | null; // null = don't load
     onLog?(line: string): void;
   }
   function attach(term: Terminal, opts: SwapOptions): {
     addReply(r: Reply): void;
     setRaw(raw: boolean): void;   // show the agent's own text
     clear(): void;                // a new agent session in this tab
     dispose(): void;
   };
   ```

   The library holds the matcher, the overlay layer, rendering and
   measuring. Maya would later feed it replies from its own transcript
   reader (`core/src/transcript.rs`) and its own image route.

2. **The backend** (`src-tauri/`). It:
   - hosts each tab's pty;
   - finds which agent runs in a tab;
   - watches that agent's transcripts and sends its replies to the tab;
   - serves image files the replies name.

3. **The app shell** (`src/`): tabs, keys, settings and the window. It
   joins one xterm and one `swap` instance per tab to the backend's
   events.

### Tabs and the shell

- **Shell:** each tab runs `$SHELL -l` in a pty, starting in the home
  folder, or in the current tab's folder for a new tab.
- **Environment:** `TERM=xterm-256color` and `COLORTERM=truecolor`. The
  backend removes `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_EFFORT` and every
  `CLAUDE_CODE_*` variable (the spike lesson).
- **Keys** follow Maya's `src/live.ts`:
  - Cmd+C and Cmd+V copy and paste on macOS; Ctrl+Shift+C and
    Ctrl+Shift+V do so elsewhere;
  - Cmd+T opens a tab and Cmd+W closes one;
  - Cmd+1 to Cmd+9 switch tabs.
- **Closing:** a tab closes when its shell exits.
- **Scrollback:** 10,000 lines.
- **Theme:** light and dark, following the system.

### Recognising an agent session

- **When to check:** whenever a tab's output has been quiet for 300 ms,
  and at most once a second.
- **What to check:** the backend reads the pty's foreground process group
  (`tcgetpgrp` on the master) and that process's executable path and
  `argv[0]`. Claude Code counts when any of these holds:
  - `argv[0]`'s last part is `claude`;
  - the path contains `/claude/versions/`. The native install's
    executable is named after its version, such as
    `~/.local/share/claude/versions/2.1.332`;
  - the process is `node` running a `claude` script.
- **When it's an agent:** when the foreground process is Claude, the tab
  is in an agent session. The backend notes:
  - the process's start time;
  - its working folder (macOS `proc_pidinfo`, Linux `/proc/<pid>/cwd`).
- **When the agent exits:** the session ends when the foreground process
  is no longer Claude. The tab keeps its covers, because the replies are
  still in the scrollback, until the screen is cleared.

### Finding the replies

- **Which files:** Claude writes transcripts to
  `~/.claude/projects/<slug>/<session>.jsonl`, where the slug is the
  folder path with every character other than a letter or digit replaced
  by `-`.
- **Watching:** while a tab is in a Claude session, the backend watches
  that slug's folder and reads new lines of every file modified since the
  session started.
- **Which entries:** only assistant entries count
  (`"type": "assistant"`), with a timestamp at or after the session
  start, or any timestamp for `--continue` and `--resume` (see below).
- **What is sent:** each `text` block of `message.content` becomes a
  `Reply` (`id` = `uuid:index`).
- **History:** a session started with `--continue` or `--resume` prints
  its history. Those replies are older than the process. So when a
  session starts, the backend also sends the last 200 assistant text
  blocks of each of the slug's 3 most recently modified transcripts.
  Sending too many is harmless, because only text found on screen is
  covered.
- **Several Claudes in one folder:** the replies of all of them go to the
  tab. That is safe: a reply only shows when its text is found on this
  tab's screen.
- **Config folders:** the projects folder is
  `$CLAUDE_CONFIG_DIR/projects`, or `~/.claude/projects` when the
  variable is unset, where `CLAUDE_CONFIG_DIR` is read from **the Claude
  process's own environment**, not from the tab's.
  - The user starts three of their four Claude setups with aliases like
    `claude-max` = `CLAUDE_CONFIG_DIR=$HOME/.claude-max claude`, so the
    variable is set only for that process.
  - On macOS the process's environment comes from `KERN_PROCARGS2`:
    Maya's `core/src/procs.rs` already parses that buffer for the
    arguments, and the environment follows them in the same buffer. On
    Linux it comes from `/proc/<pid>/environ`.

### Matching a reply on screen (from the spike, with the end rule fixed)

- **Signature:** `alnum(s)` keeps only letters and digits, in lower case.
  A reply's key is the first 40 characters of `alnum(text)`.
- **Start:** a candidate start is a buffer line matching
  `/^\s{0,2}[⏺●]\s?/`. It matches when the `alnum` of its text, followed
  by the following lines, starts with the key.
- **End (new rule):** walk down from the start, adding each line's
  `alnum` text, until the total covers `alnum(reply.text)`, allowing for
  what the screen drops:
  - Claude's own Markdown changes (the screen has no `**`, `#` or `|`,
    which `alnum` already ignores);
  - link targets (`[a](url)` shows as `a`);
  - image Markdown (an image shows as its alt text or a path).

  The reply ends on the line where the covered text reaches the reply's
  last 20 `alnum` characters.

  So the end is where the reply's own text runs out, not where the
  indentation stops. If the text runs out without that tail being found,
  it is not a match. The builder strips links and images from the reply
  with `marked`'s lexer before taking `alnum`, so both sides compare the
  same visible text.
- **Several hits:** the last one is used (Ctrl+O shows a second copy).
- **Re-checking:** each reply remembers the signature of its rows and the
  column count. After output or a resize (debounced 120 ms), a reply
  whose rows changed is dropped and searched for again. A reply never
  found stays waiting. It costs nothing until its text appears.
- **Performance:** re-scan only from the oldest row that changed, not the
  whole buffer. The scrollback can hold 10,000 lines, and the spike
  rescanned everything.

### The covers

- **Layer:** an absolutely positioned layer inside `.xterm-screen`,
  because xterm's decorations hide on the alternate screen. One block per
  matched reply, positioned as
  `(marker.line − viewportY) × rowHeight`. Blocks move on `onRender` and
  `onScroll`.
- **Size:** a block is exactly as tall as Claude's rows for that reply.
  The rendered text uses the terminal's row height as its line height,
  and paragraph gaps of one row, so plain text lines up.
- **Too tall:** when the rendered reply is taller than the rows, the
  block scrolls inside itself, with a fade at the bottom edge and a small
  "expand" button. Expand opens the whole reply in a pop-over above the
  terminal; Esc closes it. Images are capped at the block's height, with
  a 160 px minimum, and clicking one opens it full size in the same
  pop-over.
- **Too short:** when the rendered reply is shorter, the rest of the
  block is blank, in the terminal's background colour.
- **The mouse:**
  - **Wheel:** over a block, the wheel scrolls the block when it has more
    to show; otherwise the event goes to xterm, which scrolls the
    terminal (or sends it to the program, in full-screen mode). The spike
    didn't test this.
  - **Clicks and selection:** go to the block, so links can be clicked
    (they open in the browser) and text selected. A "Copy" button on
    hover copies the reply's Markdown.
  - **Elsewhere:** clicking outside the covers focuses the terminal as
    usual.
- **Raw view:** Cmd+Shift+R (Ctrl+Shift+R elsewhere) toggles raw view
  per tab, which hides the covers. A small badge in the tab bar shows
  "N rendered" and the raw state.

### Images

- **Inside replies:**
  - **Local paths:** absolute, `file://`, or relative to the reply's
    `cwd` with no `..` after joining. These load through a Tauri custom
    protocol.
  - **Which files:** the backend serves a path only if it appears in a
    reply it sent, the file is PNG, JPEG, GIF or WebP by its first bytes
    (not only by its extension), and it is at most 10 MB. Maya's
    `core/src/image.rs` has the same rules.
  - **Web images** (`https://`) show as a button that loads them on
    click.
- **Image protocols:** `@xterm/addon-image` provides Sixel and iTerm2's
  OSC 1337 inline images, at the add-on's default limits.

### Launching Claude in default mode

Claude's full-screen mode defeats in-place swapping. When the setting
"Render Claude replies" is on (it is on by default), every `claude` the
user starts in a tab runs with `--settings '{"tui":"default"}'` added
before the user's own arguments.

- **The flag overrides the user's own setting.** This was proven in the
  spike: with `"tui": "fullscreen"` in `~/.claude/settings.json`,
  `claude --continue --settings '{"tui":"default"}'` drew in the normal
  buffer ("normal screen" in `spike/spike.log` from 21:56:24).
  `--settings` adds to the user's settings rather than replacing them
  (`claude --help`: "load more settings from"). The builder confirms
  that other settings, such as hooks and the status line, still apply.
- **How the flag gets added:** with shell integration for zsh, the
  user's shell. The user's `~/.zshrc` puts `~/.local/bin`, where the real
  `claude` lives, at the front of `PATH` after the shell starts, so a
  shim placed first on `PATH` before the shell starts would lose.
  - The app starts zsh with `ZDOTDIR` pointing at its own folder. Its
    `.zshenv`, `.zprofile`, `.zshrc` and `.zlogin` each set `ZDOTDIR`
    back to the user's value (or `$HOME`), source the user's file of the
    same name if it exists, and restore the app's `ZDOTDIR` for the next
    stage.
  - After the user's `.zshrc` has run, the app's `.zshrc` defines a
    `claude` function that runs `command claude --settings
    '{"tui":"default"}' "$@"`.
  - This is the method VS Code uses. It also follows the user's aliases
    such as `claude-max` (`CLAUDE_CONFIG_DIR=… claude`), because zsh
    expands an alias's `claude` to the function.
- **Other shells (bash, fish):** v1 falls back to a `claude` shim script
  first on `PATH` before the shell starts. It works unless the user's
  startup files reorder `PATH`. Shell integration for them is a
  follow-up.
- **The real `claude`:** found with `command claude` (zsh) or by looking
  it up on `PATH` with the shim removed (shim). If it's missing, the
  shell's usual "not found" error shows.
- **The integration files** live in the app's data folder, written at
  start-up.
- **Setting off:** with the setting off, Claude runs unchanged.
- **Full-screen anyway:** if the user still runs Claude in full-screen
  mode (by calling the real binary, say), matching runs as usual and
  renders whatever is visible. That is best effort, as agreed with the
  user on 2026-12-20.

### Agent adapters

The Claude-specific parts sit behind one interface in the backend:

- the process name;
- the transcript location;
- reply extraction.

The `swap` library has one matching interface: the start pattern and the
text normalisation. Codex gets its own adapter after a spike of its own.
Maya's `core/src/codex.rs` already reads Codex rollouts.

### Platforms

macOS first (this machine). Linux should work with the same code,
except for the working-folder lookup, which is covered above. The
builder checks Linux in Maya's Multipass VM (`scripts/linux-vm.sh`) if
time allows; otherwise it is a follow-up. Windows has no foreground
process group, so recognising agents there needs a different method.
It is out of scope.

## Testing

- **Unit tests** (vitest) for the `swap` library:
  - drive `@xterm/headless` with the spike's recordings
    (`spike/recordings/*.jsonl`, replayed `out` and `resize` events)
    and their `reply` events;
  - assert which replies match, at which rows and with which heights;
  - cover the default-mode recordings, a resize, Ctrl+O, the tool-call
    session (the "Listed 1 directory" line must stay outside the block),
    and an unmatched reply.
- **Unit tests** (Rust) for:
  - the slug;
  - the transcript reader (partial lines, a file still being written);
  - the image allow-list;
  - the shim's argument passing.
- **Overlay checks** in Playwright against the frontend served by Vite,
  with the backend faked by recorded replay: position after a scroll, the
  wheel, expand, and raw view.
- **A live check**, which Claude can run: start Claude in a scratch
  folder in the app, ask for a reply with a heading, a table, a code
  block and a local image, then resize, Ctrl+O, `--continue` and exit.
  Screenshot each step.

## Left to the builder

- The code highlighter, the pop-over design, and the badge's look.
- How Rust and the frontend exchange pty bytes (Maya's base64 frames over
  a Tauri `Channel` are a known-good model).
- Rendered-text styles, as long as plain text lines up with the rows.
- The order of work, as long as the `swap` library and its recorded
  tests come first.
