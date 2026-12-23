/// <reference types="node" />
// Trial for Windows: each recording in $CONPTY_DIR (written by the
// conpty_replay example) is a fixture played through the platform's
// pseudo-terminal. Its replies must be found, with the same heights, as in
// the fixture itself. Writes report.md beside them. Skipped without the
// folder.
import { readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { wanted } from "../src/normalise";
import { assign, linesOf, type Hit } from "../src/match";
import { replay } from "./replay";

const dir = process.env.CONPTY_DIR;
const names = dir ? readdirSync(dir).filter((f) => f.endsWith(".jsonl")) : [];
const fixture = (name: string) => fileURLToPath(new URL(`./fixtures/${name}`, import.meta.url));

async function hits(file: string) {
  const { term, replies } = await replay(file);
  const lines = linesOf(term.buffer.active);
  const found = assign(lines, replies.map((r) => ({ id: r.id, w: wanted(r.text) })));
  const screen: string[] = [];
  for (let i = 0; i < lines.length; i++) screen.push(lines.text(i));
  return { replies, found, screen, buffer: term.buffer.active.type };
}

const show = (h: Hit | undefined) => (h ? `rows ${h.start}–${h.end} (${h.end - h.start + 1})` : "not found");

describe.skipIf(!dir)("through the platform's pseudo-terminal", () => {
  const report: string[] = [];
  for (const name of names) {
    it(`${name}: the replies have the same heights`, async () => {
      const want = await hits(fixture(name));
      const got = await hits(join(dir!, name));
      writeFileSync(join(dir!, name.replace(".jsonl", ".screen.txt")), got.screen.join("\n"));
      report.push(`### ${name}`, "", `Buffer: ${want.buffer} → ${got.buffer}`, "", "| Reply | Recorded | Through the pty |", "|---|---|---|");
      for (const r of want.replies) report.push(`| \`${r.id.slice(0, 8)}\` | ${show(want.found.get(r.id))} | ${show(got.found.get(r.id))} |`);
      report.push("");
      writeFileSync(join(dir!, "report.md"), report.join("\n") + "\n");
      for (const r of want.replies) {
        const a = want.found.get(r.id);
        const b = got.found.get(r.id);
        expect(b === undefined, `${r.id} found`).toBe(a === undefined);
        if (a && b) expect(b.end - b.start, `${r.id} height`).toBe(a.end - a.start);
      }
    }, 60_000);
  }
});
