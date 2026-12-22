import { KEY_LEN, TAIL_LEN, alnum, type Wanted } from "./normalise";

/** A terminal buffer's rows, as the matcher reads them. */
export interface Lines {
  length: number;
  text(i: number): string;
  wrapped(i: number): boolean;
}

/** A reply's buffer rows, inclusive. */
export interface Hit {
  start: number;
  end: number;
}

/** The first row of something Claude printed: its text, or a tool call. */
export const START = /^\s{0,2}[⏺●]\s?/;

/** How much shorter than the reply the screen's text may be. */
const SCREEN_SHORTFALL = 40;

/**
 * Every block on screen that could be the reply, top to bottom: a start row
 * and the indented (or wrapped) rows under it, up to the next row at the
 * left edge, whose letters and digits begin with the reply's key, show its
 * probes in order and reach its tail, within a window around the reply's
 * length. A short reply must match exactly.
 */
export function findHits(lines: Lines, w: Wanted, from = 0): Hit[] {
  const rows = cached(lines);
  return hitsAt(rows, w, startRows(rows, from));
}

/**
 * Gives each reply its rows. `replies` comes oldest first; from the newest
 * back, each reply takes its last hit whose rows meet no row a newer reply
 * has claimed. A reply with no free hit is left out.
 */
export function assign(
  lines: Lines,
  replies: { id: string; w: Wanted }[],
  from = 0,
): Map<string, Hit> {
  const rows = cached(lines);
  const starts = startRows(rows, from);
  const claimed: Hit[] = [];
  const out = new Map<string, Hit>();
  for (let r = replies.length - 1; r >= 0; r--) {
    const hits = hitsAt(rows, replies[r].w, starts);
    for (let h = hits.length - 1; h >= 0; h--) {
      const hit = hits[h];
      if (claimed.some((c) => hit.start <= c.end && c.start <= hit.end)) continue;
      claimed.push(hit);
      out.set(replies[r].id, hit);
      break;
    }
  }
  return out;
}

/** The parts of an xterm buffer (`@xterm/xterm` or `@xterm/headless`) the matcher reads. */
export interface BufferLike {
  readonly length: number;
  getLine(y: number): { readonly isWrapped: boolean; translateToString(trimRight?: boolean): string } | undefined;
}

export function linesOf(buffer: BufferLike): Lines {
  return {
    length: buffer.length,
    text: (i) => buffer.getLine(i)?.translateToString(true) ?? "",
    wrapped: (i) => buffer.getLine(i)?.isWrapped ?? false,
  };
}

/**
 * The rows where a reply or tool call may begin: START rows at column 0, and
 * indented START rows that don't follow a block's content. An indented
 * `  ⏺ Done.` under other indented rows (in a code block, say) is content.
 */
function startRows(lines: Lines, from: number): number[] {
  const rows: number[] = [];
  for (let i = Math.max(0, from); i < lines.length; i++) {
    const t = lines.text(i);
    if (START.test(t) && (/^[⏺●]/.test(t) || !followsBlock(lines, i))) rows.push(i);
  }
  return rows;
}

/** Whether the nearest non-blank row above `i` is part of a block: indented, wrapped or a START row. */
function followsBlock(lines: Lines, i: number): boolean {
  for (let p = i - 1; p >= 0; p--) {
    const t = lines.text(p);
    if (t.trim() === "") continue;
    return t.startsWith("  ") || lines.wrapped(p) || START.test(t);
  }
  return false;
}

function hitsAt(lines: Rows, w: Wanted, starts: number[]): Hit[] {
  if (w.full === "") return [];
  const hits: Hit[] = [];
  for (const i of starts) {
    const hit = hitAt(lines, w, i);
    if (hit) hits.push(hit);
  }
  return hits;
}

/**
 * Reads down from a start row, gathering the rows' letters and digits, and
 * ends on the row where the reply's tail is reached (and any border rows
 * right after it). The reply's block may not end before its text does: a
 * row at the left edge (not one the terminal wrapped) ends the block.
 */
function hitAt(lines: Rows, w: Wanted, i: number): Hit | undefined {
  // A short reply has no room for the screen to differ ("Done." must not
  // cover "Done with the first step."), so its text must match exactly.
  const short = w.full.length <= KEY_LEN + TAIL_LEN;
  let acc = lines.alnum(i); // START's prefix has no letters or digits
  let j = i;
  for (;;) {
    const keyed = acc.length >= w.key.length ? acc.startsWith(w.key) : w.key.startsWith(acc);
    if (!keyed) return undefined;
    const done = short
      ? acc === w.full
      : acc.length >= w.key.length &&
        acc.endsWith(w.tail) &&
        acc.length + SCREEN_SHORTFALL >= w.full.length &&
        inOrder(acc, w.probes);
    if (done) return { start: i, end: bordersAfter(lines, j) };
    if (short && acc.length >= w.full.length) return undefined;
    if (++j >= lines.length) return undefined;
    const t = lines.text(j);
    if (t.trim() === "") continue;
    if (!t.startsWith("  ") && !lines.wrapped(j)) return undefined;
    acc += lines.alnum(j);
    if (acc.length > 2 * w.full.length + 200) return undefined;
  }
}

/** Whether each of `probes` is in `text`, each after the one before. */
function inOrder(text: string, probes: string[]): boolean {
  let at = 0;
  for (const p of probes) {
    const i = text.indexOf(p, at);
    if (i < 0) return false;
    at = i + p.length;
  }
  return true;
}

/**
 * The last of the rows right after `end` that are part of the reply's block
 * but hold no letters or digits, such as a table's bottom border. Stops at a
 * blank row, a START row, a row at the left edge or a row with text.
 */
function bordersAfter(lines: Rows, end: number): number {
  for (let k = end + 1; k < lines.length; k++) {
    const t = lines.text(k);
    if (t.trim() === "" || START.test(t) || lines.alnum(k) !== "") break;
    if (!t.startsWith("  ") && !lines.wrapped(k)) break;
    end = k;
  }
  return end;
}

interface Rows extends Lines {
  alnum(i: number): string;
}

/** Reads each row's text, and works out its letters and digits, once however many replies look at it. */
function cached(lines: Lines): Rows {
  const texts: (string | undefined)[] = new Array(lines.length);
  const alnums: (string | undefined)[] = new Array(lines.length);
  const text = (i: number) => (texts[i] ??= lines.text(i));
  return {
    length: lines.length,
    text,
    wrapped: (i) => lines.wrapped(i),
    alnum: (i) => (alnums[i] ??= alnum(text(i))),
  };
}
