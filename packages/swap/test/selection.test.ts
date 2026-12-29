// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { coverSelection } from "../src/selection";

function pane(): { root: HTMLElement; cover: HTMLElement; rows: HTMLElement } {
  const root = document.createElement("div");
  root.innerHTML = '<div class="xterm-rows">plain terminal row</div><div class="swap-layer"><p>a rendered reply</p></div>';
  document.body.append(root);
  return { root, cover: root.querySelector("p")!, rows: root.querySelector(".xterm-rows")! };
}

function select(node: Node): void {
  const range = document.createRange();
  range.selectNodeContents(node);
  const sel = window.getSelection()!;
  sel.removeAllRanges();
  sel.addRange(range);
}

afterEach(() => {
  window.getSelection()?.removeAllRanges();
  document.body.replaceChildren();
});

describe("coverSelection", () => {
  it("gives the text selected in one of the tab's covers", () => {
    const { root, cover } = pane();
    select(cover);
    expect(coverSelection(root)).toBe("a rendered reply");
  });

  it("is empty when nothing is selected", () => {
    const { root } = pane();
    expect(coverSelection(root)).toBe("");
  });

  it("is empty when the selection is outside the covers", () => {
    const { root, rows } = pane();
    select(rows);
    expect(coverSelection(root)).toBe("");
  });

  it("is empty when the selection is in another tab's cover", () => {
    const mine = pane();
    const other = pane();
    select(other.cover);
    expect(coverSelection(mine.root)).toBe("");
  });
});
