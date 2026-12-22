// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { strayKey } from "../src/stray";

const key = (k: string, mods: KeyboardEventInit = {}) => new KeyboardEvent("keydown", { key: k, ...mods });

describe("strayKey", () => {
  it("lets the page deliver a character once the terminal has the focus", () => {
    for (const k of ["a", "A", " ", "1", "é", "å"]) expect(strayKey(key(k)), k).toBe("focus");
    expect(strayKey(key("å", { altKey: true }))).toBe("focus");
  });

  it("lets the page compose a dead key or an input method's text", () => {
    expect(strayKey(key("Dead"))).toBe("focus");
    expect(strayKey(key("Process"))).toBe("focus");
    expect(strayKey(key("a", { isComposing: true }))).toBe("focus");
  });

  it("hands xterm the keys it reads on keydown", () => {
    for (const k of ["Enter", "Escape", "Tab", "Backspace", "ArrowUp", "Delete", "Home", "F5"]) {
      expect(strayKey(key(k)), k).toBe("forward");
    }
    expect(strayKey(key("c", { ctrlKey: true }))).toBe("forward");
  });

  it("leaves Cmd shortcuts and lone modifiers alone", () => {
    expect(strayKey(key("c", { metaKey: true }))).toBe("ignore");
    expect(strayKey(key("a", { metaKey: true }))).toBe("ignore");
    for (const k of ["Shift", "Control", "Alt", "Meta", "CapsLock"]) expect(strayKey(key(k)), k).toBe("ignore");
  });
});
