// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import type { Reply, SwapOptions } from "../src/index";
import { renderMarkdown } from "../src/render";

const reply: Reply = { id: "r1:0", text: "", cwd: "/work", agent: "claude" };

describe("renderMarkdown", () => {
  it("sanitises", () => {
    const el = renderMarkdown("<img src=x onerror=alert(1)>\n\n<script>alert(2)</script>\n\nhello", reply, () => null);
    expect(el.querySelector("[onerror]")).toBeNull();
    expect(el.innerHTML).not.toContain("onerror");
    expect(el.querySelector("script")).toBeNull();
  });

  it("asks the app for local images", () => {
    const imageUrl = vi.fn(() => "mdimg://localhost/work/shot.png");
    const el = renderMarkdown("![a](shot.png)", reply, imageUrl);
    expect(imageUrl).toHaveBeenCalledWith("shot.png", reply);
    expect(el.querySelector("img")?.getAttribute("src")).toBe("mdimg://localhost/work/shot.png");
  });

  it("asks the app for images on a Windows drive", () => {
    for (const src of ["C:\\shots\\a.png", "c:/shots/a.png", "file:///C:/shots/a.png"]) {
      const imageUrl = vi.fn(() => "mdimg://localhost/x");
      renderMarkdown(`![a](${src})`, reply, imageUrl);
      expect(imageUrl, src).toHaveBeenCalledWith(src, reply);
    }
    const imageUrl = vi.fn(() => "nope");
    renderMarkdown("![a](c:x.png)", reply, imageUrl);
    expect(imageUrl, "a drive with no root").not.toHaveBeenCalled();
  });

  it("null keeps the alt text", () => {
    const el = renderMarkdown("![a](shot.png)", reply, () => null);
    expect(el.querySelector("img")).toBeNull();
    expect(el.textContent).toContain("a");
  });

  it("web images wait for a click", () => {
    const imageUrl = vi.fn(() => "nope");
    const el = renderMarkdown("![w](https://e.x/p.png)", reply, imageUrl);
    expect(imageUrl).not.toHaveBeenCalled();
    expect(el.querySelector("img")).toBeNull();
    const button = el.querySelector<HTMLButtonElement>("button.swap-load-img");
    expect(button?.textContent).toBe("Load image");
    button!.click();
    expect(el.querySelector("button.swap-load-img")).toBeNull();
    expect(el.querySelector('img[src="https://e.x/p.png"]')).not.toBeNull();
  });

  it("loading an image inside a link does not follow the link", () => {
    const el = renderMarkdown("[![w](https://e.x/p.png)](https://e.x/page)", reply, () => null);
    const a = el.querySelector("a")!;
    let followed = true;
    a.addEventListener("click", (e) => (followed = !e.defaultPrevented));
    el.querySelector<HTMLButtonElement>("button.swap-load-img")!.click();
    expect(followed).toBe(false);
    expect(a.querySelector('img[src="https://e.x/p.png"]')).not.toBeNull();
  });

  it("highlights code", () => {
    const el = renderMarkdown("```ts\nconst x: number = 1;\n```", reply, () => null);
    expect(el.querySelector("pre code .hljs-keyword")).not.toBeNull();
  });

  it("raw web images wait for a click too", () => {
    const imageUrl = vi.fn(() => "nope");
    const el = renderMarkdown('<img src="https://e.x/p.png" srcset="https://e.x/2.png 2x">', reply, imageUrl);
    expect(imageUrl).not.toHaveBeenCalled();
    expect(el.querySelector("button.swap-load-img")).not.toBeNull();
    expect(liveUrls(el)).toEqual([]);
  });

  it("nothing else loads from the web", () => {
    const el = renderMarkdown(
      [
        '<picture><source srcset="https://e.x/s.png"><img src="https://e.x/p.png"></picture>',
        '<video poster="https://e.x/v.png" src="https://e.x/v.mp4"></video>',
        '<audio src="https://e.x/a.mp3"></audio>',
        '<input type="image" src="https://e.x/i.png">',
        '<table background="https://e.x/t.png"><tr><td>t</td></tr></table>',
        '<p style="background:url(https://e.x/b.png)">styled</p>',
      ].join("\n\n"),
      reply,
      () => null,
    );
    expect(liveUrls(el)).toEqual([]);
    expect(el.querySelector("[style]")).toBeNull();
    expect(el.querySelector("picture, source, video, audio, input")).toBeNull();
  });

  it("reply HTML stays inside its block", () => {
    const el = renderMarkdown(
      '<style>body{display:none}</style>\n\n<form action="https://e.x/f"><button>go</button><textarea></textarea><select></select></form>\n\n<div style="position:fixed;inset:0">over</div>',
      reply,
      () => null,
    );
    expect(el.querySelector("style, form, button, textarea, select, [style]")).toBeNull();
  });

  it("http and protocol-relative images wait for a click", () => {
    for (const src of ["http://e.x/p.png", "//e.x/p.png"]) {
      const imageUrl = vi.fn(() => "nope");
      const el = renderMarkdown(`![a](${src})`, reply, imageUrl);
      expect(imageUrl, src).not.toHaveBeenCalled();
      expect(el.querySelector("img"), src).toBeNull();
      el.querySelector<HTMLButtonElement>("button.swap-load-img")!.click();
      expect(el.querySelector("img")?.getAttribute("src"), src).toMatch(/^https?:\/\/e\.x\/p\.png$/);
    }
  });

  it("other schemes keep the alt text", () => {
    const imageUrl = vi.fn(() => "nope");
    const el = renderMarkdown("![a](data:image/png;base64,AAAA)", reply, imageUrl);
    expect(imageUrl).not.toHaveBeenCalled();
    expect(el.querySelector("img, button")).toBeNull();
    expect(el.querySelector(".swap-alt")?.textContent).toBe("a");
  });

  it("file URLs and absolute paths go to the app", () => {
    const imageUrl = vi.fn<SwapOptions["imageUrl"]>(() => "mdimg://x");
    renderMarkdown("![a](file:///tmp/a.png) ![b](/tmp/b.png)", reply, imageUrl);
    expect(imageUrl.mock.calls.map((c) => c[0])).toEqual(["file:///tmp/a.png", "/tmp/b.png"]);
  });

  it("shows task items as done or to do", () => {
    const el = renderMarkdown("- [x] done\n- [ ] todo", reply, () => null);
    const items = el.querySelectorAll("li");
    expect(items[0].querySelector(".swap-task-done")?.textContent).toBe("☑");
    expect(items[1].querySelector(".swap-task-todo")?.textContent).toBe("☐");
    expect([...items].map((li) => li.textContent)).toEqual(["☑ done", "☐ todo"]);
    expect(el.querySelector("input")).toBeNull();
  });

  it("opens links in the browser", () => {
    const el = renderMarkdown("[docs](https://e.x/docs)", reply, () => null);
    const a = el.querySelector("a")!;
    expect(a.getAttribute("target")).toBe("_blank");
    expect(a.getAttribute("rel")).toBe("noopener");
  });

  it("a picture that loads later shows when its URL arrives", async () => {
    let give!: (u: string | null) => void;
    const el = renderMarkdown("![a](/x/a.png)", reply, () => new Promise((r) => (give = r)));
    const img = el.querySelector("img")!;
    expect(img.getAttribute("src")).toBeNull();
    give("data:image/png;base64,AA");
    await Promise.resolve();
    expect(el.querySelector("img")!.getAttribute("src")).toBe("data:image/png;base64,AA");
  });

  it("a picture that resolves to null keeps the alt text", async () => {
    const el = renderMarkdown("![alt](/x/a.png)", reply, () => Promise.resolve(null));
    await Promise.resolve();
    await Promise.resolve();
    expect(el.querySelector("img")).toBeNull();
    expect(el.querySelector(".swap-alt")!.textContent).toBe("alt");
  });

  it("a rejected picture keeps the alt text", async () => {
    const el = renderMarkdown("![alt](/x/a.png)", reply, () => Promise.reject(new Error("x")));
    await Promise.resolve();
    await Promise.resolve();
    expect(el.querySelector("img")).toBeNull();
    expect(el.querySelector(".swap-alt")!.textContent).toBe("alt");
  });
});

/** Every attribute in `el` that would fetch from the web, as `tag attr=value`. */
function liveUrls(el: HTMLElement): string[] {
  const found: string[] = [];
  for (const node of [el, ...el.querySelectorAll("*")]) {
    for (const attr of ["src", "srcset", "poster", "background"]) {
      const v = node.getAttribute(attr);
      if (v !== null && (attr !== "src" || /^(https?:)?\/\//i.test(v))) found.push(`${node.tagName} ${attr}=${v}`);
    }
  }
  return found;
}
