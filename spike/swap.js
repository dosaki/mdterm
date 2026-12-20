// Finds each reply Claude Code printed and lays the rendered Markdown over it.
// A reply on screen: a line starting with ⏺ (or ●), then lines indented by two
// spaces or blank, until the next line that starts at the left edge.
window.Swap = (() => {
  const alnum = (s) => (s.match(/[\p{L}\p{N}]+/gu) || []).join("").toLowerCase();
  const KEY = 40;

  function attach(term, { log, status }) {
    const replies = new Map(); // id -> { id, text, cwd, key, deco, sig, start, height }
    const buf = () => term.buffer.active;
    const lineText = (i) => { const l = buf().getLine(i); return l ? l.translateToString(true) : ""; };

    function extent(i) {
      const len = buf().length;
      let end = i;
      for (let j = i + 1; j < len; j++) {
        const t = lineText(j);
        if (t.trim() === "") continue;
        // A row the terminal wrapped (text wider than the window) carries on the line above.
        if (!t.startsWith("  ") && !buf().getLine(j).isWrapped) break;
        end = j;
      }
      return end;
    }
    const sigOf = (start, end) => { let s = ""; for (let i = start; i <= end; i++) s += lineText(i); return alnum(s); };

    function findAll(r) {
      const hits = [];
      const len = buf().length;
      for (let i = 0; i < len; i++) {
        const t = lineText(i);
        const m = /^\s{0,2}[⏺●]\s?/.exec(t);
        if (!m) continue;
        let joined = t.slice(m[0].length);
        const last = extent(i);
        for (let j = i + 1; j <= last && alnum(joined).length < r.key.length; j++) joined += lineText(j);
        if (alnum(joined).startsWith(r.key)) hits.push(i);
      }
      return hits;
    }

    function render(r, el) {
      if (el.dataset.done === r.id) return;
      el.dataset.done = r.id;
      el.innerHTML = "";
      const box = document.createElement("div");
      box.className = "md";
      box.innerHTML = DOMPurify.sanitize(marked.parse(r.text));
      box.querySelectorAll("img").forEach((img) => {
        const src = img.getAttribute("src") || "";
        if (/^https?:/i.test(src)) return;
        let p = decodeURI(src.replace(/^file:\/\//, ""));
        if (!p.startsWith("/")) p = (r.cwd || "") + "/" + p;
        img.src = "/img?path=" + encodeURIComponent(p);
        img.addEventListener("load", () => measure(r, box));
      });
      el.append(box);
      requestAnimationFrame(() => measure(r, box));
    }
    function measure(r, box) {
      const over = box.scrollHeight - box.clientHeight;
      box.classList.toggle("over", over > 2);
      const was = r.over;
      r.over = over > 2 ? over : 0;
      if (was !== r.over) log(`${r.id.slice(0, 8)} ${r.over ? `needs ${over}px more than Claude's ${r.height} rows` : `fits in Claude's ${r.height} rows`}`);
    }

    // Our own layer over the screen, placed by row: xterm hides its decorations
    // while a program (full-screen Claude) uses the alternate screen.
    let layer = null;
    function ensureLayer() {
      if (layer && layer.isConnected) return layer;
      const screen = term.element.querySelector(".xterm-screen");
      layer = document.createElement("div");
      Object.assign(layer.style, { position: "absolute", inset: "0", overflow: "hidden", pointerEvents: "none", zIndex: 5 });
      screen.append(layer);
      return layer;
    }
    const cellH = () => term.element.querySelector(".xterm-screen").clientHeight / term.rows;
    function position(r) {
      if (!r.el || !r.marker) return;
      const h = cellH();
      const top = (r.marker.line - buf().viewportY) * h;
      r.el.style.top = top + "px";
      r.el.style.height = r.height * h + "px";
      r.el.style.display = top + r.height * h <= 0 || top >= term.rows * h ? "none" : "";
    }
    function place(r, start, end) {
      const b = buf();
      const marker = term.registerMarker(start - (b.baseY + b.cursorY));
      if (!marker) { log(`no marker for ${r.id.slice(0, 8)} at ${start}`); return; }
      const height = end - start + 1;
      const el = document.createElement("div");
      Object.assign(el.style, { position: "absolute", left: "0", right: "0", pointerEvents: "auto" });
      ensureLayer().append(el);
      r.el = el; r.deco = { dispose: () => el.remove() }; r.marker = marker; r.sig = sigOf(start, end); r.height = height; r.cols = term.cols;
      render(r, el);
      position(r);
      marker.onDispose(() => { if (r.marker === marker) { log(`${r.id.slice(0, 8)} marker gone (screen cleared or trimmed)`); drop(r); schedule(); } });
      log(`placed ${r.id.slice(0, 8)} at line ${start} (${b.type} screen), ${height} rows`);
    }
    function drop(r) {
      const d = r.deco, m = r.marker;
      r.deco = null; r.marker = null; r.el = null;
      try { d && d.dispose(); } catch {}
      try { m && !m.isDisposed && m.dispose(); } catch {}
    }
    const reposition = () => { for (const r of replies.values()) position(r); };
    term.onRender(reposition);
    term.onScroll(reposition);

    let placed = 0;
    function scan() {
      let shown = 0, waiting = 0;
      for (const r of replies.values()) {
        if (r.deco) {
          const start = r.marker.line;
          const end = extent(start);
          if (start < 0 || r.cols !== term.cols || sigOf(start, end) !== r.sig) {
            log(`${r.id.slice(0, 8)} text under it changed (${r.cols !== term.cols ? "width" : "content"}), finding it again`);
            drop(r);
          } else { shown++; continue; }
        }
        const hits = findAll(r);
        if (!hits.length) { waiting++; continue; }
        if (hits.length > 1) log(`${r.id.slice(0, 8)} found ${hits.length} times; using the last`);
        const start = hits[hits.length - 1];
        place(r, start, extent(start));
        if (r.deco) { shown++; placed++; } else waiting++;
      }
      status(`${shown} replies rendered, ${waiting} not found on screen`);
    }
    let timer = 0;
    function schedule() { clearTimeout(timer); timer = setTimeout(scan, 120); }
    term.onWriteParsed(schedule);
    term.onResize(schedule);

    return {
      addReply(o) {
        if (replies.has(o.id)) return;
        replies.set(o.id, { ...o, key: alnum(o.text).slice(0, KEY), deco: null });
        schedule();
      },
      scan,
      replies,
    };
  }
  return { attach };
})();
