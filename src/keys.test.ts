import { describe, expect, it } from "vitest";
import { appKey } from "./keys";

function key(k: string, mods: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", { key: k, ...mods });
}

describe("appKey on macOS", () => {
  it("maps Cmd+C to copy", () => expect(appKey(key("c", { metaKey: true }), true)).toBe("copy"));
  it("maps Cmd+V to paste", () => expect(appKey(key("v", { metaKey: true }), true)).toBe("paste"));
  it("maps Cmd+T to newTab", () => expect(appKey(key("t", { metaKey: true }), true)).toBe("newTab"));
  it("maps Cmd+W to closeTab", () => expect(appKey(key("w", { metaKey: true }), true)).toBe("closeTab"));
  it("maps Cmd+Shift+R to rawView", () =>
    expect(appKey(key("R", { metaKey: true, shiftKey: true }), true)).toBe("rawView"));
  it("maps Cmd+3 to the third tab", () => expect(appKey(key("3", { metaKey: true }), true)).toEqual({ tab: 2 }));
  it("leaves plain Ctrl+C to the program", () => expect(appKey(key("c", { ctrlKey: true }), true)).toBeNull());
});

describe("appKey elsewhere", () => {
  it("maps Ctrl+Shift+C to copy", () =>
    expect(appKey(key("C", { ctrlKey: true, shiftKey: true }), false)).toBe("copy"));
  it("maps Ctrl+Shift+V to paste", () =>
    expect(appKey(key("V", { ctrlKey: true, shiftKey: true }), false)).toBe("paste"));
  it("maps Ctrl+Shift+R to rawView", () =>
    expect(appKey(key("R", { ctrlKey: true, shiftKey: true }), false)).toBe("rawView"));
  it("leaves plain Ctrl+C to the program", () => expect(appKey(key("c", { ctrlKey: true }), false)).toBeNull());
});
