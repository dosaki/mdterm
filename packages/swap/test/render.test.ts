// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import type { Reply } from "../src/index";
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

  it("highlights code", () => {
    const el = renderMarkdown("```ts\nconst x: number = 1;\n```", reply, () => null);
    expect(el.querySelector("pre code .hljs-keyword")).not.toBeNull();
  });

  it("opens links in the browser", () => {
    const el = renderMarkdown("[docs](https://e.x/docs)", reply, () => null);
    const a = el.querySelector("a")!;
    expect(a.getAttribute("target")).toBe("_blank");
    expect(a.getAttribute("rel")).toBe("noopener");
  });
});
