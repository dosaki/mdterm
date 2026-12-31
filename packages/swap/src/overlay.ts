import type { Terminal } from "@xterm/xterm";
import type { Reply, SwapOptions } from "./index";
import { renderMarkdown } from "./render";
import { strayKey } from "./stray";

/**
 * The least a reply is shrunk to fit its rows. One that needs more (a tall
 * picture, say) scrolls instead, at its own size.
 */
const MIN_ZOOM = 0.8;

/** One cover: a reply's rendered Markdown, laid over the rows Claude printed it on. */
export class Block {
  readonly el = document.createElement("div");
  readonly body = document.createElement("div");
  /** The block height the overflow was last measured at; -1 measures it again. */
  measuredAt = -1;
  private shown = { top: NaN, height: NaN, hidden: false };

  constructor(readonly reply: Reply, content: HTMLElement) {
    this.el.className = "swap-block";
    this.el.dataset.id = reply.id;
    this.body.className = "swap-body";
    this.body.append(content);
    const copy = button("swap-copy", "Copy");
    const expand = button("swap-expand", "Expand");
    this.el.append(this.body, copy, expand);
    this.body.addEventListener("scroll", () => this.markEnd(), { passive: true });
  }

  /** Marks the block `swap-end` while its body is scrolled to the end. */
  markEnd(): void {
    const b = this.body;
    this.el.classList.toggle("swap-end", b.scrollTop + b.clientHeight >= b.scrollHeight - 1);
  }

  get height(): number {
    return this.shown.height;
  }

  get hidden(): boolean {
    return this.shown.hidden;
  }

  /** Sets the block's place and size, writing only what changed. */
  set(top: number, height: number, hidden: boolean): void {
    const s = this.el.style;
    if (top !== this.shown.top) s.top = `${top}px`;
    if (height !== this.shown.height) {
      s.height = `${height}px`;
      s.setProperty("--swap-h", `${height}px`);
    }
    if (hidden !== this.shown.hidden) s.display = hidden ? "none" : "";
    this.shown = { top, height, hidden };
  }
}

/**
 * The layer the covers sit in, inside `.xterm-screen`: xterm's own
 * decorations hide while a program uses the alternate screen.
 */
export class Overlay {
  private readonly screen: HTMLElement;
  private readonly layer = document.createElement("div");
  private pop: { el: HTMLElement; close(): void } | null = null;
  private vars = "";
  private raw = false;

  constructor(
    private readonly term: Terminal,
    private readonly opts: SwapOptions,
  ) {
    const screen = term.element?.querySelector<HTMLElement>(".xterm-screen");
    if (!screen) throw new Error("swap: attach after term.open()");
    this.screen = screen;
    this.layer.className = "swap-layer";
    screen.append(this.layer);
    this.layer.addEventListener("wheel", (e) => this.wheel(e), { passive: false });
    // xterm takes every mousedown in its element (to focus itself, start a
    // selection, or report it to the program); a block's clicks and
    // selections are the block's own.
    this.layer.addEventListener("mousedown", (e) => e.stopPropagation());
    // Selecting text in a block moves the focus off the terminal, and
    // focusing it would drop the selection; the first key gives it back.
    // On the document, a pop-over's Esc (on the window) comes first.
    document.addEventListener("keydown", this.strayKey, true);
  }

  rowH(): number {
    return this.screen.clientHeight / this.term.rows;
  }

  add(reply: Reply): Block {
    const block = new Block(reply, renderMarkdown(reply.text, reply, this.opts.imageUrl));
    block.el.addEventListener("click", (e) => this.click(block, e));
    // An image that loads (or a web image let in) changes the reply's height.
    block.body.addEventListener("load", () => this.remeasure(block), true);
    this.layer.append(block.el);
    return block;
  }

  remove(block: Block): void {
    block.el.remove();
  }

  /** Lays `block` over `rows` rows from buffer row `line` of the active buffer; null hides it. */
  position(block: Block, line: number | null, rows: number): void {
    const rowH = this.rowH();
    const top = line === null ? 0 : (line - this.term.buffer.active.viewportY) * rowH;
    const height = rows * rowH;
    const hidden = line === null || top + height <= 0 || top >= this.term.rows * rowH;
    block.set(top, height, hidden);
    if (!hidden && !this.raw && block.measuredAt !== height) {
      block.measuredAt = height;
      this.measure(block);
    }
  }

  /** Follows the terminal's colours, font and cell size. */
  refresh(): void {
    const t = this.term.options.theme ?? {};
    const o = this.term.options;
    const vars: [string, string | undefined][] = [
      ["--swap-bg", t.background],
      ["--swap-fg", t.foreground],
      ["--swap-red", t.red],
      ["--swap-green", t.green],
      ["--swap-yellow", t.yellow],
      ["--swap-blue", t.blue],
      ["--swap-magenta", t.magenta],
      ["--swap-cyan", t.cyan],
      ["--swap-muted", t.brightBlack],
      ["--swap-row", `${this.rowH()}px`],
      ["--swap-cell", `${this.screen.clientWidth / this.term.cols}px`],
      ["--swap-font-size", o.fontSize ? `${o.fontSize}px` : undefined],
      ["--swap-mono", o.fontFamily],
    ];
    const key = vars.map(([, v]) => v).join("|");
    if (key === this.vars) return;
    this.vars = key;
    for (const [name, value] of vars) {
      if (value) this.layer.style.setProperty(name, value);
      else this.layer.style.removeProperty(name);
    }
  }

  setRaw(raw: boolean): void {
    this.raw = raw;
    this.layer.style.display = raw ? "none" : "";
    if (raw) this.pop?.close();
  }

  dispose(): void {
    document.removeEventListener("keydown", this.strayKey, true);
    this.pop?.close();
    this.layer.remove();
  }

  private readonly strayKey = (e: KeyboardEvent): void => {
    const sel = window.getSelection();
    const focused = document.activeElement;
    if (this.pop || this.raw || !sel || sel.isCollapsed) return;
    if (focused && focused !== document.body) return;
    if (!this.layer.contains(sel.anchorNode) || !this.layer.contains(sel.focusNode)) return;
    if (this.opts.appKey?.(e)) return;
    const what = strayKey(e);
    if (what === "ignore") return;
    this.term.focus();
    if (what === "forward") {
      e.preventDefault();
      e.stopPropagation();
      this.term.textarea?.dispatchEvent(new KeyboardEvent("keydown", e));
    }
  };

  private remeasure(block: Block): void {
    block.measuredAt = -1;
    if (!block.hidden && !this.raw) {
      block.measuredAt = block.height;
      this.measure(block);
    }
  }

  /**
   * A reply taller than its rows (a second font, a wrap Claude did not
   * make) shrinks to fit them, down to MIN_ZOOM; past that it scrolls.
   */
  private measure(block: Block): void {
    const b = block.body;
    const md = b.firstElementChild as HTMLElement | null;
    const spill = () => b.scrollHeight - b.clientHeight > 2;
    if (md) md.style.zoom = "";
    if (md && spill() && b.clientHeight > 0) {
      let zoom = 1;
      // Shrinking narrows the text too, so it may wrap less: look again.
      for (let i = 0; i < 3 && spill(); i++) {
        zoom *= b.clientHeight / b.scrollHeight;
        if (zoom < MIN_ZOOM) break;
        md.style.zoom = String(zoom);
      }
      if (zoom < MIN_ZOOM) md.style.zoom = "";
    }
    block.el.classList.toggle("swap-over", spill());
    block.markEnd();
  }

  private click(block: Block, e: MouseEvent): void {
    const target = e.target as Element;
    if (target.closest(".swap-copy")) {
      navigator.clipboard.writeText(block.reply.text).then(
        () => this.opts.onLog?.(`${short(block.reply)} copied`),
        (err) => this.opts.onLog?.(`${short(block.reply)} copy failed: ${err}`),
      );
    } else if (target.closest(".swap-expand")) {
      this.open(renderMarkdown(block.reply.text, block.reply, this.opts.imageUrl));
    } else if (target instanceof HTMLImageElement && block.body.contains(target)) {
      const img = document.createElement("img");
      img.src = target.src;
      img.alt = target.alt;
      this.open(img);
    }
  }

  /** Shows `content` in a pop-over above the terminal, until Esc or a click outside it. */
  private open(content: HTMLElement): void {
    this.pop?.close();
    const el = document.createElement("div");
    el.className = "swap-pop";
    el.append(content);
    // Its wheel scrolls the pop-over, not the terminal under it.
    el.addEventListener("wheel", (e) => e.stopPropagation());
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      // Esc closes the pop-over; the program (Claude would stop) never sees it.
      e.preventDefault();
      e.stopPropagation();
      close();
    };
    const outside = (e: MouseEvent) => {
      if (!el.contains(e.target as Node)) close();
    };
    const close = () => {
      window.removeEventListener("keydown", key, true);
      document.removeEventListener("mousedown", outside, true);
      el.remove();
      if (this.pop?.el === el) this.pop = null;
    };
    window.addEventListener("keydown", key, true);
    document.addEventListener("mousedown", outside, true);
    this.layer.append(el);
    this.pop = { el, close };
  }

  /**
   * Over a block, the wheel scrolls the block while it has more to show that
   * way; otherwise it scrolls the terminal, or, on the alternate screen, goes
   * to the program as xterm would send it.
   */
  private wheel(e: WheelEvent): void {
    const block = (e.target as Element).closest(".swap-block");
    if (!block) return;
    // xterm, further up, would scroll the terminal as well.
    e.stopPropagation();
    const rowH = this.rowH();
    const dy =
      e.deltaMode === WheelEvent.DOM_DELTA_LINE
        ? e.deltaY * rowH
        : e.deltaMode === WheelEvent.DOM_DELTA_PAGE
          ? e.deltaY * this.screen.clientHeight
          : e.deltaY;
    if (dy === 0) return;
    const body = block.querySelector<HTMLElement>(".swap-body")!;
    if (block.classList.contains("swap-over")) {
      const more = dy < 0 ? body.scrollTop > 0 : body.scrollTop + body.clientHeight < body.scrollHeight - 1;
      if (more) return;
    }
    e.preventDefault();
    const lines = Math.max(1, Math.round(Math.abs(dy) / rowH));
    if (this.term.buffer.active.type === "normal") {
      this.term.scrollLines(Math.sign(dy) * lines);
    } else if (this.term.modes.mouseTrackingMode !== "none") {
      // The program asked for the mouse: xterm reports the wheel to it.
      this.screen.dispatchEvent(new WheelEvent("wheel", e));
    } else {
      const arrow = `\x1b${this.term.modes.applicationCursorKeysMode ? "O" : "["}${dy < 0 ? "A" : "B"}`;
      for (let i = 0; i < lines; i++) this.term.input(arrow);
    }
  }
}

function button(className: string, label: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = className;
  b.textContent = label;
  return b;
}

export const short = (r: Reply) => r.id.slice(0, 8);
