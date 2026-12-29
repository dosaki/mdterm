import type { IDisposable, IMarker, Terminal } from "@xterm/xterm";
import { assign, linesOf, type Hit } from "./match";
import { alnum, wanted, type Wanted } from "./normalise";
import { Overlay, short, type Block } from "./overlay";

export { renderMarkdown } from "./render";
export { coverSelection } from "./selection";

export interface Reply {
  /** Stable: the transcript entry's uuid, ":" and the text block's index. */
  id: string;
  /** The Markdown of one text block. */
  text: string;
  /** The session's folder, for relative image paths. */
  cwd: string;
  agent: "claude";
}

export interface SwapOptions {
  /** The URL to load an image from, given its `src` exactly as the Markdown wrote it; null shows its alt text. A promise puts the picture in place at once and gives it its source when it settles (null or a rejection shows the alt text). */
  imageUrl(src: string, reply: Reply): string | null | Promise<string | null>;
  onLog?(line: string): void;
  /** How many covers are showing, for the badge. */
  onCount?(rendered: number): void;
  /**
   * Runs one of the app's own shortcuts pressed while text is selected in a
   * cover (the terminal has no focus then); true when it was one, and the
   * selection stays.
   */
  appKey?(ev: KeyboardEvent): boolean;
}

export interface SwapHandle {
  addReply(r: Reply): void;
  /** Hides the covers (true), to show the agent's own text, or shows them again. */
  setRaw(raw: boolean): void;
  /** Drops every reply and cover: a new agent session in this tab. */
  clear(): void;
  dispose(): void;
}

/** How long output must be quiet before the replies are looked for again. */
const DEBOUNCE_MS = 120;

interface Cover {
  marker: IMarker;
  /** The buffer the rows are in: a cover hides while the other one shows. */
  buffer: "normal" | "alternate";
  rows: number;
  cols: number;
  /** alnum of the rows' text when the cover was laid. */
  sig: string;
  block: Block;
}

interface Entry {
  reply: Reply;
  w: Wanted;
  cover: Cover | null;
}

/** Covers each reply found in `term` with its rendered Markdown. Call after `term.open()`. */
export function attach(term: Terminal, opts: SwapOptions): SwapHandle {
  const overlay = new Overlay(term, opts);
  const entries = new Map<string, Entry>();
  const log = (line: string) => opts.onLog?.(line);
  const buf = () => term.buffer.active;

  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Search the whole buffer next time: after a resize, a buffer switch or a new reply. */
  let whole = true;
  /** The top of the screen at the last re-check: rows above it change only when everything is reprinted. */
  let top: { marker: IMarker; buffer: "normal" | "alternate"; length: number } | undefined;
  let count = -1;

  const sigOf = (start: number, rows: number) => {
    let s = "";
    for (let i = start; i < start + rows; i++) s += buf().getLine(i)?.translateToString(true) ?? "";
    return alnum(s);
  };

  function counted(): void {
    let n = 0;
    for (const e of entries.values()) if (e.cover) n++;
    if (n !== count) opts.onCount?.((count = n));
  }

  function drop(e: Entry, why: string): void {
    const c = e.cover;
    if (!c) return;
    e.cover = null;
    if (!c.marker.isDisposed) c.marker.dispose();
    overlay.remove(c.block);
    log(`${short(e.reply)} uncovered: ${why}`);
  }

  function show(c: Cover): void {
    overlay.position(c.block, c.buffer === buf().type ? c.marker.line : null, c.rows);
  }

  function reposition(): void {
    overlay.refresh();
    for (const e of entries.values()) if (e.cover) show(e.cover);
  }

  function place(e: Entry, hit: Hit): void {
    const b = buf();
    const marker = term.registerMarker(hit.start - (b.baseY + b.cursorY));
    const rows = hit.end - hit.start + 1;
    const c: Cover = { marker, buffer: b.type, rows, cols: term.cols, sig: sigOf(hit.start, rows), block: overlay.add(e.reply) };
    e.cover = c;
    marker.onDispose(() => {
      if (e.cover !== c) return;
      drop(e, "its rows were cleared or trimmed");
      counted();
      schedule();
    });
    show(c);
    log(`${short(e.reply)} covered: rows ${hit.start}–${hit.end} (${b.type} buffer)`);
  }

  function recheck(): void {
    timer = undefined;
    const b = buf();
    const from =
      whole || !top || top.marker.isDisposed || top.buffer !== b.type || b.length < top.length ? 0 : top.marker.line;
    whole = false;
    overlay.refresh();

    // A cover whose rows changed goes, and its reply is looked for again.
    for (const e of entries.values()) {
      const c = e.cover;
      if (!c || c.buffer !== b.type || c.marker.line + c.rows <= from) continue;
      if (c.cols !== term.cols) drop(e, "the width changed");
      else if (sigOf(c.marker.line, c.rows) !== c.sig) drop(e, "its rows changed");
    }

    const all = [...entries.values()];
    if (all.some((e) => !e.cover)) {
      // Covered replies take part, so that an older reply's hit can't take a newer one's rows.
      const hits = assign(linesOf(b), all.map((e) => ({ id: e.reply.id, w: e.w })), from);
      const rowsOf = (c: Cover): Hit => ({ start: c.marker.line, end: c.marker.line + c.rows - 1 });
      const meets = (a: Hit, h: Hit) => a.start <= h.end && h.start <= a.end;
      // Newest first, as `assign` gives the rows: a newer reply's hit takes
      // them from an older reply's cover, never from a newer one's.
      for (let k = all.length - 1; k >= 0; k--) {
        const e = all[k];
        const hit = e.cover ? undefined : hits.get(e.reply.id);
        if (!hit) continue;
        const over = all.filter((o) => o !== e && o.cover?.buffer === b.type && meets(rowsOf(o.cover), hit));
        if (over.some((o) => all.indexOf(o) > k)) continue;
        for (const o of over) drop(o, `${short(e.reply)} is newer and has these rows`);
        place(e, hit);
      }
    }

    top?.marker.dispose();
    top = { marker: term.registerMarker(-b.cursorY), buffer: b.type, length: b.length };
    counted();
  }

  function schedule(wholeBuffer = false): void {
    if (wholeBuffer) whole = true;
    clearTimeout(timer);
    timer = setTimeout(recheck, DEBOUNCE_MS);
  }

  const listeners: IDisposable[] = [
    term.onWriteParsed(() => schedule()),
    term.onResize(() => schedule(true)),
    term.buffer.onBufferChange(() => {
      schedule(true);
      reposition();
    }),
    term.onRender(reposition),
    term.onScroll(reposition),
  ];

  function clear(): void {
    for (const e of entries.values()) drop(e, "cleared");
    entries.clear();
    counted();
  }

  return {
    addReply(r) {
      if (entries.has(r.id)) return;
      entries.set(r.id, { reply: r, w: wanted(r.text), cover: null });
      // Its text may already be anywhere in the scrollback.
      schedule(true);
    },
    setRaw(raw) {
      overlay.setRaw(raw);
      if (!raw) reposition();
    },
    clear,
    dispose() {
      clearTimeout(timer);
      for (const l of listeners) l.dispose();
      clear();
      top?.marker.dispose();
      overlay.dispose();
    },
  };
}
