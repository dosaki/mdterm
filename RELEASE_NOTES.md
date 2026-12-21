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
- A tab is named after the folder it is in.
- Claude starts in its default mode in this terminal, so its replies can be formatted. Turn this off with "Render Claude replies" in the app menu (on macOS).

# 0.1.0

## New

- A terminal with tabs: each tab runs your login shell, with copy and paste, true colour and 10,000 lines of scrollback.
- Pictures drawn by programs (Sixel and iTerm2 inline images, as `imgcat` prints) show in the terminal.
