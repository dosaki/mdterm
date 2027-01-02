import { describe, expect, it } from "vitest";
import { appKey, osOf } from "./keys";

function key(k: string, mods: Partial<KeyboardEventInit> = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", { key: k, ...mods });
}

describe("appKey on macOS", () => {
  it("maps Cmd+C to copy", () => expect(appKey(key("c", { metaKey: true }), "mac")).toBe("copy"));
  it("maps Cmd+V to paste", () => expect(appKey(key("v", { metaKey: true }), "mac")).toBe("paste"));
  it("maps Cmd+T to newTab", () => expect(appKey(key("t", { metaKey: true }), "mac")).toBe("newTab"));
  it("maps Cmd+W to closeTab", () => expect(appKey(key("w", { metaKey: true }), "mac")).toBe("closeTab"));
  it("maps Cmd+Shift+R to rawView", () =>
    expect(appKey(key("R", { metaKey: true, shiftKey: true }), "mac")).toBe("rawView"));
  it("maps Cmd+3 to the third tab", () => expect(appKey(key("3", { metaKey: true }), "mac")).toEqual({ tab: 2 }));
  it("leaves plain Ctrl+C to the program", () => expect(appKey(key("c", { ctrlKey: true }), "mac")).toBeNull());
});

describe("appKey on Linux", () => {
  it("maps Ctrl+Shift+C to copy", () =>
    expect(appKey(key("C", { ctrlKey: true, shiftKey: true }), "linux")).toBe("copy"));
  it("maps Ctrl+Shift+V to paste", () =>
    expect(appKey(key("V", { ctrlKey: true, shiftKey: true }), "linux")).toBe("paste"));
  it("maps Ctrl+Shift+R to rawView", () =>
    expect(appKey(key("R", { ctrlKey: true, shiftKey: true }), "linux")).toBe("rawView"));
  it("leaves plain Ctrl+C to the program", () => expect(appKey(key("c", { ctrlKey: true }), "linux")).toBeNull());
  it("leaves plain Ctrl+C to the program with text selected", () =>
    expect(appKey(key("c", { ctrlKey: true }), "linux", true)).toBeNull());
  it("leaves plain Ctrl+V to the program (Claude's image paste)", () =>
    expect(appKey(key("v", { ctrlKey: true }), "linux")).toBeNull());
});

describe("appKey on Windows", () => {
  it("copies on Ctrl+C while text is selected", () =>
    expect(appKey(key("c", { ctrlKey: true }), "windows", true)).toBe("copy"));
  it("leaves Ctrl+C to the program with nothing selected", () =>
    expect(appKey(key("c", { ctrlKey: true }), "windows", false)).toBeNull());
  it("pastes on Ctrl+V", () => expect(appKey(key("v", { ctrlKey: true }), "windows")).toBe("paste"));
  it("still copies on Ctrl+Shift+C", () =>
    expect(appKey(key("C", { ctrlKey: true, shiftKey: true }), "windows")).toBe("copy"));
  it("still pastes on Ctrl+Shift+V", () =>
    expect(appKey(key("V", { ctrlKey: true, shiftKey: true }), "windows")).toBe("paste"));
  it("leaves other Ctrl keys to the program", () => expect(appKey(key("r", { ctrlKey: true }), "windows")).toBeNull());
});

describe("osOf", () => {
  it("reads macOS", () => expect(osOf("MacIntel")).toBe("mac"));
  it("reads Windows", () => expect(osOf("Win32")).toBe("windows"));
  it("reads Linux", () => expect(osOf("Linux x86_64")).toBe("linux"));
});
