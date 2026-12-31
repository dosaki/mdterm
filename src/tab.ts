import { FitAddon } from "@xterm/addon-fit";
import { ImageAddon } from "@xterm/addon-image";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { attach, coverSelection, type Reply, type SwapHandle } from "@mdterm/swap";
import "@mdterm/swap/styles.css";
import { convertFileSrc } from "@tauri-apps/api/core";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { closeTab, decode, openTab, resizeTab, writeTab, type TabFrame } from "./backend";
import { appKey, osOf, type AppAction } from "./keys";
import { openLink } from "./links";
import { currentTheme, onThemeChange } from "./theme";
import { ownTitle } from "./title";

const OS = osOf(navigator.platform);
const encoder = new TextEncoder();

export type TabEvents = {
  /** An app shortcut that the tab does not handle itself. */
  onAction(action: AppAction): void;
  /** The shell ended. */
  onExit(): void;
  /** The tab's title changed: the program's own, or its folder's name. */
  onTitle(title: string): void;
  /** The rendered count or the raw view changed: redraw the badge. */
  onBadge(): void;
};

/** A local image's URL: the backend's `mdimg` protocol, given the Markdown's own `src`. */
export function imageUrl(src: string, r: Reply): string {
  return /^https?:/i.test(src) ? src : convertFileSrc(src, "mdimg") + "?cwd=" + encodeURIComponent(r.cwd);
}

/** One tab: an xterm joined to a backend pty. */
export class Tab {
  readonly el = document.createElement("div");
  readonly term: Terminal;
  /** The foreground program's folder, once the backend reports it. */
  cwd: string | undefined;
  /** How many replies are covered now. */
  rendered = 0;
  /** Raw view: the covers are hidden and Claude's own text shows. */
  raw = false;
  private swap: SwapHandle | undefined;
  /** The title the program set (OSC), until the program in front changes. */
  private programTitle = "";
  /** The agent in front at the last check; undefined before the first. */
  private agent: string | null | undefined;
  /** Replies that came before the terminal was opened. */
  private early: Reply[] = [];
  private fit = new FitAddon();
  private id: number | undefined;
  private closed = false;
  private resizeObserver: ResizeObserver;
  /** Stops following the system's appearance; the listener would keep the tab alive. */
  private unfollowTheme: () => void;

  constructor(
    private events: TabEvents,
    cwd?: string,
  ) {
    this.el.className = "tab-pane";
    this.term = new Terminal({
      allowProposedApi: true,
      scrollback: 10000,
      fontFamily: "Menlo, monospace",
      fontSize: 13,
      cursorBlink: true,
      theme: currentTheme(),
      // A program's links (OSC 8, as Claude prints them) open in the browser
      // or mail app on a click, with no confirm() first; other schemes don't.
      linkHandler: { activate: (_e, url) => openLink(url), allowNonHttpProtocols: true },
    });
    this.term.loadAddon(this.fit);
    this.term.loadAddon(new ImageAddon());
    this.unfollowTheme = onThemeChange((theme) => (this.term.options.theme = theme));
    this.term.attachCustomKeyEventHandler((ev) => this.key(ev));
    this.term.onData((s) => this.send(encoder.encode(s)));
    this.term.onBinary((s) => this.send(Uint8Array.from(s, (c) => c.charCodeAt(0))));
    // A new terminal selection replaces one in a cover, so Copy takes the newer.
    this.term.onSelectionChange(() => {
      if (this.term.hasSelection() && coverSelection(this.el)) window.getSelection()?.removeAllRanges();
    });
    this.term.onTitleChange((t) => {
      this.programTitle = ownTitle(t);
      this.events.onTitle(this.title());
    });
    this.term.onResize(({ rows, cols }) => {
      if (this.id !== undefined) void resizeTab(this.id, rows, cols);
    });
    this.resizeObserver = new ResizeObserver(() => requestAnimationFrame(() => this.refit()));
    this.resizeObserver.observe(this.el);
    // A click on a cover (Copy, Expand, Load image, a link) leaves the focus
    // off the terminal; give it back, unless the click selected text.
    this.el.addEventListener("click", (e) => {
      if (!(e.target as Element).closest(".swap-layer")) return;
      if (window.getSelection()?.toString()) return;
      this.term.focus();
    });
    void this.open(cwd);
  }

  /** Puts the terminal into `host` and sizes it; call when the tab becomes visible. */
  mount(host: HTMLElement): void {
    if (!this.term.element) {
      host.appendChild(this.el);
      this.term.open(this.el);
      this.swap = attach(this.term, {
        imageUrl,
        onLog: (line) => console.debug(`swap: ${line}`),
        // The app's shortcuts still work while text is selected in a cover.
        appKey: (ev) => !this.key(ev),
        onCount: (n) => {
          this.rendered = n;
          this.events.onBadge();
        },
      });
      for (const r of this.early.splice(0)) this.swap.addReply(r);
    }
  }

  show(visible: boolean): void {
    this.el.style.display = visible ? "" : "none";
    if (visible) {
      this.refit();
      this.term.focus();
    }
  }

  refit(): void {
    if (!this.term.element || this.el.offsetParent === null) return;
    try {
      this.fit.fit();
    } catch {
      // The pane has no size yet.
    }
  }

  /** The program's own title, else the name of the folder it runs in. */
  title(): string {
    if (this.programTitle) return this.programTitle;
    return this.cwd?.split(/[\\/]/).filter(Boolean).pop() ?? (this.cwd ? "/" : "");
  }

  /** Raw view on or off: Claude's own text, or the rendered replies over it. */
  toggleRaw(): void {
    this.raw = !this.raw;
    this.swap?.setRaw(this.raw);
    this.events.onBadge();
  }

  /**
   * Copies the selection: text selected in a rendered reply, else the
   * terminal's. On macOS the Edit menu calls this too, so WebKit's own copy
   * never runs.
   */
  copy(): void {
    const text = coverSelection(this.el) || this.term.getSelection();
    if (text) void writeText(text);
  }

  /** Drops the selection, in a cover or the terminal, and gives the terminal the focus. */
  private unselect(): void {
    window.getSelection()?.removeAllRanges();
    this.term.clearSelection();
    this.term.focus();
  }

  paste(): void {
    void readText().then((t) => t && this.term.paste(t));
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.unfollowTheme();
    this.resizeObserver.disconnect();
    this.swap?.dispose();
    if (this.id !== undefined) void closeTab(this.id);
    this.term.dispose();
    this.el.remove();
  }

  private async open(cwd?: string): Promise<void> {
    const id = await openTab(cwd, this.term.rows, this.term.cols, (f) => this.frame(f));
    if (this.closed) {
      void closeTab(id);
      return;
    }
    this.id = id;
    void resizeTab(id, this.term.rows, this.term.cols);
  }

  private frame(f: TabFrame): void {
    if (this.closed) return;
    switch (f.kind) {
      case "output":
        this.term.write(decode(f.data));
        break;
      case "exit":
        this.events.onExit();
        break;
      case "agent":
        // A new Claude session keeps the old covers; a screen clear removes them.
        if (this.agent !== undefined && f.agent !== this.agent) this.programTitle = "";
        this.agent = f.agent;
        this.cwd = f.cwd ?? undefined;
        this.events.onTitle(this.title());
        break;
      case "reply":
        if (this.swap) this.swap.addReply(f.reply);
        else this.early.push(f.reply);
        break;
    }
  }

  private send(bytes: Uint8Array): void {
    if (this.id !== undefined) void writeTab(this.id, bytes);
  }

  /** Returns false when the app handles the key and xterm must not. */
  private key(ev: KeyboardEvent): boolean {
    if (ev.type !== "keydown") return true;
    const selected = !!coverSelection(this.el) || this.term.hasSelection();
    const action = appKey(ev, OS, selected);
    if (action === null) return true;
    ev.preventDefault();
    if (action === "copy") {
      this.copy();
      // Windows' Ctrl+C copies once, as in Windows Terminal: the next one
      // goes to the program.
      if (OS === "windows" && !ev.shiftKey) this.unselect();
    } else if (action === "paste") {
      this.paste();
    } else {
      this.events.onAction(action);
    }
    return false;
  }
}
