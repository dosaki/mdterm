import { describe, expect, it } from "vitest";
import { KEY_LEN, alnum, visibleText, wanted } from "../src/normalise";

describe("alnum", () => {
  it("keeps letters and digits, lower-cased", () => {
    expect(alnum("⏺ Hello, *world* 42!")).toBe("helloworld42");
  });
});

describe("visibleText", () => {
  it("shows a link as its text and URL, and an image as its alt text and path", () => {
    const v = visibleText("see [the docs](https://x.y/z) ![a fruit](/tmp/f.png)");
    expect(v).toBe("see the docs (https://x.y/z) a fruit (/tmp/f.png)");
  });

  it("shows a link whose text is its URL as the URL alone", () => {
    expect(visibleText("[https://x.y/z](https://x.y/z)")).toBe("https://x.y/z");
    expect(visibleText("Link: [example.com](https://example.com)")).toBe("Link: https://example.com");
    expect(visibleText("[x.y/](https://x.y)")).toBe("https://x.y");
    expect(visibleText("[https://x.y](https://x.y/)")).toBe("https://x.y/");
  });

  it("shows autolinks and bare URLs once", () => {
    expect(visibleText("go <https://x.y/z> now")).toBe("go https://x.y/z now");
    expect(visibleText("go https://x.y/z now")).toBe("go https://x.y/z now");
  });

  it("shows reference links as text and URL, and drops their definitions", () => {
    const v = visibleText("see [the docs][d] here\n\n[d]: https://x.y/z\n");
    expect(v.trim()).toBe("see the docs (https://x.y/z) here");
  });

  it("drops a code fence's info string", () => {
    const v = visibleText("Run this:\n\n```ts\nconst x = 1;\n```\n");
    expect(v).toContain("const x = 1;");
    expect(alnum(v)).toBe("runthisconstx1");
  });
});

describe("wanted", () => {
  it("takes a 40-character key from a long reply", () => {
    const t = "This reply is long enough to give a key of forty characters and more.";
    expect(wanted(t).key.length).toBe(KEY_LEN);
  });

  it("ends the tail with a final link's URL", () => {
    expect(wanted("A fruit: [Apple](https://en.wikipedia.org/wiki/Apple)").tail).toMatch(/wikiapple$/);
  });

  it("takes the whole text as the key of a short reply", () => {
    expect(wanted("Done.").key).toBe("done");
  });
});
