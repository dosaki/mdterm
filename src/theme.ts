import type { ITheme } from "@xterm/xterm";

export const LIGHT: ITheme = {
  background: "#ffffff",
  foreground: "#1f2328",
  cursor: "#1f2328",
  cursorAccent: "#ffffff",
  selectionBackground: "#b6d6fd",
  black: "#24292f",
  red: "#b3261e",
  green: "#1a7f37",
  yellow: "#7a5a00",
  blue: "#0550ae",
  magenta: "#8250df",
  cyan: "#1b7c83",
  white: "#6e7781",
  brightBlack: "#57606a",
  brightRed: "#cf222e",
  brightGreen: "#2da44e",
  brightYellow: "#9a6700",
  brightBlue: "#0969da",
  brightMagenta: "#a475f9",
  brightCyan: "#3192aa",
  brightWhite: "#8c959f",
};

export const DARK: ITheme = {
  background: "#16181d",
  foreground: "#d8dee9",
  cursor: "#d8dee9",
  cursorAccent: "#16181d",
  selectionBackground: "#3b4a63",
  black: "#2b303b",
  red: "#ff6b6b",
  green: "#8fd694",
  yellow: "#f0c674",
  blue: "#6cb2ff",
  magenta: "#c397d8",
  cyan: "#70d0d8",
  white: "#d8dee9",
  brightBlack: "#6b7385",
  brightRed: "#ff8a8a",
  brightGreen: "#a9e5ad",
  brightYellow: "#ffd98a",
  brightBlue: "#8cc5ff",
  brightMagenta: "#d7b0e8",
  brightCyan: "#8fe3ea",
  brightWhite: "#ffffff",
};

const query = () => window.matchMedia("(prefers-color-scheme: dark)");

export function currentTheme(): ITheme {
  return query().matches ? DARK : LIGHT;
}

/**
 * Calls `fn` with the new theme whenever the system's appearance changes,
 * until the function it returns is called.
 */
export function onThemeChange(fn: (theme: ITheme) => void): () => void {
  const q = query();
  const changed = () => fn(currentTheme());
  q.addEventListener("change", changed);
  return () => q.removeEventListener("change", changed);
}
