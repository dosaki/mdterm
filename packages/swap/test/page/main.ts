// The page Playwright drives: replays a recording into a real xterm with
// `attach` on it, as the app would feed it, and exposes the pieces as `window.t`.
import "@xterm/xterm/css/xterm.css";
import "../../src/styles.css";
import { Terminal } from "@xterm/xterm";
import { attach, renderMarkdown, type Reply } from "../../src/index";
import { assign, linesOf } from "../../src/match";
import { wanted } from "../../src/normalise";
import recording from "../fixtures/default-mode-tools.jsonl?raw";

type Event =
  | { type: "out"; d: string }
  | { type: "resize"; cols: number; rows: number }
  | { type: "reply"; id: string; text: string; cwd: string };

// A local image taller than any block, so the reply that shows it overflows.
const TALL_IMAGE =
  "data:image/svg+xml," +
  encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="240" height="900"><rect width="240" height="900" fill="#5865f2"/></svg>');

const events = recording
  .split("\n")
  .filter((l) => l.trim() !== "")
  .map((l) => JSON.parse(l) as Event);
const size = events.find((e) => e.type === "resize");

const term = new Terminal({
  allowProposedApi: true,
  scrollback: 10000,
  fontFamily: "Menlo, monospace",
  fontSize: 13,
  theme: { background: "#16181d", foreground: "#d8dee9" },
  ...(size?.type === "resize" ? { cols: size.cols, rows: size.rows } : {}),
});
term.open(document.getElementById("term")!);

const replies: Reply[] = [];
const swap = attach(term, {
  imageUrl: (src) => (src.startsWith("/") ? TALL_IMAGE : null),
  // Copy, as the app binds it off macOS.
  appKey: (ev) => {
    if (!(ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === "c")) return false;
    window.t.copied = window.getSelection()?.toString() ?? "";
    return true;
  },
});

async function replay(): Promise<void> {
  for (const e of events) {
    if (e.type === "out") await new Promise<void>((done) => term.write(e.d, done));
    else if (e.type === "resize") term.resize(e.cols, e.rows);
    else if (!replies.some((r) => r.id === e.id)) {
      const r: Reply = { id: e.id, text: e.text, cwd: e.cwd, agent: "claude" };
      replies.push(r);
      swap.addReply(r);
    }
  }
}

declare global {
  interface Window {
    t: {
      term: Terminal;
      swap: typeof swap;
      ready: boolean;
      blocks(): HTMLElement[];
      /** The rows of the reply `id`, found by the matcher itself rather than read from the overlay. */
      hit(id: string): { start: number; end: number } | undefined;
      rowH(): number;
      /** Renders `text` into the page, as a cover would, with every local image shown as its alt text. */
      render(text: string): void;
      /** What the page's Copy shortcut copied. */
      copied?: string;
      /** What the terminal sent to the program, while a test records it. */
      sent?: string;
    };
  }
}

window.t = {
  term,
  swap,
  ready: false,
  blocks: () => [...document.querySelectorAll<HTMLElement>(".swap-block")],
  hit: (id) =>
    assign(
      linesOf(term.buffer.active),
      replies.map((r) => ({ id: r.id, w: wanted(r.text) })),
    ).get(id),
  rowH: () => term.element!.querySelector<HTMLElement>(".xterm-screen")!.clientHeight / term.rows,
  render: (text) => document.body.append(renderMarkdown(text, { id: "probe", text, cwd: "/", agent: "claude" }, () => null)),
};
void replay().then(() => (window.t.ready = true));
