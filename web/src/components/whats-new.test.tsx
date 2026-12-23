// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import type { WhatsNewState } from "../host";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { TooltipProvider } from "./ui/tooltip";
import { WhatsNewHost } from "./whats-new";

// The once-per-launch decision of the window after an update (docs/UI_BEHAVIOR.md,
// What's new and Update history), against a stand-in host whose state arrives
// in the order the desktop host sends it: the kept copy first, the fetched file
// after. `releases.test.ts` owns what an offer holds; this owns when it opens.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
// The shell subscribes to its host once per page, so one stand-in serves every test.
const host = vi.hoisted(() => {
  const host = { listener: null as ((state: unknown) => void) | null, save: (() => undefined) as (update: unknown) => void };
  (window as unknown as { hideHost: unknown }).hideHost = {
    kind: "electron",
    platform: "darwin",
    whatsNew: { onState: (listener: (state: unknown) => void) => { host.listener = listener; return () => undefined; }, save: (update: unknown) => host.save(update) },
    // An app with Hide & Peek, so Settings lists Labs (`settingsGroups`).
    askHotkey: { onStatus: (listener: (status: unknown) => void) => { listener({ on: false, chord: "⇧⌘Space", keys: { code: "Space", meta: true, shift: true }, custom: false, taken: null }); return () => undefined; } },
  };
  return host;
});
const saved = useShellStore.getState();
let root: Root | null = null;
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const entry = (version: string, titles: string[]) => ({
  version,
  date: "2026-11-20",
  summary: null as { en: string; ko?: string } | null,
  highlights: titles.map((title) => ({ drawing: "mission", chapter: null, settings: null, links: [] as { label: { en: string }; url: string }[], text: { en: { title, line: `${title} line` } } })),
  changes: [] as { kind: "change" | "fix"; text: { en: string } }[],
});

/** Mounts the host part of the shell, as at a launch; the test pushes the host's states. */
async function mount() {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const save = vi.fn();
  host.save = save;
  useShellStore.setState({ rest: { ui_state: {} } as never });
  const state = (over: Partial<WhatsNewState>): WhatsNewState => ({ appVersion: "1.2.11", feed: { versions: [] }, record: { shown: "1.2.10", seen: "1.2.10", opened: [] }, ...over });
  // The state an earlier test left is replaced first.
  host.listener?.(state({}));
  const actions = createActions(() => true);
  root = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () => root!.render(<TooltipProvider><WhatsNewHost actions={actions} /></TooltipProvider>));
  return { push: (over: Partial<WhatsNewState>) => act(async () => host.listener!(state(over))), save };
}

const windows = () => document.querySelectorAll("[data-whats-new]").length;

it("opens once for the running version and nothing more on later states of the same launch", async () => {
  const { push, save } = await mount();
  await push({ feed: { versions: [entry("1.2.11", ["eleven"]), entry("1.2.10", ["ten"])] } });
  expect(windows()).toBe(1);
  expect(document.querySelector("[data-whats-new]")?.getAttribute("data-whats-new")).toBe("1.2.11");
  // Later states of the same launch (a save) open nothing more.
  await push({ feed: { versions: [entry("1.2.11", ["eleven"]), entry("1.2.10", ["ten"])] } });
  expect(windows()).toBe(1);
  expect(save).not.toHaveBeenCalled();
  await act(async () => document.querySelector<HTMLButtonElement>("[data-whats-new-ok]")!.click());
  expect(windows()).toBe(0);
  expect(save).toHaveBeenCalledExactlyOnceWith({ shown: "1.2.11" });
  // The host's answer to that save, before it lands in the record, opens nothing again.
  await push({ feed: { versions: [entry("1.2.11", ["eleven"]), entry("1.2.10", ["ten"])] } });
  expect(windows()).toBe(0);
});

it("records a version with no main features as shown without opening anything (B6)", async () => {
  const { push, save } = await mount();
  await push({ feed: { versions: [entry("1.2.11", []), entry("1.2.10", ["ten"])] } });
  expect(windows()).toBe(0);
  expect(save).toHaveBeenCalledExactlyOnceWith({ shown: "1.2.11" });
});

it("offers Settings for a feature no chapter teaches, which closes the window and opens that page", async () => {
  const { push, save } = await mount();
  const skills = { ...entry("1.2.11", ["skills"]), highlights: [{ drawing: "skills", chapter: null, settings: "skills", links: [], text: { en: { title: "skills", line: "skills line" } } }] };
  await push({ feed: { versions: [skills, entry("1.2.10", ["ten"])] } });
  expect(document.querySelector("[data-whats-new-try]")).toBeNull();
  await act(async () => document.querySelector<HTMLButtonElement>('[data-whats-new-settings="skills"]')!.click());
  expect(windows()).toBe(0);
  expect(save).toHaveBeenCalledExactlyOnceWith({ shown: "1.2.11" });
  expect(useUiStore.getState()).toMatchObject({ overlay: "settings", settingsTab: "skills" });
});

it("offers Settings › Labs for a Labs feature in an app whose Settings lists Labs", async () => {
  const { push } = await mount();
  const peek = { ...entry("1.2.11", ["peek"]), highlights: [{ drawing: "hide-peek", chapter: null, settings: "labs", links: [], text: { en: { title: "peek", line: "peek line" } } }] };
  await push({ feed: { versions: [peek, entry("1.2.10", ["ten"])] } });
  await act(async () => document.querySelector<HTMLButtonElement>('[data-whats-new-settings="labs"]')!.click());
  expect(useUiStore.getState()).toMatchObject({ overlay: "settings", settingsTab: "labs" });
});

it("draws a feature's links in place of its chapter's button, each opening its address outside the app with the window kept open", async () => {
  const { push, save } = await mount();
  const opened: string[] = [];
  const stores = [{ label: { en: "App Store" }, url: "https://apps.apple.com/app/hide/id1" }, { label: { en: "Google Play" }, url: "https://play.google.com/store/apps/details?id=hide" }];
  const phone = { ...entry("1.2.11", ["phone"]), highlights: [{ ...entry("1.2.11", ["phone"]).highlights[0]!, chapter: "answer" as never, links: stores }] };
  await push({ feed: { versions: [phone, entry("1.2.10", ["ten"])] } });
  vi.spyOn(window, "open").mockImplementation((url) => { opened.push(String(url)); return null; });
  const buttons = [...document.querySelectorAll<HTMLButtonElement>("[data-whats-new-link]")];
  expect(buttons.map((button) => button.textContent)).toEqual(["App Store", "Google Play"]);
  expect(document.querySelector("[data-whats-new-try]")).toBeNull();
  await act(async () => buttons[1]!.click());
  expect(windows()).toBe(1);
  expect(save).not.toHaveBeenCalled();
  expect(opened).toEqual([stores[1]!.url]);
});

it("draws a version's summary line above its count of changes and fixes, and no line for a version without one", async () => {
  const { push } = await mount();
  const lined = { ...entry("1.2.11", ["eleven"]), summary: { en: "Much more stable" }, changes: [{ kind: "fix" as const, text: { en: "Fixed a key" } }] };
  await push({ feed: { versions: [lined, entry("1.2.10", ["ten"])] } });
  const block = document.querySelector("[data-whats-new-more]")!;
  expect([...block.children].map((node) => node.textContent)).toEqual(["Much more stable", expect.stringContaining("1 fix")]);
  expect(block.querySelector('[data-whats-new-summary="1.2.11"]')).not.toBeNull();
});

it("draws the count alone for a version without a summary line, as before", async () => {
  const { push } = await mount();
  await push({ feed: { versions: [{ ...entry("1.2.11", ["eleven"]), changes: [{ kind: "fix" as const, text: { en: "Fixed a key" } }] }, entry("1.2.10", ["ten"])] } });
  expect(document.querySelector("[data-whats-new-summary]")).toBeNull();
  expect(document.querySelector("[data-whats-new-more]")!.children).toHaveLength(1);
});
