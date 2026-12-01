// @vitest-environment jsdom
// An outside HTML file's tab in another computer's screen
// (docs/BROWSER_DISPLAYS.md, Its outside files): that computer's window
// granted the file, and the screen draws its page from that computer's
// route rather than saying only the window that opened it shows it; an
// older app of the screen's own computer, which draws no page, asks for its
// update. A window of the file's own machine that holds no grant still
// shows the name alone (PRD outside-path-in-hide B19).
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { Actions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { ExternalDisplay } from "./ExternalDisplay";
import { clientI18n } from "./i18n/translator";
import type { ViewDisplaySnapshot } from "./snapshot";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const screen = { bridge: 1, socket: {}, clipboardWrite: async () => true, onMenuCommand: () => {}, onVisible: () => {} };
const pages = { sync: () => {}, capture: async () => null, command: () => {}, endCycle: () => {}, onEvent: () => () => {} };

async function render(kind = "html"): Promise<HTMLElement> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("en");
  const container = document.createElement("div");
  document.body.append(container);
  const display = { id: "e1", kind: "external", label: "mock.html", load: 1, external: { grant: "0".repeat(32), name: "mock.html", kind } } as unknown as ViewDisplaySnapshot;
  await act(async () => createRoot(container).render(<TooltipProvider><ExternalDisplay display={display} workspace={{ device_id: "mini", path: "/repo" }} actions={{} as Actions} /></TooltipProvider>));
  return container;
}

it("draws an outside HTML file's page in another computer's screen whose app draws pages", async () => {
  vi.stubGlobal("hideRemote", { ...screen, browser: pages });
  const container = await render();
  expect(container.querySelector('[data-browser-slot="e1"]')).not.toBeNull();
  expect(container.querySelector('[data-browser-address="external"]')?.textContent).toBe("mock.html");
  expect(container.textContent).not.toContain("shown only in the Hide window that opened it");
});

it("asks an older app in another computer's screen for its update", async () => {
  vi.stubGlobal("hideRemote", screen);
  const container = await render();
  expect(container.textContent).toContain("Update Hide on this computer to open pages here.");
  expect(container.querySelector('[data-browser-slot="e1"]')).toBeNull();
});

it("keeps an outside file that is not a page to the window that granted it, in a screen too", async () => {
  vi.stubGlobal("hideRemote", { ...screen, browser: pages });
  const container = await render("image");
  expect(container.textContent).toContain("This file is shown only in the Hide window that opened it: mock.html");
});

it("shows only the name in a window of the file's own machine that holds no grant", async () => {
  const container = await render();
  expect(container.textContent).toContain("This file is shown only in the Hide window that opened it: mock.html");
});
