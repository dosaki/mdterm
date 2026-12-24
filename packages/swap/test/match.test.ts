import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { alnum, wanted } from "../src/normalise";
import { START, assign, findHits, linesOf, type Lines } from "../src/match";
import { replay } from "./replay";

const fixture = (name: string) => fileURLToPath(new URL(`./fixtures/${name}.jsonl`, import.meta.url));

async function load(name: string, until?: number) {
  const { term, replies } = await replay(fixture(name), { until });
  const lines = linesOf(term.buffer.active);
  const ws = replies.map((r) => ({ id: r.id, text: r.text, w: wanted(r.text) }));
  return { term, lines, ws, hits: assign(lines, ws) };
}

function hitOf(hits: Map<string, { start: number; end: number }>, prefix: string) {
  for (const [id, hit] of hits) if (id.startsWith(prefix)) return hit;
  return undefined;
}

function synthetic(rows: string[], wrapped: number[] = []): Lines {
  return { length: rows.length, text: (i) => rows[i] ?? "", wrapped: (i) => wrapped.includes(i) };
}

describe("default mode", () => {
  it("finds every reply in default mode", async () => {
    const { lines, ws, hits } = await load("default-mode-tools");
    for (const prefix of ["eff47cb4", "92f0d2e3", "a27b6569", "c16cebf6"]) {
      const hit = hitOf(hits, prefix);
      expect(hit, prefix).toBeDefined();
      expect(lines.text(hit!.start)).toMatch(START);
      const w = ws.find((r) => r.id.startsWith(prefix))!.w;
      let last = hit!.end; // the last row with text: a table's border may follow it
      while (alnum(lines.text(last)) === "") last--;
      expect(alnum(lines.text(last)).endsWith(w.tail), prefix).toBe(true);
    }
  });

  it("heights match the spike", async () => {
    const { hits } = await load("default-mode-tools");
    const height = (prefix: string) => {
      const hit = hitOf(hits, prefix)!;
      return hit.end - hit.start + 1;
    };
    expect(height("eff47cb4")).toBe(22);
    expect(height("92f0d2e3")).toBe(48);
    expect(height("c16cebf6")).toBe(15);
    expect(height("a27b6569")).toBe(1);
  });

  it("before Claude's redraw, the list reply has the spike's height", async () => {
    const { hits } = await load("default-mode-tools", 20000);
    const hit = hitOf(hits, "92f0d2e3")!;
    expect(hit.end - hit.start + 1).toBe(41);
  });

  it("a tool line stays outside the reply before it", async () => {
    const { lines, hits } = await load("default-mode-tools");
    const hit = hitOf(hits, "a27b6569")!;
    const after = lines.text(hit.end + 1);
    expect(after.trim() === "" || START.test(after)).toBe(true);
    for (let i = hit.start; i <= hit.end; i++) expect(lines.text(i)).not.toContain("Listed");
  });

  it("never covers when the tail is missing", async () => {
    const { lines, ws } = await load("default-mode-tools");
    const text = ws.find((r) => r.id.startsWith("92f0d2e3"))!.text + " Zebras are secretly purple.";
    expect(findHits(lines, wanted(text))).toEqual([]);
    expect(assign(lines, [{ id: "zebras", w: wanted(text) }]).size).toBe(0);
  });
});

describe("full screen and resizes", () => {
  it("after a resize the replies are found at the new width", async () => {
    const { term, hits } = await load("fullscreen-then-default-resize", 113000);
    expect(term.cols).toBe(84);
    expect(hitOf(hits, "eff47cb4")).toBeDefined();
    expect(hitOf(hits, "92f0d2e3")).toBeDefined();
  });

  it("full screen: a reply whose first line is visible is found", async () => {
    const { term, hits } = await load("fullscreen-then-default-resize", 12000);
    expect(term.buffer.active.type).toBe("alternate");
    expect(hitOf(hits, "eff47cb4")).toBeDefined();
  });
});

describe("which rows a reply gets", () => {
  it("replies from other sessions are not found", async () => {
    const { hits } = await load("unrelated-replies");
    expect(hits.size).toBe(0);
  });

  it("duplicate replies claim different rows", () => {
    const lines = synthetic(["⏺ Done.", "", "> next", "", "⏺ Done."]);
    const hits = assign(lines, [
      { id: "a", w: wanted("Done.") },
      { id: "b", w: wanted("Done.") },
    ]);
    expect(hits.get("b")).toEqual({ start: 4, end: 4 });
    expect(hits.get("a")).toEqual({ start: 0, end: 0 });
  });

  it("a table's bottom border belongs to the reply", () => {
    const lines = synthetic([
      "⏺ Two fruits:",
      "  ┌───────┬────────┐",
      "  │ Apple │ Red    │",
      "  │ Lime  │ Green  │",
      "  └───────┴────────┘",
      "",
      "> next",
    ]);
    const w = wanted("Two fruits:\n\n| | |\n|-|-|\n| Apple | Red |\n| Lime | Green |");
    expect(assign(lines, [{ id: "r", w }]).get("r")).toEqual({ start: 0, end: 4 });
  });

  it("a ⏺ row inside a newer reply's block is never given to an older reply", () => {
    const lines = synthetic([
      "⏺ Done.",
      "",
      "⏺ Run this to finish:",
      "  echo start",
      "  ⏺ Done.",
      "  echo end",
      "  That prints both lines.",
    ]);
    const r = "Run this to finish:\n\n```\necho start\n⏺ Done.\necho end\n```\n\nThat prints both lines.";
    const hits = assign(lines, [
      { id: "a", w: wanted("Done.") },
      { id: "r", w: wanted(r) },
    ]);
    expect(hits.get("r")).toEqual({ start: 2, end: 6 });
    expect(hits.get("a")).toEqual({ start: 0, end: 0 });
  });

  it("an indented ⏺ row inside a block's content is not a start", () => {
    const inBlock = ["⏺ Run this to finish:", "  echo start", "  ⏺ Done.", "  echo end"];
    expect(findHits(synthetic(inBlock), wanted("Done."))).toEqual([]);
    expect(findHits(synthetic(["⏺ Done.", "", ...inBlock]), wanted("Done."))).toEqual([{ start: 0, end: 0 }]);
  });

  it("an older reply never takes rows inside a newer reply's hit", () => {
    // Row 1 is the wrapped rest of row 0, and starts with ⏺ at column 0.
    const lines = synthetic(["⏺ Say ok and then print a dot, like so:", "⏺ ok."], [1]);
    const hits = assign(lines, [
      { id: "a", w: wanted("ok.") },
      { id: "r", w: wanted("Say ok and then print a dot, like so: ⏺ ok.") },
    ]);
    expect(hits.get("r")).toEqual({ start: 0, end: 1 });
    expect(hits.has("a")).toBe(false);
  });

  it("a short reply matches only its own text exactly", () => {
    const longer = synthetic(["⏺ Done with the first step.", "  The second step is done."]);
    expect(findHits(longer, wanted("Done."))).toEqual([]);
    expect(findHits(synthetic(["⏺ Done."]), wanted("Done."))).toEqual([{ start: 0, end: 0 }]);
  });

  it("the last copy wins", () => {
    const lines = synthetic([
      "⏺ The build passed and the release",
      "  notes are up to date.",
      "",
      "> ctrl+o",
      "",
      "⏺ The build passed and the release",
      "  notes are up to date.",
    ]);
    const w = wanted("The build passed and the release notes are up to date.");
    expect(assign(lines, [{ id: "r", w }]).get("r")).toEqual({ start: 5, end: 6 });
  });

  it("a look-alike long reply, the same but in the middle, gets no rows", () => {
    // Two reports from one template: the same opening and closing, a different middle.
    const yesterday = [
      "## PR review watch",
      "",
      "I checked the open pull requests that ask for your review.",
      "",
      "- questlog-api#16 is ready to approve: the tests pass and the change is small.",
      "- coral-boards#412 needs changes: the migration drops a column that the export still reads.",
      "",
      "Nothing else needs you right now. I will check again in an hour.",
    ].join("\n");
    const today = [
      "## PR review watch",
      "",
      "I checked the open pull requests that ask for your review.",
      "",
      "- hermes#7 has a security problem: the token is logged in plain text. Do not approve it.",
      "- bullseye#88 conflicts with main and must be rebased before anyone reviews it.",
      "",
      "Nothing else needs you right now. I will check again in an hour.",
    ].join("\n");
    const lines = synthetic([
      "> /pr-review-watch",
      "",
      "⏺ PR review watch",
      "",
      "  I checked the open pull requests that ask for your review.",
      "",
      "  - hermes#7 has a security problem: the token is logged in plain text. Do not approve it.",
      "  - bullseye#88 conflicts with main and must be rebased before anyone reviews it.",
      "",
      "  Nothing else needs you right now. I will check again in an hour.",
      "",
      "> ",
    ]);
    expect(findHits(lines, wanted(yesterday))).toEqual([]);
    expect(findHits(lines, wanted(today))).toEqual([{ start: 2, end: 9 }]);
  });
});
