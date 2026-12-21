export type AppAction = "copy" | "paste" | "newTab" | "closeTab" | "rawView" | { tab: number };

/**
 * The app's own shortcuts. Plain Ctrl+C and the rest go to the program.
 * macOS uses Cmd; elsewhere Ctrl+Shift (tab switching uses Alt+digit).
 */
export function appKey(ev: KeyboardEvent, mac: boolean): AppAction | null {
  const k = ev.key.toLowerCase();
  if (mac) {
    if (!ev.metaKey || ev.ctrlKey || ev.altKey) return null;
    if (/^[1-9]$/.test(k) && !ev.shiftKey) return { tab: Number(k) - 1 };
    if (ev.shiftKey) return k === "r" ? "rawView" : null;
    return plain(k);
  }
  if (ev.altKey && !ev.ctrlKey && !ev.metaKey && !ev.shiftKey && /^[1-9]$/.test(ev.key)) {
    return { tab: Number(ev.key) - 1 };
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
