/** Keys that only modify another key: pressed alone, they are no input. */
const MODIFIERS = new Set(["Shift", "Control", "Alt", "AltGraph", "Meta", "OS", "CapsLock", "Fn", "FnLock", "NumLock", "ScrollLock", "Hyper", "Super", "Symbol", "SymbolLock"]);

/**
 * What to do with a key pressed while the focus is off the terminal (a
 * selection in a cover took it): leave it alone, focus the terminal and let
 * the page deliver the character to it, or focus the terminal and hand
 * xterm the key, since xterm reads that kind on keydown only.
 */
export function strayKey(ev: KeyboardEvent): "ignore" | "focus" | "forward" {
  if (ev.metaKey || MODIFIERS.has(ev.key)) return "ignore";
  if (ev.isComposing || ev.key === "Dead" || ev.key === "Process" || ev.keyCode === 229) return "focus";
  if ([...ev.key].length === 1 && !ev.ctrlKey) return "focus";
  return "forward";
}
