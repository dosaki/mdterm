import { afterEach, describe, expect, it, vi } from "vitest";
import { onThemeChange } from "./theme";

/** A stand-in for matchMedia's one query, counting its listeners. */
function fakeMedia() {
  const listeners = new Set<EventListener>();
  const mql = {
    matches: false,
    addEventListener: (_: string, l: EventListener) => listeners.add(l),
    removeEventListener: (_: string, l: EventListener) => listeners.delete(l),
  };
  vi.stubGlobal("matchMedia", () => mql);
  return { mql, listeners };
}

afterEach(() => vi.unstubAllGlobals());

describe("onThemeChange", () => {
  it("calls back on a change until unsubscribed", () => {
    const { mql, listeners } = fakeMedia();
    const seen: unknown[] = [];
    const off = onThemeChange((t) => seen.push(t));
    mql.matches = true;
    for (const l of listeners) l(new Event("change"));
    expect(seen).toHaveLength(1);
    off();
    expect(listeners.size).toBe(0);
  });
});
