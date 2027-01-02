# 0.5.0

## New

- Each tab has a close button (×), and a middle click on a tab closes it too.
- On Windows, Ctrl+C copies while text is selected, in the terminal or in a formatted reply, and Ctrl+V pastes, as in Windows Terminal. With nothing selected, Ctrl+C still goes to the program. Ctrl+Shift+C and Ctrl+Shift+V still work.

## Fixed

- On Windows, typing `exit` closes the tab, as on macOS and Linux. Before, the tab stayed open after its shell ended.
- Formatted replies no longer scroll when they should fit: a line with `code` in it no longer comes out a little taller than a terminal row, and a reply that is still slightly too tall shrinks a little to fit.
- When a reply does scroll (a tall picture, say), the fade at its bottom goes once you scroll to the end, so the last lines are no longer dimmed.

# 0.4.1

## Fixed

- On Windows, Claude's replies now show formatted. In 0.4.0 they stayed as plain terminal text, because mdterm looked for Claude's replies in the wrong folder.
- On Windows, a PowerShell tab is named after its folder, as on macOS and Linux, instead of PowerShell's path (`C:\windows\System32\WindowsPowerShell\…`). A new tab opens in the same folder as the tab you are in.

# 0.4.0

## New

- mdterm runs on Windows: each release has a Windows installer, `mdterm_<version>_x64-setup.exe`, that installs it for you without admin rights. Tabs open PowerShell, and Claude's replies show formatted, as on macOS and Linux. The installer is not signed yet, so the first time Windows says it protected your PC: choose More info, then Run anyway.
- Pictures in replies load from Windows paths, such as `C:\shots\a.png` or `file:///C:/shots/a.png`.

# 0.3.1

## Fixed

- After you select text in a formatted reply, typing goes straight to the program again; it no longer waits for a click on the terminal.

# 0.3.0

## New

- The terminal updates itself: when a new version is out, "Update to v…" appears in the tab bar.

# 0.2.0

## New

- Claude's replies show formatted in the terminal: headings, tables, highlighted code, lists, links and pictures, in place of the plain text Claude prints.
- Each tab shows how many of Claude's replies are formatted ("N rendered").
- Cmd+Shift+R shows Claude's own text again, and pressing it again goes back to the formatted view.
- A reply too long for its space scrolls inside, and Expand shows all of it.
- A Copy button on a formatted reply copies Claude's Markdown.
- When you resume a session with `claude --continue`, its earlier replies are formatted too.
- Links in a reply open in your browser.
- Pictures from the web show after a click on "Load image".
- Cmd+C (Ctrl+Shift+C elsewhere) copies text you select in a formatted reply.
- A tab is named after the folder it is in.
- A new tab opens in the folder of the tab you are in.
- Claude starts in its default mode in this terminal, so its replies can be formatted. Turn this off with "Render Claude replies" in the app menu (on macOS).

## Fixed

- Pasting a lot of text into a program that is not reading it no longer freezes the app, and Ctrl+C still stops the program.
- A link that a program prints (Claude prints them) opens in your browser on a click, without asking first.
- When mdterm is started from Finder, the shell uses UTF-8, so letters beyond plain English show correctly in bash and fish.
- A right-click no longer shows a menu with Reload.
- A closed tab no longer stays in memory.

# 0.1.0

## New

- A terminal with tabs: each tab runs your login shell, with copy and paste, true colour and 10,000 lines of scrollback.
- Pictures drawn by programs (Sixel and iTerm2 inline images, as `imgcat` prints) show in the terminal.
