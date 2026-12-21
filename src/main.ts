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

// WebKit's own right-click menu offers Reload (which would drop every tab's
// page while its shell runs on) and Inspect Element. Selecting text still
// works, and Cmd+C copies it.
document.addEventListener("contextmenu", (e) => e.preventDefault());

const tabs = new Tabs(document.getElementById("app")!);
tabs.open();
tabs.watchUpdates();
