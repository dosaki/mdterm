import DOMPurify from "dompurify";
import hljs from "highlight.js/lib/common";
import { Marked } from "marked";
import type { Reply, SwapOptions } from "./index";

const escapeAttr = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

// Images keep their path exactly as written (marked would percent-encode
// it), and get no `src` until the app says how to load them.
const marked = new Marked({
  gfm: true,
  async: false,
  renderer: {
    image: ({ href, text }) => `<img data-swap-src="${escapeAttr(href)}" alt="${escapeAttr(text)}">`,
    // A task item's box as a character: `input` is forbidden below.
    checkbox: ({ checked }) =>
      checked ? '<span class="swap-task-done">☑</span> ' : '<span class="swap-task-todo">☐</span> ',
  },
});

// On top of DOMPurify's defaults: nothing that fetches from the web by
// itself (a reply's own HTML included), and nothing that reaches outside
// the block (page styles, fixed positions, forms that navigate away).
const FORBID_TAGS = [
  "picture", "source", "video", "audio", "track", "input", "object", "embed", "iframe", "svg", "math",
  "style", "form", "button", "textarea", "select", "link", "meta", "base",
];
const FORBID_ATTR = ["srcset", "style", "poster", "background"];

let purify: ReturnType<typeof DOMPurify> | undefined;

/** A DOMPurify of our own (its hook must not touch the app's), made on first use, when there is a window. */
function sanitizer(): ReturnType<typeof DOMPurify> {
  if (purify) return purify;
  purify = DOMPurify(window);
  // DOMPurify works in an inert document; an image must reach the live one
  // without a `src`, or it starts loading before it can be checked.
  purify.addHook("afterSanitizeAttributes", (node) => {
    if (node.nodeName !== "IMG") return;
    const src = node.getAttribute("src");
    if (src === null) return;
    if (!node.hasAttribute("data-swap-src")) node.setAttribute("data-swap-src", src);
    node.removeAttribute("src");
  });
  return purify;
}

/** Where an image's `src` points: a local file (the app loads it), the web (on a click), or anything else (never). */
function sourceOf(src: string): "local" | "web" | "other" {
  if (src.startsWith("//")) return "web";
  // A Windows drive (`C:\x.png`, `C:/x.png`), not a URL with the scheme `c`.
  if (/^[a-z]:[\\/]/i.test(src)) return "local";
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(src)?.[1].toLowerCase();
  if (scheme === undefined) return src === "" ? "other" : "local";
  if (scheme === "file") return "local";
  return scheme === "http" || scheme === "https" ? "web" : "other";
}

/** The reply's Markdown as a sanitised element, ready to lay over its rows. */
export function renderMarkdown(text: string, reply: Reply, imageUrl: SwapOptions["imageUrl"]): HTMLElement {
  const box = document.createElement("div");
  box.className = "swap-md";
  box.innerHTML = sanitizer().sanitize(marked.parse(text) as string, { FORBID_TAGS, FORBID_ATTR });

  for (const code of box.querySelectorAll<HTMLElement>("pre > code")) {
    const lang = /\blanguage-(\S+)/.exec(code.className)?.[1];
    if (!lang || !hljs.getLanguage(lang)) continue;
    // highlight.js escapes the code it is given, so its output is safe.
    code.innerHTML = hljs.highlight(code.textContent ?? "", { language: lang, ignoreIllegals: true }).value;
    code.classList.add("hljs");
  }

  for (const a of box.querySelectorAll("a[href]")) {
    a.setAttribute("target", "_blank");
    a.setAttribute("rel", "noopener");
  }

  for (const img of box.querySelectorAll("img")) {
    const src = img.getAttribute("data-swap-src") ?? "";
    const alt = img.getAttribute("alt") ?? "";
    const source = sourceOf(src);
    if (source === "web") {
      const load = document.createElement("button");
      load.className = "swap-load-img";
      load.type = "button";
      load.textContent = "Load image";
      load.title = alt ? `${alt} (${src})` : src;
      const url = src.startsWith("//") ? `https:${src}` : src;
      load.addEventListener("click", (e) => {
        // Inside a link, this click loads the image and does not follow the link.
        e.preventDefault();
        load.replaceWith(image(url, alt));
      });
      img.replaceWith(load);
      continue;
    }
    const url = source === "local" ? imageUrl(src, reply) : null;
    if (url instanceof Promise) {
      // The picture is put in place now and gets its source when the app has it.
      const pending = document.createElement("img");
      pending.alt = alt;
      img.replaceWith(pending);
      url.then(
        (u) => (u === null ? pending.replaceWith(altText(alt)) : (pending.src = u)),
        () => pending.replaceWith(altText(alt)),
      );
    } else if (url === null) img.replaceWith(altText(alt));
    else img.replaceWith(image(url, alt));
  }
  return box;
}

function altText(alt: string): HTMLSpanElement {
  const span = document.createElement("span");
  span.className = "swap-alt";
  span.textContent = alt;
  return span;
}

function image(src: string, alt: string): HTMLImageElement {
  const img = document.createElement("img");
  img.src = src;
  img.alt = alt;
  return img;
}
