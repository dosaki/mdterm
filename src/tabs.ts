import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { AppAction } from "./keys";
import { updateCheck, updateInstall } from "./backend";
import { UpdateButton } from "./updateButton";
import { Tab } from "./tab";

type Entry = { tab: Tab; button: HTMLButtonElement; label: HTMLSpanElement; badge: HTMLSpanElement };

/** The tab bar and the tabs behind it. */
export class Tabs {
  private entries: Entry[] = [];
  private current: Entry | undefined;
  private bar = document.createElement("div");
  private strip = document.createElement("div");
  private panes = document.createElement("div");
  private count = 0;
  private update = new UpdateButton(updateCheck, updateInstall);

  constructor(root: HTMLElement) {
    this.bar.className = "tab-bar";
    this.strip.className = "tab-strip";
    this.panes.className = "tab-panes";
    const add = document.createElement("button");
    add.className = "tab-add";
    add.textContent = "+";
    add.title = "New tab";
    add.addEventListener("click", () => this.open());
    this.bar.append(this.strip, add, this.update.button);
    root.append(this.bar, this.panes);
    void listen<string>("menu", (e) => {
      if (e.payload === "copy") this.current?.tab.copy();
      else if (e.payload === "paste") this.current?.tab.paste();
    });
  }

  /** Checks for a newer version now and every 6 hours; a failure shows nothing. */
  watchUpdates(): void {
    this.update.watch();
  }

  /** Opens a tab in the current tab's folder (`$HOME` when it is not known). */
  open(): void {
    const entry = {} as Entry;
    const tab = new Tab(
      {
        onAction: (a) => this.action(a),
        onExit: () => this.close(entry),
        onTitle: (t) => this.setLabel(entry, t),
        onBadge: () => this.badge(entry),
      },
      this.current?.tab.cwd,
    );
    const button = document.createElement("button");
    button.className = "tab-button";
    const label = document.createElement("span");
    label.className = "tab-label";
    label.textContent = `Tab ${++this.count}`;
    const badge = document.createElement("span");
    badge.className = "tab-badge";
    badge.hidden = true;
    // A span: a button cannot hold another button.
    const close = document.createElement("span");
    close.className = "tab-close";
    close.textContent = "×";
    close.title = "Close tab";
    close.setAttribute("role", "button");
    close.setAttribute("aria-label", "Close tab");
    close.addEventListener("click", (e) => {
      e.stopPropagation();
      this.close(entry);
    });
    button.append(label, badge, close);
    button.addEventListener("click", () => this.select(entry));
    // A middle click closes the tab, as in a browser.
    button.addEventListener("auxclick", (e) => {
      if (e.button === 1) this.close(entry);
    });
    Object.assign(entry, { tab, button, label, badge });
    this.entries.push(entry);
    this.strip.appendChild(button);
    tab.mount(this.panes);
    this.select(entry);
  }

  /** The tab's badge: "raw" in raw view, else "N rendered", hidden at 0. */
  private badge(entry: Entry): void {
    const { raw, rendered } = entry.tab;
    const text = raw ? "raw" : rendered > 0 ? `${rendered} rendered` : "";
    entry.badge.hidden = text === "";
    entry.badge.textContent = text;
  }

  private setLabel(entry: Entry, title: string): void {
    if (title) entry.label.textContent = title;
  }

  private select(entry: Entry): void {
    this.current = entry;
    for (const e of this.entries) {
      const on = e === entry;
      e.button.classList.toggle("active", on);
      e.tab.show(on);
    }
  }

  private close(entry: Entry): void {
    const i = this.entries.indexOf(entry);
    if (i < 0) return;
    this.entries.splice(i, 1);
    entry.tab.close();
    entry.button.remove();
    if (this.entries.length === 0) {
      this.current = undefined;
      void getCurrentWindow().close();
    } else if (this.current === entry) {
      this.select(this.entries[Math.min(i, this.entries.length - 1)]);
    }
  }

  private action(a: AppAction): void {
    if (a === "newTab") this.open();
    else if (a === "closeTab") {
      if (this.current) this.close(this.current);
    } else if (a === "rawView") {
      this.current?.tab.toggleRaw();
    } else if (typeof a === "object") {
      const target = this.entries[a.tab];
      if (target) this.select(target);
    }
  }
}
