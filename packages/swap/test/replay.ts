/// <reference types="node" />
import { readFileSync } from "node:fs";
import { Terminal } from "@xterm/headless";

type Event =
  | { t: number; type: "out"; d: string }
  | { t: number; type: "resize"; cols: number; rows: number }
  | { t: number; type: "reply"; id: string; text: string; cwd: string };

export interface Reply {
  id: string;
  text: string;
  cwd: string;
}

/** Plays a spike recording into a headless terminal, up to `until` ms. */
export async function replay(
  file: string,
  opts: { until?: number } = {},
): Promise<{ term: Terminal; replies: Reply[] }> {
  const events = readFileSync(file, "utf8")
    .split("\n")
    .filter((l) => l.trim() !== "")
    .map((l) => JSON.parse(l) as Event)
    .filter((e) => opts.until === undefined || e.t <= opts.until);
  const size = events.find((e) => e.type === "resize");
  const term = new Terminal({
    allowProposedApi: true,
    scrollback: 10000,
    ...(size ? { cols: size.cols, rows: size.rows } : {}),
  });
  const replies = new Map<string, Reply>();
  for (const e of events) {
    if (e.type === "out") await new Promise<void>((done) => term.write(e.d, done));
    else if (e.type === "resize") term.resize(e.cols, e.rows);
    else if (!replies.has(e.id)) replies.set(e.id, { id: e.id, text: e.text, cwd: e.cwd });
  }
  return { term, replies: [...replies.values()] };
}
