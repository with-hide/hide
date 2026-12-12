// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { describe, expect, it, vi } from "vitest";
import { LinkOpenContext, type LinkOpener } from "../linkOpen";
import { renderMarkdown } from "./markdown";

// Where the app draws the phone's renderer (a pull request's body, a turn's
// answer), a link follows the one link rule (docs/ui-behavior/terminal.md,
// Terminal links); the phone gives no opener and leaves it to its browser.

function clicked(opener: LinkOpener | null, press: MouseEventInit = {}, text = "[보고서](https://example.com/report)", at = "a") {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  act(() => root.render(<LinkOpenContext.Provider value={opener}>{renderMarkdown(text, { html: true })}</LinkOpenContext.Provider>));
  const link = host.querySelector("a")!;
  const anchors = host.querySelectorAll("a").length;
  const event = new MouseEvent("click", { bubbles: true, cancelable: true, ...press });
  act(() => { host.querySelector(at)!.dispatchEvent(event); });
  act(() => root.unmount());
  host.remove();
  return { link, event, anchors };
}

describe("a link the phone's renderer draws inside the app", () => {
  it("opens through the app's opener with the modifier it read, and the anchor does not leave", () => {
    const open = vi.fn();
    const opener: LinkOpener = { open, modifier: (press) => press.metaKey };
    expect(clicked(opener).event.defaultPrevented).toBe(true);
    clicked(opener, { metaKey: true });
    expect(open.mock.calls).toEqual([["https://example.com/report", false], ["https://example.com/report", true]]);
  });

  it("opens a pull request body's picture at its own address, Markdown's and HTML's alike, as GitHub does", () => {
    for (const body of ["![화면](https://example.com/shot.png)", '<img src="https://example.com/shot.png" alt="화면">']) {
      const open = vi.fn();
      const { event } = clicked({ open, modifier: (press) => press.metaKey }, {}, body, "img");
      expect(event.defaultPrevented).toBe(true);
      expect(open.mock.calls).toEqual([["https://example.com/shot.png", false]]);
    }
  });

  it("keeps a picture that could not load a link to its address, as its description, which the page's own session may load", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    const open = vi.fn();
    act(() => root.render(<LinkOpenContext.Provider value={{ open, modifier: () => false }}>{renderMarkdown("![화면](https://example.com/private.png)", { html: true })}</LinkOpenContext.Provider>));
    act(() => { host.querySelector("img")!.dispatchEvent(new Event("error")); });
    const description = host.querySelector('[data-markdown-html="img-alt"]')!;
    expect(description.textContent).toBe("화면");
    act(() => { description.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true })); });
    expect(open.mock.calls).toEqual([["https://example.com/private.png", false]]);
    act(() => root.unmount());
    host.remove();
  });

  it("opens the link a picture stands in, never the picture's own address, and draws one link", () => {
    for (const body of ["[![화면](https://example.com/shot.png)](https://example.com/report)", '<a href="https://example.com/report"><img src="https://example.com/shot.png"></a>']) {
      const open = vi.fn();
      const { anchors } = clicked({ open, modifier: () => false }, {}, body, "img");
      expect(anchors).toBe(1);
      expect(open.mock.calls).toEqual([["https://example.com/report", false]]);
    }
  });

  it("leaves for the browser on the phone, which gives no opener", () => {
    const { link, event } = clicked(null);
    expect(event.defaultPrevented).toBe(false);
    expect(link.getAttribute("target")).toBe("_blank");
  });
});
