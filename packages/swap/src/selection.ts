/**
 * The text selected in one of `root`'s rendered replies, or "" when the
 * page's selection is empty or lies anywhere else.
 */
export function coverSelection(root: HTMLElement): string {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) return "";
  const inCover = (n: Node | null): boolean => {
    const el = n instanceof Element ? n : n?.parentElement;
    const layer = el?.closest(".swap-layer");
    return !!layer && root.contains(layer);
  };
  return inCover(sel.anchorNode) && inCover(sel.focusNode) ? sel.toString() : "";
}
