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
  },
});

/** The reply's Markdown as a sanitised element, ready to lay over its rows. */
export function renderMarkdown(text: string, reply: Reply, imageUrl: SwapOptions["imageUrl"]): HTMLElement {
  const box = document.createElement("div");
  box.className = "swap-md";
  box.innerHTML = DOMPurify.sanitize(marked.parse(text) as string);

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
    const src = img.getAttribute("data-swap-src") ?? img.getAttribute("src") ?? "";
    const alt = img.getAttribute("alt") ?? "";
    if (/^https:\/\//i.test(src)) {
      const load = document.createElement("button");
      load.className = "swap-load-img";
      load.type = "button";
      load.textContent = "Load image";
      load.title = alt ? `${alt} (${src})` : src;
      load.addEventListener("click", () => load.replaceWith(image(src, alt)));
      img.replaceWith(load);
      continue;
    }
    const url = imageUrl(src, reply);
    if (url === null) {
      const span = document.createElement("span");
      span.className = "swap-alt";
      span.textContent = alt;
      img.replaceWith(span);
    } else img.replaceWith(image(url, alt));
  }
  return box;
}

function image(src: string, alt: string): HTMLImageElement {
  const img = document.createElement("img");
  img.src = src;
  img.alt = alt;
  return img;
}
