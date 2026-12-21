import { describe, expect, it } from "vitest";
import { KEY_LEN, alnum, visibleText, wanted } from "../src/normalise";

describe("alnum", () => {
  it("keeps letters and digits, lower-cased", () => {
    expect(alnum("⏺ Hello, *world* 42!")).toBe("helloworld42");
  });
});

describe("visibleText", () => {
  it("keeps a link's text, not its target, and an image as its alt text and path", () => {
    const v = visibleText("see [the docs](https://x.y/z) ![a fruit](/tmp/f.png)");
    expect(v).toContain("the docs");
    expect(v).toContain("a fruit (/tmp/f.png)");
    expect(v).not.toContain("https");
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

  it("takes the whole text as the key of a short reply", () => {
    expect(wanted("Done.").key).toBe("done");
  });
});
