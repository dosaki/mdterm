import { Lexer, type Token } from "marked";

export const KEY_LEN = 40;
export const TAIL_LEN = 20;
/** How long each of a long reply's probes is. */
export const PROBE_LEN = 12;
/** Where a long reply's probes are taken from, as parts of its length. */
const PROBES_AT = [0.2, 0.4, 0.6, 0.8];

/** Letters and digits only, lower-cased and joined: what both a reply and the screen are compared by. */
export function alnum(s: string): string {
  return (s.match(/[\p{L}\p{N}]+/gu) ?? []).join("").toLowerCase();
}

/**
 * The reply's Markdown as Claude's screen shows it: links become their text
 * and URL (or the URL alone), images their alt text and path, and link definitions and code fences'
 * info strings go. The rest stays as written (list numbers show on screen;
 * `**`, `#` and `|` don't, but alnum drops those anyway).
 */
export function visibleText(markdown: string): string {
  return shown(markdown, new Lexer().lex(markdown));
}

/** `src` with each link, image, definition and fence among `tokens` (which came from `src`) swapped for what it shows. */
function shown(src: string, tokens: Token[]): string {
  const swaps: [string, string][] = [];
  collect(tokens, swaps);
  let out = "";
  let at = 0;
  for (const [raw, text] of swaps) {
    const i = src.indexOf(raw, at);
    if (i < 0) continue;
    out += src.slice(at, i) + text;
    at = i + raw.length;
  }
  return out + src.slice(at);
}

/** The parts of `tokens` the screen shows differently, in the order they appear, with what each shows. */
function collect(tokens: Token[], swaps: [string, string][]): void {
  for (const t of tokens) {
    // Claude's TUI was seen to print `![Maya icon](/a/b.png)` as "Maya icon (/a/b.png)".
    if (t.type === "image") swaps.push([t.raw, `${t.text} (${t.href})`]);
    else if (t.type === "link") swaps.push([t.raw, linkShown(t.raw, shown(t.text, t.tokens ?? []), t.href)]);
    else if (t.type === "def") swaps.push([t.raw, ""]);
    else if (t.type === "code" && t.codeBlockStyle !== "indented" && t.lang) {
      const opening = t.raw.trimStart().split("\n")[0];
      swaps.push([opening, opening.replace(/^(`{3,}|~{3,}).*/, "$1")]);
    } else if (t.type === "list") for (const item of t.items) collect(item.tokens, swaps);
    else if (t.type === "table") {
      for (const cell of t.header) collect(cell.tokens, swaps);
      for (const row of t.rows) for (const cell of row) collect(cell.tokens, swaps);
    } else if ("tokens" in t && t.tokens) collect(t.tokens, swaps);
  }
}

/**
 * A link as Claude's TUI prints it: `text (url)`, or just the URL when the
 * text is the URL (with or without its `scheme://`, and a trailing `/` on
 * either side). Autolinks and bare URLs print as written.
 */
function linkShown(raw: string, text: string, href: string): string {
  if (raw === text || raw === `<${text}>`) return text;
  const bare = (s: string) => s.trim().replace(/\/$/, "");
  const t = bare(text);
  const u = bare(href);
  if (t === u || t === u.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "")) return href;
  return `${text} (${href})`;
}

export interface Wanted {
  key: string;
  tail: string;
  /** alnum(visibleText(text)) */
  full: string;
  /**
   * Pieces of a long reply's middle, in order, that the screen must show
   * too: two replies from one template share the key and the tail.
   */
  probes: string[];
}

export function wanted(text: string): Wanted {
  const full = alnum(visibleText(text));
  const probes =
    full.length > KEY_LEN + TAIL_LEN
      ? PROBES_AT.map((at) => {
          const start = Math.min(Math.max(0, Math.round(full.length * at) - PROBE_LEN / 2), full.length - PROBE_LEN);
          return full.slice(start, start + PROBE_LEN);
        })
      : [];
  return { key: full.slice(0, KEY_LEN), tail: full.slice(-TAIL_LEN), full, probes };
}
