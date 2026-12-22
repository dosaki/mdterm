import { Channel, invoke } from "@tauri-apps/api/core";
import type { Reply } from "@mdterm/swap";

/** What a tab streams to the window, bytes as base64. */
export type TabFrame =
  | { kind: "output"; data: string }
  | { kind: "exit" }
  | { kind: "agent"; agent: string | null; cwd: string | null }
  | { kind: "reply"; reply: Reply };

export type Settings = { renderClaude: boolean };

export function decode(b64: string): Uint8Array {
  return Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
}

export function encode(bytes: Uint8Array): string {
  return btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(""));
}

export async function openTab(
  cwd: string | undefined,
  rows: number,
  cols: number,
  onFrame: (frame: TabFrame) => void,
): Promise<number> {
  const channel = new Channel<TabFrame>();
  channel.onmessage = onFrame;
  return invoke<number>("tab_open", { cwd: cwd ?? null, rows, cols, onFrame: channel });
}

export function writeTab(id: number, bytes: Uint8Array): Promise<void> {
  return invoke("tab_write", { id, data: encode(bytes) });
}

export function resizeTab(id: number, rows: number, cols: number): Promise<void> {
  return invoke("tab_resize", { id, rows, cols });
}

export function closeTab(id: number): Promise<void> {
  return invoke("tab_close", { id });
}

export function getSettings(): Promise<Settings> {
  return invoke("settings_get");
}

export function setSettings(settings: Settings): Promise<void> {
  return invoke("settings_set", { settings });
}

/** The newer version's number, or null (also when the check fails: it only logs). */
export async function updateCheck(): Promise<string | null> {
  try {
    return await invoke<string | null>("update_check");
  } catch {
    return null;
  }
}

/** Installs the update the last check found and restarts the app. */
export function updateInstall(): Promise<void> {
  return invoke<void>("update_install");
}
