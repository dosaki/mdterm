import { FitAddon } from "@xterm/addon-fit";
import { ImageAddon } from "@xterm/addon-image";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { closeTab, decode, openTab, resizeTab, writeTab, type TabFrame } from "./backend";
import { appKey, type AppAction } from "./keys";
import { currentTheme, onThemeChange } from "./theme";

const MAC = navigator.platform.toLowerCase().includes("mac");
const encoder = new TextEncoder();

export type TabEvents = {
  /** An app shortcut that the tab does not handle itself. */
  onAction(action: AppAction): void;
  /** The shell ended. */
  onExit(): void;
  /** The program set a new title. */
  onTitle(title: string): void;
};

/** One tab: an xterm joined to a backend pty. */
export class Tab {
  readonly el = document.createElement("div");
  readonly term: Terminal;
  /** The foreground program's folder, once the backend reports it. */
  cwd: string | undefined;
  private fit = new FitAddon();
  private id: number | undefined;
  private closed = false;
  private resizeObserver: ResizeObserver;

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
    });
    this.term.loadAddon(this.fit);
    this.term.loadAddon(new ImageAddon());
    onThemeChange((theme) => (this.term.options.theme = theme));
    this.term.attachCustomKeyEventHandler((ev) => this.key(ev));
    this.term.onData((s) => this.send(encoder.encode(s)));
    this.term.onBinary((s) => this.send(Uint8Array.from(s, (c) => c.charCodeAt(0))));
    this.term.onTitleChange((t) => this.events.onTitle(t));
    this.term.onResize(({ rows, cols }) => {
      if (this.id !== undefined) void resizeTab(this.id, rows, cols);
    });
    this.resizeObserver = new ResizeObserver(() => requestAnimationFrame(() => this.refit()));
    this.resizeObserver.observe(this.el);
    void this.open(cwd);
  }

  /** Puts the terminal into `host` and sizes it; call when the tab becomes visible. */
  mount(host: HTMLElement): void {
    if (!this.term.element) {
      host.appendChild(this.el);
      this.term.open(this.el);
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

  /** Copies the selection; on macOS the Edit menu calls this too. */
  copy(): void {
    const text = this.term.getSelection();
    if (text) void writeText(text);
  }

  paste(): void {
    void readText().then((t) => t && this.term.paste(t));
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.resizeObserver.disconnect();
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
        this.cwd = f.cwd ?? undefined;
        break;
    }
  }

  private send(bytes: Uint8Array): void {
    if (this.id !== undefined) void writeTab(this.id, bytes);
  }

  /** Returns false when the app handles the key and xterm must not. */
  private key(ev: KeyboardEvent): boolean {
    if (ev.type !== "keydown") return true;
    const action = appKey(ev, MAC);
    if (action === null) return true;
    ev.preventDefault();
    if (action === "copy") {
      this.copy();
    } else if (action === "paste") {
      this.paste();
    } else {
      this.events.onAction(action);
    }
    return false;
  }
}
