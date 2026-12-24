// For the Windows check: writes a spike recording's output to this terminal, as
// Claude (a Node program) would, keeping its pauses up to 100 ms. At each
// resize after the first it asks conpty_replay for one, through
// <sync>/resize-<n>, and waits for <sync>/ack-<n>.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [file, sync] = process.argv.slice(2);
const events = readFileSync(file, "utf8")
  .split("\n")
  .filter((l) => l.trim() !== "")
  .map((l) => JSON.parse(l))
  .filter((e) => e.type !== "reply");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const write = (d) => new Promise((r) => process.stdout.write(d, r));

let last = events[0]?.t ?? 0;
let asked = 0;
for (const [i, e] of events.entries()) {
  await sleep(Math.min(Math.max(e.t - last, 0), 100));
  last = e.t;
  if (e.type === "out") await write(e.d);
  else if (e.type === "resize" && i > 0) {
    writeFileSync(join(sync, `resize-${asked}`), `${e.cols} ${e.rows}`);
    while (!existsSync(join(sync, `ack-${asked}`))) await sleep(20);
    asked++;
    // Claude redraws after it sees the new size.
    await sleep(100);
  }
}
await sleep(500);
