import { openUrl } from "@tauri-apps/plugin-opener";

/** Whether the app opens `url`: web and mail links only. */
export function openable(url: string): boolean {
  return /^(https?|mailto):/i.test(url);
}

/** Opens `url` in the default browser or mail app, if it is openable. */
export function openLink(url: string): void {
  if (openable(url)) void openUrl(url);
}
