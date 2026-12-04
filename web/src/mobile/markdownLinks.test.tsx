// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { describe, expect, it, vi } from "vitest";
import { LinkOpenContext, type LinkOpener } from "../linkOpen";
import { renderMarkdown } from "./markdown";

// Where the app draws the phone's renderer (a pull request's body, a turn's
// answer), a link follows the one link rule (docs/ui-behavior/terminal.md,
// Terminal links); the phone gives no opener and leaves it to its browser.

function clicked(opener: LinkOpener | null, press: MouseEventInit = {}) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  act(() => root.render(<LinkOpenContext.Provider value={opener}>{renderMarkdown("[보고서](https://example.com/report)")}</LinkOpenContext.Provider>));
  const link = host.querySelector("a")!;
  const event = new MouseEvent("click", { bubbles: true, cancelable: true, ...press });
  act(() => { link.dispatchEvent(event); });
  act(() => root.unmount());
  host.remove();
  return { link, event };
}

describe("a link the phone's renderer draws inside the app", () => {
  it("opens through the app's opener with the modifier it read, and the anchor does not leave", () => {
    const open = vi.fn();
    const opener: LinkOpener = { open, modifier: (press) => press.metaKey };
    expect(clicked(opener).event.defaultPrevented).toBe(true);
    clicked(opener, { metaKey: true });
    expect(open.mock.calls).toEqual([["https://example.com/report", false], ["https://example.com/report", true]]);
  });

  it("leaves for the browser on the phone, which gives no opener", () => {
    const { link, event } = clicked(null);
    expect(event.defaultPrevented).toBe(false);
    expect(link.getAttribute("target")).toBe("_blank");
  });
});
