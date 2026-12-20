// Throwaway spike: a terminal (xterm.js + node-pty) that swaps Claude Code's
// printed replies for rendered Markdown read from the session's transcript.
const http = require("http");
const fs = require("fs");
const path = require("path");
const os = require("os");
const pty = require("node-pty");
const { WebSocketServer } = require("ws");

const PORT = Number(process.env.PORT || 8790);
const HERE = __dirname;
const PROJECTS = path.join(os.homedir(), ".claude", "projects");
const START = Date.now();
const stamp = new Date().toISOString().replace(/[:.]/g, "-");
const recPath = path.join(HERE, `rec-${stamp}.jsonl`);
const logPath = path.join(HERE, "spike.log");
const rec = fs.createWriteStream(recPath, { flags: "a" });
const log = (...a) => fs.appendFileSync(logPath, `${new Date().toISOString().slice(11, 23)} ${a.join(" ")}\n`);
const record = (o) => rec.write(JSON.stringify({ t: Date.now() - START, ...o }) + "\n");

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".gif": "image/gif", ".webp": "image/webp" };

const server = http.createServer((req, res) => {
  // Only this machine's own page: a site reaching us through DNS rebinding sends its own Host.
  if (req.headers.host !== `127.0.0.1:${PORT}` && req.headers.host !== `localhost:${PORT}`) return res.writeHead(403).end();
  const url = new URL(req.url, "http://x");
  if (url.pathname === "/img") {
    const p = url.searchParams.get("path") || "";
    const ext = path.extname(p).toLowerCase();
    if (!path.isAbsolute(p) || !TYPES[ext] || ext === ".html" || ext === ".js" || ext === ".css") return res.writeHead(404).end();
    return fs.readFile(p, (e, b) => (e ? res.writeHead(404).end() : res.writeHead(200, { "content-type": TYPES[ext] }).end(b)));
  }
  let f = url.pathname === "/" ? "/index.html" : url.pathname;
  if (f.startsWith("/nm/")) f = "/node_modules/" + f.slice(4);
  const full = path.join(HERE, path.normalize(f));
  if (!full.startsWith(HERE)) return res.writeHead(403).end();
  fs.readFile(full, (e, b) => (e ? res.writeHead(404).end() : res.writeHead(200, { "content-type": TYPES[path.extname(full)] || "application/octet-stream" }).end(b)));
});

// Every assistant text block written to any transcript after the spike started.
function readTranscript(file, send, offsets, seen) {
  let st;
  try { st = fs.statSync(file); } catch { return; }
  if (st.mtimeMs < START - 1000) return;
  const from = offsets.get(file) ?? 0;
  if (st.size <= from) return;
  const fd = fs.openSync(file, "r");
  const buf = Buffer.alloc(st.size - from);
  fs.readSync(fd, buf, 0, buf.length, from);
  fs.closeSync(fd);
  const text = buf.toString("utf8");
  const last = text.lastIndexOf("\n");
  if (last < 0) return;
  offsets.set(file, from + Buffer.byteLength(text.slice(0, last + 1)));
  for (const line of text.slice(0, last + 1).split("\n")) {
    if (!line.trim()) continue;
    let j;
    try { j = JSON.parse(line); } catch { continue; }
    if (j.type !== "assistant" || !j.message || !Array.isArray(j.message.content)) continue;
    if (Date.parse(j.timestamp || 0) < START && !process.env.SPIKE_ONLY) continue;
    j.message.content.forEach((c, i) => {
      if (c.type !== "text" || !c.text || !c.text.trim()) return;
      const id = `${j.uuid}:${i}`;
      if (seen.has(id)) return;
      if (process.env.SPIKE_ONLY && !(j.cwd || "").includes(process.env.SPIKE_ONLY)) return;
      seen.add(id);
      const reply = { type: "reply", id, text: c.text, cwd: j.cwd || "", session: j.sessionId || "" };
      log("reply", id, JSON.stringify(c.text.slice(0, 60)));
      record(reply);
      send(reply);
    });
  }
}

// Only this page may open a shell: refuse other origins (another site in the browser).
// The spike may start inside a Claude Code session: drop its markers, as Maya's Native terminals do,
// or the Claude started here thinks it is a child session and keeps no transcript.
function cleanEnv() {
  const env = { ...process.env };
  for (const k of Object.keys(env)) if (k === "CLAUDECODE" || k === "CLAUDE_PID" || k === "CLAUDE_EFFORT" || k.startsWith("CLAUDE_CODE_")) delete env[k];
  return env;
}
const wss = new WebSocketServer({ server, verifyClient: ({ origin }) => origin === `http://127.0.0.1:${PORT}` || origin === `http://localhost:${PORT}` });
wss.on("connection", (ws) => {
  const send = (o) => ws.readyState === 1 && ws.send(JSON.stringify(o));
  const shell = process.env.SHELL || "/bin/zsh";
  const term = pty.spawn(shell, ["-l"], { name: "xterm-256color", cols: 100, rows: 30, cwd: process.env.SPIKE_CWD || os.homedir(), env: { ...cleanEnv(), TERM: "xterm-256color", COLORTERM: "truecolor" } });
  log("shell started", shell, "pid", term.pid);
  term.onData((d) => { record({ type: "out", d }); send({ type: "out", d }); });
  term.onExit(() => { log("shell exited"); ws.close(); });
  ws.on("message", (m) => {
    let o;
    try { o = JSON.parse(m); } catch { return; }
    if (o.type === "in") term.write(o.d);
    else if (o.type === "resize") { record(o); term.resize(o.cols, o.rows); log("resize", o.cols, o.rows); }
    else if (o.type === "log") log("page:", o.msg);
  });
  ws.on("close", () => { try { term.kill(); } catch {} });

  // Follow transcripts: watch the folder, and poll as a backstop.
  const offsets = new Map();
  const seen = new Set();
  const scan = () => {
    let dirs = [];
    try { dirs = fs.readdirSync(PROJECTS); } catch { return; }
    for (const d of dirs) {
      const dir = path.join(PROJECTS, d);
      let files = [];
      try { files = fs.readdirSync(dir).filter((f) => f.endsWith(".jsonl")); } catch { continue; }
      for (const f of files) readTranscript(path.join(dir, f), send, offsets, seen);
    }
  };
  const timer = setInterval(scan, 500);
  ws.on("close", () => clearInterval(timer));
});

server.listen(PORT, "127.0.0.1", () => {
  log("listening", PORT, "recording", recPath);
  console.log(`http://127.0.0.1:${PORT}  (recording ${recPath})`);
});
