export type AppAction = "copy" | "paste" | "newTab" | "closeTab" | "rawView" | { tab: number };

export type Os = "mac" | "windows" | "linux";

/** The OS the app runs on, from the webview's platform string. */
export function osOf(platform: string): Os {
  const p = platform.toLowerCase();
  return p.includes("mac") ? "mac" : p.includes("win") ? "windows" : "linux";
}

/**
 * The app's own shortcuts. Plain Ctrl+C and the rest go to the program.
 * macOS uses Cmd; elsewhere Ctrl+Shift (tab switching uses Alt+digit). On
 * Windows, as in Windows Terminal, Ctrl+C also copies while text is
 * `selected`, and Ctrl+V pastes.
 */
export function appKey(ev: KeyboardEvent, os: Os, selected = false): AppAction | null {
  const k = ev.key.toLowerCase();
  if (os === "mac") {
    if (!ev.metaKey || ev.ctrlKey || ev.altKey) return null;
    if (/^[1-9]$/.test(k) && !ev.shiftKey) return { tab: Number(k) - 1 };
    if (ev.shiftKey) return k === "r" ? "rawView" : null;
    return plain(k);
  }
  if (ev.altKey && !ev.ctrlKey && !ev.metaKey && !ev.shiftKey && /^[1-9]$/.test(ev.key)) {
    return { tab: Number(ev.key) - 1 };
  }
  if (os === "windows" && ev.ctrlKey && !ev.shiftKey && !ev.altKey && !ev.metaKey) {
    if (k === "c" && selected) return "copy";
    if (k === "v") return "paste";
    return null;
  }
  if (!ev.ctrlKey || !ev.shiftKey || ev.altKey || ev.metaKey) return null;
  return k === "r" ? "rawView" : plain(k);
}

function plain(k: string): AppAction | null {
  switch (k) {
    case "c":
      return "copy";
    case "v":
      return "paste";
    case "t":
      return "newTab";
    case "w":
      return "closeTab";
    default:
      return null;
  }
}
