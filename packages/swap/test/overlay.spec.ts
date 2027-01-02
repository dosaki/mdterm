import { expect, test, type Page } from "@playwright/test";

// The page (test/page) replays default-mode-tools.jsonl into a real xterm
// with `attach` on it and exposes `window.t`; see test/page/main.ts.

async function load(page: Page): Promise<void> {
  await page.goto("/");
  await page.waitForFunction(() => window.t?.ready);
  // Every reply of the recording is found once the re-check has run.
  await page.waitForFunction(() => window.t.blocks().length === 4);
}

/** Waits for xterm to render, and the covers to follow it. */
async function frames(page: Page): Promise<void> {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}

/** How far each block is from where its reply's rows are, in px (top and height). */
async function offsets(page: Page) {
  return page.evaluate(() => {
    const { term, blocks, hit, rowH } = window.t;
    const y = term.buffer.active.viewportY;
    return blocks().map((b) => {
      const h = hit(b.dataset.id!);
      if (!h) return { id: b.dataset.id, top: Infinity, height: Infinity };
      return {
        id: b.dataset.id,
        top: Math.abs(parseFloat(b.style.top) - (h.start - y) * rowH()),
        height: Math.abs(parseFloat(b.style.height) - (h.end - h.start + 1) * rowH()),
      };
    });
  });
}

const viewportY = (page: Page) => page.evaluate(() => window.t.term.buffer.active.viewportY);

/** Scrolls the terminal so the reply whose id starts with `prefix` is at the top. */
async function showReply(page: Page, prefix: string): Promise<void> {
  await page.evaluate((prefix) => {
    const b = window.t.blocks().find((b) => b.dataset.id!.startsWith(prefix))!;
    window.t.term.scrollToLine(window.t.hit(b.dataset.id!)!.start);
  }, prefix);
  await frames(page);
}

/** The middle of the part of the first block matching `selector` that is on screen, in page coordinates. */
async function middleOf(page: Page, selector: string) {
  const box = await page.locator(selector).first().boundingBox();
  const screen = await page.locator(".xterm-screen").boundingBox();
  expect(box, selector).not.toBeNull();
  const top = Math.max(box!.y, screen!.y);
  const bottom = Math.min(box!.y + box!.height, screen!.y + screen!.height);
  expect(bottom, `${selector} on screen`).toBeGreaterThan(top);
  return { x: box!.x + box!.width / 2, y: (top + bottom) / 2 };
}

test("covers sit on their rows", async ({ page }) => {
  await load(page);
  await frames(page);
  // For a look: the replies rendered over Claude's rows, the tool lines between them left alone.
  await page.screenshot({ path: "test-results/overlay.png" });
  for (const o of await offsets(page)) {
    expect(o.top, o.id).toBeLessThanOrEqual(1);
    expect(o.height, o.id).toBeLessThanOrEqual(1);
  }
});

test("covers follow a scroll", async ({ page }) => {
  await load(page);
  const before = await viewportY(page);
  await page.evaluate(() => window.t.term.scrollLines(-10));
  await frames(page);
  expect(await viewportY(page)).toBe(before - 10);
  for (const o of await offsets(page)) expect(o.top, o.id).toBeLessThanOrEqual(1);
});

test("the wheel over a short block scrolls the terminal", async ({ page }) => {
  await load(page);
  const at = await middleOf(page, ".swap-block:not(.swap-over):visible");
  const before = await viewportY(page);
  await page.mouse.move(at.x, at.y);
  await page.mouse.wheel(0, -120);
  await expect.poll(() => viewportY(page)).toBeLessThan(before);
});

test("the wheel over an overflowing block scrolls the block first", async ({ page }) => {
  await load(page);
  await showReply(page, "eff47cb4");
  // Its image, taller than its rows, makes it overflow once it has loaded.
  await page.waitForSelector(".swap-block.swap-over");
  const before = await viewportY(page);
  const at = await middleOf(page, ".swap-block.swap-over:visible");
  await page.mouse.move(at.x, at.y);
  await page.mouse.wheel(0, 120);
  const scrollTop = () => page.evaluate(() => document.querySelector(".swap-over .swap-body")!.scrollTop);
  await expect.poll(scrollTop).toBeGreaterThan(0);
  expect(await viewportY(page)).toBe(before);
});

test("inline code keeps each line on a terminal row", async ({ page }) => {
  await load(page);
  const rows = await page.evaluate(() => {
    window.t.render("Some `inline code` and `more code` in a line.\n\n| `a` | b |\n|---|---|\n| `c` | d |");
    const md = document.body.lastElementChild as HTMLElement;
    const block = document.createElement("div");
    block.className = "swap-block";
    const body = document.createElement("div");
    body.className = "swap-body";
    body.append(md);
    block.append(body);
    document.querySelector(".swap-layer")!.append(block);
    const p = md.querySelector("p")!.getBoundingClientRect().height;
    const tr = [...md.querySelectorAll("tr")].map((r) => r.getBoundingClientRect().height);
    return { p: p / window.t.rowH(), tr: tr.map((h) => h / window.t.rowH()) };
  });
  expect(rows.p).toBeCloseTo(1, 2);
  // A table row is a row and its border.
  for (const r of rows.tr) expect(r).toBeLessThan(1.1);
});

test("a reply a little taller than its rows shrinks to fit them, with no scroll", async ({ page }) => {
  await load(page);
  await showReply(page, "a27b6569");
  const fit = await page.evaluate(() => {
    const style = document.createElement("style");
    style.textContent = '.swap-block[data-id^="a27b6569"] .swap-md > p { padding-bottom: 3px; }';
    document.head.append(style);
    const block = document.querySelector<HTMLElement>('.swap-block[data-id^="a27b6569"]')!;
    const body = block.querySelector<HTMLElement>(".swap-body")!;
    body.dispatchEvent(new Event("load"));
    return {
      over: block.classList.contains("swap-over"),
      spill: body.scrollHeight - body.clientHeight,
      zoom: parseFloat((body.firstElementChild as HTMLElement).style.zoom || "1"),
    };
  });
  expect(fit.over).toBe(false);
  expect(fit.spill).toBeLessThanOrEqual(1);
  expect(fit.zoom).toBeLessThan(1);
});

test("an overflowing block's fade goes once it is scrolled to its end", async ({ page }) => {
  await load(page);
  await showReply(page, "eff47cb4");
  await page.waitForSelector(".swap-block.swap-over");
  const ended = () => page.evaluate(() => document.querySelector(".swap-over")!.classList.contains("swap-end"));
  expect(await ended()).toBe(false);
  await page.evaluate(() => {
    const body = document.querySelector<HTMLElement>(".swap-over .swap-body")!;
    body.scrollTop = body.scrollHeight;
  });
  await expect.poll(ended).toBe(true);
  await page.evaluate(() => (document.querySelector<HTMLElement>(".swap-over .swap-body")!.scrollTop = 0));
  await expect.poll(ended).toBe(false);
});

test("expand and Esc", async ({ page }) => {
  await load(page);
  await showReply(page, "eff47cb4");
  // Its image, taller than its rows, makes it overflow once it has loaded.
  await page.waitForSelector(".swap-block.swap-over");
  await page.locator(".swap-over .swap-expand").click();
  await expect(page.locator(".swap-pop")).toBeVisible();
  await expect(page.locator(".swap-pop")).toContainText("Fruit colour check");
  await page.keyboard.press("Escape");
  await expect(page.locator(".swap-pop")).toHaveCount(0);
});

/** Selects text in the first paragraph of a cover by dragging, as a person would. */
async function selectInCover(page: Page): Promise<string> {
  const box = (await page.locator(".swap-block p").first().boundingBox())!;
  await page.mouse.move(box.x + 2, box.y + 5);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + 5, { steps: 5 });
  await page.mouse.up();
  const selected = await page.evaluate(() => window.getSelection()!.toString());
  expect(selected).not.toBe("");
  return selected;
}

/** Records what the terminal sends to the program from now on. */
async function recordInput(page: Page): Promise<() => Promise<string>> {
  await page.evaluate(() => {
    window.t.sent = "";
    window.t.term.onData((d) => (window.t.sent += d));
  });
  return () => page.evaluate(() => window.t.sent ?? "");
}

test("the first key after selecting text in a cover goes to the program", async ({ page }) => {
  await load(page);
  const sent = await recordInput(page);
  // Each key once, then a plain letter: the key is neither lost nor sent twice.
  const keys: [string, string][] = [
    ["a", "a"],
    ["Shift+A", "A"],
    ["Space", " "],
    ["Enter", "\r"],
    ["Escape", "\x1b"],
    ["Tab", "\t"],
    ["ArrowUp", "\x1b[A"],
    ["Control+c", "\x03"],
  ];
  for (const [press, bytes] of keys) {
    await selectInCover(page);
    await page.evaluate(() => (window.t.sent = ""));
    await page.keyboard.press(press);
    await page.keyboard.type("z");
    expect(await sent(), press).toBe(`${bytes}z`);
  }
});

test("an app shortcut after selecting text in a cover keeps the selection", async ({ page }) => {
  await load(page);
  const sent = await recordInput(page);
  const selected = await selectInCover(page);
  // The test page's Copy is Ctrl+Shift+C, as off macOS.
  await page.keyboard.press("Control+Shift+C");
  expect(await page.evaluate(() => window.t.copied)).toBe(selected);
  expect(await page.evaluate(() => window.getSelection()!.toString())).toBe(selected);
  await page.keyboard.press("Meta+a");
  expect(await sent()).toBe("");
});

test("keys with a pop-over open never reach the program", async ({ page }) => {
  await load(page);
  await showReply(page, "eff47cb4");
  await page.waitForSelector(".swap-block.swap-over");
  const sent = await recordInput(page);
  await page.locator(".swap-over .swap-expand").click();
  const box = (await page.locator(".swap-pop p").first().boundingBox())!;
  await page.mouse.move(box.x + 2, box.y + 5);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + 5, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.press("a");
  await page.keyboard.press("Escape");
  await expect(page.locator(".swap-pop")).toHaveCount(0);
  expect(await sent()).toBe("");
});

test("raw view hides covers", async ({ page }) => {
  await load(page);
  const visible = () => page.evaluate(() => window.t.blocks().filter((b) => b.getClientRects().length > 0).length);
  expect(await visible()).toBeGreaterThan(0);
  await page.evaluate(() => window.t.swap.setRaw(true));
  expect(await visible()).toBe(0);
  await page.evaluate(() => window.t.swap.setRaw(false));
  expect(await visible()).toBeGreaterThan(0);
});

test("covers vanish when the screen is cleared", async ({ page }) => {
  await load(page);
  await page.evaluate(() => new Promise<void>((done) => window.t.term.write("\x1b[H\x1b[2J\x1b[3J", done)));
  await page.waitForTimeout(200);
  expect(await page.evaluate(() => window.t.blocks().length)).toBe(0);
});

test("a reply's raw HTML starts no web request", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).hostname === "e.x") asked.push(r.url());
  });
  await page.route("https://e.x/**", (route) => route.fulfill({ status: 204 }));
  await load(page);
  await page.evaluate(() =>
    window.t.render(
      [
        '<img src="https://e.x/img.png" srcset="https://e.x/img2.png 2x">',
        '<picture><source srcset="https://e.x/source.png"><img src="https://e.x/picture.png"></picture>',
        '<video poster="https://e.x/poster.png" src="https://e.x/video.mp4"></video>',
        '<p style="background:url(https://e.x/style.png)">styled</p>',
        "![w](https://e.x/markdown.png)",
      ].join("\n\n"),
    ),
  );
  await page.waitForTimeout(500);
  expect(asked).toEqual([]);
  await expect(page.locator("body > .swap-md .swap-load-img")).toHaveCount(3);
});

test("a newer reply takes its rows from an older reply's cover", async ({ page }) => {
  await load(page);
  await page.evaluate(() => new Promise<void>((done) => window.t.term.write("\x1b[H\x1b[2J\x1b[3J", done)));
  const text = "The build passed and the release notes are up to date, so the branch is ready.";
  await page.evaluate(
    () =>
      new Promise<void>((done) =>
        window.t.term.write("⏺ The build passed and the release notes are up to\r\n  date, so the branch is ready.\r\n\r\n> ", done),
      ),
  );
  const ids = () => page.evaluate(() => window.t.blocks().map((b) => b.dataset.id));
  await page.evaluate((text) => window.t.swap.addReply({ id: "older", text, cwd: "/", agent: "claude" }), text);
  await expect.poll(ids).toEqual(["older"]);
  // The same text again, as a newer reply: it wins the rows, as the matcher gives them.
  await page.evaluate((text) => window.t.swap.addReply({ id: "newer", text, cwd: "/", agent: "claude" }), text);
  await expect.poll(ids).toEqual(["newer"]);
});
