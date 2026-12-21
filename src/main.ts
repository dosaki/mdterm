import { openLink } from "./links";
import { Tabs } from "./tabs";

// A reply's links (target=_blank) open in the default browser or mail app,
// never in the window. Anything but http(s) and mailto is not opened.
document.addEventListener("click", (e) => {
  const a = (e.target as Element | null)?.closest?.("a[href]");
  if (!(a instanceof HTMLAnchorElement)) return;
  const handled = e.defaultPrevented; // e.g. "Load image" inside the link
  e.preventDefault();
  if (handled) return;
  openLink(a.href);
});

const tabs = new Tabs(document.getElementById("app")!);
tabs.open();
