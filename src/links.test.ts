import { describe, expect, it } from "vitest";
import { openable } from "./links";

describe("openable", () => {
  it("lets web and mail links open", () => {
    for (const url of ["https://example.com/a", "http://example.com", "HTTPS://EXAMPLE.COM", "mailto:a@b.c"]) {
      expect(openable(url), url).toBe(true);
    }
  });

  it("keeps every other scheme shut", () => {
    for (const url of ["file:///etc/passwd", "javascript:alert(1)", "ssh://host", "vscode://x", "/a/b", "example.com"]) {
      expect(openable(url), url).toBe(false);
    }
  });
});
