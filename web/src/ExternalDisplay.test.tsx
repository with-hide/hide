// @vitest-environment jsdom
// An outside file's tab in another computer's screen (docs/BROWSER_DISPLAYS.md,
// Its outside files): that computer's window granted a file an agent there
// opened, and the screen draws an HTML file's page from that computer's
// route, and an image, a PDF or a text file read from that computer by its
// View, in the viewers that window uses, rather than saying only the window
// that opened it shows it; an older app of the screen's own computer, which
// draws no page, asks for its update. A file the operator clicked there, a
// video, and a window of the file's own machine that holds no grant still
// show the name alone (PRD outside-path-in-hide B19).
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { Actions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { ExternalDisplay } from "./ExternalDisplay";
import { syncedGrants, useShownGrant } from "./externalFiles";
import { configureFileBytes, receiveBytes, receiveBytesError } from "./fileBytes";
import { clientI18n } from "./i18n/translator";
import type { ViewDisplaySnapshot } from "./snapshot";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  // CodeMirror measures its text; jsdom draws none.
  Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const screen = { bridge: 1, socket: {}, clipboardWrite: async () => true, onMenuCommand: () => {}, onVisible: () => {} };
const pages = { sync: () => {}, capture: async () => null, command: () => {}, endCycle: () => {}, onEvent: () => () => {} };

async function render(kind = "html", agentOpened = true, label = "mock.html"): Promise<HTMLElement> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("en");
  const container = document.createElement("div");
  document.body.append(container);
  const external = { grant: "0".repeat(32), name: label, kind, ...(agentOpened ? { agent_opened: true } : {}) };
  const display = { id: "e1", kind: "external", label, load: 7, external } as unknown as ViewDisplaySnapshot;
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

/** The reads the page asks of its machine, each answered by `answer`. */
function readsAnswered(answer: (requestId: string) => void): Record<string, unknown>[] {
  const asked: Record<string, unknown>[] = [];
  configureFileBytes((event) => {
    const payload = (event as { payload: Record<string, unknown> }).payload;
    asked.push(payload);
    queueMicrotask(() => answer(payload.request_id as string));
    return true;
  });
  return asked;
}

/** A `file_bytes` frame of `bytes`, whole, as the daemon sends it. */
function frame(requestId: string, bytes: Uint8Array): ArrayBuffer {
  const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id: requestId, path: "", offset: 0, total: bytes.length, eof: true }));
  const out = new Uint8Array(4 + header.length + bytes.length);
  new DataView(out.buffer).setUint32(0, header.length, false);
  out.set(header, 4);
  out.set(bytes, 4 + header.length);
  return out.buffer;
}

it("draws an outside text file an agent of that computer opened, read by its View and never a path or a grant", async () => {
  vi.stubGlobal("hideRemote", { ...screen, browser: pages });
  const asked = readsAnswered((id) => receiveBytes(frame(id, new TextEncoder().encode("first line\nsecond line"))));
  const container = await render("text", true, "notes.txt");
  await act(async () => {});
  expect(asked).toEqual([{ request_id: expect.any(String), path: "", outside: { device_id: "mini", checkout_path: "/repo", display_id: "e1", load: 7 }, offset: 0, length: null }]);
  expect(container.querySelector("[data-external-text]")?.textContent).toContain("second line");
  expect(container.textContent).not.toContain("shown only in the Hide window that opened it");
});

it("draws an outside image of that computer in the image viewer, and says a file past what it reads at once is too large", async () => {
  vi.stubGlobal("hideRemote", { ...screen, browser: pages });
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:shot", revokeObjectURL: () => {} }));
  readsAnswered((id) => receiveBytes(frame(id, new Uint8Array([0x89, 0x50, 0x4e, 0x47]))));
  const image = await render("image", true, "shot.png");
  await act(async () => {});
  expect(image.querySelector('[data-viewer="image"] img')?.getAttribute("alt")).toBe("shot.png");
  document.body.innerHTML = "";
  readsAnswered((id) => receiveBytesError({ request_id: id, reason: "too_large" }));
  const large = await render("pdf", true, "paper.pdf");
  await act(async () => {});
  expect(large.querySelector('[data-viewer-state="external-too-large"]')).not.toBeNull();
});

it("keeps a file the operator clicked on that computer, and a video, to the window that granted it, asking nothing", async () => {
  vi.stubGlobal("hideRemote", { ...screen, browser: pages });
  const asked = readsAnswered(() => {});
  for (const [kind, agentOpened] of [["image", false], ["html", false], ["video", true]] as const) {
    const container = await render(kind, agentOpened);
    expect(container.textContent, kind).toContain("This file is shown only in the Hide window that opened it: mock.html");
    expect(container.querySelector('[data-browser-slot="e1"]')).toBeNull();
    document.body.innerHTML = "";
  }
  expect(asked).toEqual([]);
});

it("shows only the name in a window of the file's own machine that holds no grant", async () => {
  const container = await render();
  expect(container.textContent).toContain("This file is shown only in the Hide window that opened it: mock.html");
});

/** This window's host, holding the file and answering a shown tab's wake with `woken`. */
function hostHolding(woken: unknown) {
  const wake = vi.fn(async () => woken);
  vi.stubGlobal("hideHost", {
    kind: "electron",
    external: { describe: async () => ({ path: "/Users/me/Downloads/아주 긴 이름의 분기 보고서 초안 최종본.txt", name: "x", kind: "text" }), wake, read: async () => ({ bytes: new TextEncoder().encode("hi") }), open: async () => null, live: async () => [] },
  });
  return wake;
}

it("wakes a shown outside file this window holds, and says on its tab, with its Close, when the file is gone or changed since", async () => {
  const closeView = vi.fn();
  for (const [woken, words, state] of [
    [{ failure: "missing" }, "The file is gone. It may have been moved or deleted.", "external-missing"],
    [{ failure: "changed" }, "The file has changed and can no longer be shown here.", "external-changed"],
    [{ failure: "full" }, "Too many outside files are open. Close another outside file's tab to show this one.", "external-full"],
  ] as const) {
    const wake = hostHolding(woken);
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    await clientI18n.changeLanguage("en");
    const container = document.createElement("div");
    document.body.append(container);
    const display = { id: "e1", kind: "external", label: "notes.txt", load: 3, external: { grant: "1".repeat(32), name: "notes.txt", kind: "text" } } as unknown as ViewDisplaySnapshot;
    await act(async () => createRoot(container).render(<TooltipProvider><ExternalDisplay display={display} workspace={{ device_id: "mac", path: "/repo" }} actions={{ closeView } as unknown as Actions} /></TooltipProvider>));
    await act(async () => {});
    expect(wake).toHaveBeenCalledWith("1".repeat(32));
    expect(container.querySelector(`[data-area-empty="${state}"]`)?.textContent).toContain(words);
    await act(async () => (container.querySelector('[data-close-unavailable="e1"]') as HTMLElement).click());
    expect(closeView).toHaveBeenLastCalledWith("e1");
    document.body.innerHTML = "";
  }
});

it("reads a shown outside file once its host woke it", async () => {
  hostHolding({ awake: true });
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("en");
  const container = document.createElement("div");
  document.body.append(container);
  const display = { id: "e2", kind: "external", label: "notes.txt", load: 1, external: { grant: "2".repeat(32), name: "notes.txt", kind: "text" } } as unknown as ViewDisplaySnapshot;
  await act(async () => createRoot(container).render(<TooltipProvider><ExternalDisplay display={display} workspace={{ device_id: "mac", path: "/repo" }} actions={{} as Actions} /></TooltipProvider>));
  await act(async () => {});
  expect(container.querySelector("[data-external-text]")?.textContent).toContain("hi");
});

// A file drawn now is never put to sleep: every sync names the grants this
// window draws, counted per tab, so a second tab of the same file closing
// leaves it drawn.
it("names a grant as drawn while any tab draws it", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const grant = "3".repeat(32);
  function Draw() {
    useShownGrant(grant);
    return null;
  }
  const [first, second] = [createRoot(document.createElement("div")), createRoot(document.createElement("div"))];
  await act(async () => first.render(<Draw />));
  await act(async () => second.render(<Draw />));
  expect(syncedGrants([grant])?.shown).toContain(grant);
  await act(async () => first.unmount());
  expect(syncedGrants([grant])?.shown).toContain(grant);
  await act(async () => second.unmount());
  expect(syncedGrants([grant])?.shown).not.toContain(grant);
});
