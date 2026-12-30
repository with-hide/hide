// @vitest-environment jsdom
// The phone's start sheet (docs/ui-behavior/phone-app.md, Starting an agent): where over the text as words, the project and the
// branch, with the device only where it is another one, each turning the sheet to its own list; the project list gathers each
// device's projects once, a device that is not connected dimmed and not choosable, and past hided's cap ends with one line counting
// the places left out. Under the text one line, who starts as one word that turns the sheet to its page, and the send.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { LimitCell } from "../generated/hided-ws";
import { forgetReadHosts } from "./Gathered";
import { HOSTS_KEY } from "./hosts";
import { StartSheet } from "./StartSheet";
import type { ServerFrame, StartTarget } from "./protocol";
import { applyFrame, patch, usePhone } from "./store";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
  // cmdk scrolls its highlighted row into view, which jsdom does not lay out.
  Element.prototype.scrollIntoView = () => undefined;
  globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as unknown as typeof ResizeObserver;
});
const initial = usePhone.getState();
let root: Root | null = null;
beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
afterEach(async () => {
  if (root) await act(async () => root!.unmount());
  root = null;
  usePhone.setState(initial, true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const target = (id: string, project: string, branch: string | null, main: boolean, device = "local", label: string | null = null, connected = true): StartTarget =>
  ({ id, device_id: device, place: branch ? `${project} · ${branch}` : project, project, project_id: `${device}/${project}`, branch, main, device_label: label, connected });

const catalog = (targets: StartTarget[], omitted?: number): ServerFrame => ({
  type: "start_catalog",
  targets,
  core_platform: "windows x86_64",
  kinds: [{ id: "claude", models: ["opus"] }, { id: "codex", models: [] }],
  remembered: { kind: null, models: {} },
  ...(omitted === undefined ? {} : { omitted }),
});

const TARGETS = [
  target("c2", "hide", "prd/a-very-long-branch-name-that-goes-on", false),
  target("c1", "hide", "main", true),
  target("c3", "notes", null, true),
  target("rc1", "contong", "main", true, "mini", "mini"),
  target("wc1", "win-tests", "main", true, "window", "window", false),
];

async function open(frame: ServerFrame) {
  applyFrame(frame);
  patch({ connected: true, startSheet: { ...usePhone.getState().startSheet, open: true } });
  root = createRoot(document.createElement("div"));
  await act(async () => root!.render(<StartSheet />));
  // The saved computers are read after the first drawing.
  await act(async () => {});
}

// The sheets draw into the document, not into the container.
const find = (selector: string) => document.body.querySelector<HTMLElement>(selector);
const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)];
const press = async (selector: string) => act(async () => find(selector)!.click());
const words = () => find('[data-phone-start-where="true"]')!.textContent;
const side = () => find("[data-phone-sheet-side]")!.dataset.phoneSheetSide;
/** A row's words as a screen reader has them, without the marks beside them (a profile's badge). */
const spoken = (row: HTMLElement) => {
  const words = row.cloneNode(true) as HTMLElement;
  for (const mark of words.querySelectorAll("[aria-hidden]")) mark.remove();
  return words.textContent;
};
const who = () => find("[data-phone-start-agent]")!;
/** Turns the sheet to who starts, reads the rows of `what`, picks `pick` if one is named, and turns back. */
async function page(what: "kind" | "model" | "effort", pick?: string) {
  await press("[data-phone-start-agent]");
  const texts = all(`[data-phone-start-${what}-option]`).map(spoken);
  if (pick !== undefined) await press(`[data-phone-start-${what}-option="${pick}"]`);
  // A pick applies and the page stays; the way back is the one way out.
  expect(side()).toBe("page");
  await press("[data-phone-sheet-back]");
  return texts;
}
/** The row of `what` that is chosen. */
const lit = (what: "kind" | "model" | "effort") => all(`[data-phone-start-${what}-option]`).filter((row) => row.getAttribute("aria-checked") === "true").map(spoken);

it("puts where over the text: the project, then the branch of its main checkout, with no device named on this machine", async () => {
  await open(catalog(TARGETS));
  expect(words()).toBe("hide" + "›" + "main");
  const order = all("[data-phone-start-where], [data-phone-start-text], [data-phone-start-who]").map((node) => Object.keys(node.dataset).find((key) => key.startsWith("phoneStart")));
  expect(order).toEqual(["phoneStartWhere", "phoneStartText", "phoneStartWho"]);
});

// `모든 기기` starts an agent on the open computer, so with several the sheet says which that is.
it("names the computer it starts on while the phone keeps several, the other device alone where it starts there, and none with one", async () => {
  const room = (letter: string) => letter.repeat(43);
  const keep = (...names: string[]) => localStorage.setItem(HOSTS_KEY, JSON.stringify(names.map((name, index) => ({ room: room("ab"[index]!), name, noiseKey: "k".repeat(43), credential: "c", protocol: 5, lastSeen: null }))));
  const again = async (...names: string[]) => {
    if (root) await act(async () => root!.unmount());
    forgetReadHosts();
    keep(...names);
    patch({ macName: "MacBook-Pro.local", room: room("a") });
    await open(catalog(TARGETS));
  };
  try {
    await again("MacBook-Pro.local");
    expect(words()).toBe("hide" + "›" + "main");
    await again("MacBook-Pro.local", "studio");
    expect(words()).toBe("MacBook-Pro" + "hide" + "›" + "main");
    await press("[data-phone-start-project]");
    await press('[data-phone-start-option$="contong"]');
    expect(words()).toBe("mini" + "contong" + "›" + "main");
  } finally {
    localStorage.clear();
    forgetReadHosts();
  }
});

it("lists each device's projects once with their branch counts, and leaves a disconnected device's projects unchoosable", async () => {
  await open(catalog(TARGETS, 3));
  expect(side()).toBe("words");
  await press('[data-phone-start-project]');
  expect(side()).toBe("page");
  const list = find('[data-phone-start-list="project"]')!;
  const groups = [...list.querySelectorAll<HTMLElement>("[data-phone-start-device-group]")].map((group) => group.getAttribute("data-phone-start-device-group"));
  expect(groups).toEqual(["local", "mini", "window"]);
  const rows = [...list.querySelectorAll<HTMLElement>("[data-phone-start-option]")];
  expect(rows.map((row) => row.textContent)).toEqual(["hide2 branches", "notes", "contong", "win-tests"]);
  expect(rows[0]!.querySelector("[data-phone-start-chosen]")).not.toBeNull();
  expect(rows.at(-1)!.getAttribute("data-disabled")).toBe("true");
  expect(list.textContent).toContain("window · not connected");
  expect(list.querySelector("[data-phone-start-targets-omitted]")?.textContent).toBe("3 more");

  // Choosing another device's project starts on its main checkout, and the where line names that device.
  await act(async () => rows[2]!.click());
  expect(side()).toBe("words");
  expect(find("[data-phone-start-target]")!.getAttribute("data-phone-start-target")).toBe("rc1");
  expect(words()).toBe("mini" + "contong" + "›" + "main");
});

it("lists only the chosen project's checkouts in the branch list, its main one first and marked", async () => {
  await open(catalog(TARGETS));
  await press('[data-phone-start-branch]');
  const rows = all('[data-phone-start-list="branch"] [data-phone-start-option]');
  expect(rows.map((row) => row.textContent)).toEqual(["mainmain", "prd/a-very-long-branch-name-that-goes-on"]);
  await act(async () => rows[1]!.click());
  expect(find("[data-phone-start-branch]")!.getAttribute("data-phone-start-branch")).toBe("c2");
  // The way back leaves the choice as it was, and the text is there to go on writing.
  await press("[data-phone-start-project]");
  await press("[data-phone-sheet-back]");
  expect([side(), find("[data-phone-start-branch]")!.getAttribute("data-phone-start-branch")]).toEqual(["words", "c2"]);
  expect(document.activeElement).toBe(find("[data-phone-start-text]"));
});

// The installed apps press the sheet's first `data-phone-back`, and close the sheet as Escape does where there is none
// (ShellActivity.pressPageBack, ShellViewController.swipeBack).
it("gives the app's back a turned page to go back from, and nothing once it turned back, so the next one closes the sheet", async () => {
  await open(catalog(TARGETS));
  const appBack = () => find('[role="dialog"][data-state="open"]')!.querySelector<HTMLElement>("button[data-phone-back]:not(:disabled)");
  expect(appBack()).toBeNull();
  for (const word of ["[data-phone-start-agent]", "[data-phone-start-project]"]) {
    await press(word);
    expect(appBack()).not.toBeNull();
    await act(async () => appBack()!.click());
    expect(side()).toBe("words");
    expect(appBack()).toBeNull();
  }
});

it("draws no branch for a folder, and an older Mac's places as projects of their own", async () => {
  await open(catalog([target("c3", "notes", null, true)]));
  expect(find("[data-phone-start-branch]")).toBeNull();
  await act(async () => root!.unmount());
  root = null;
  usePhone.setState(initial, true);
  await open(catalog([{ id: "c1", device_id: "local", place: "hide · main", device_label: null, connected: true }]));
  expect(words()).toBe("hide · main");
});

it("puts who under the text in one word, and its page lists the models with none marked, as an older computer that says no default sends them", async () => {
  await open(catalog(TARGETS));
  expect(who().getAttribute("aria-label")).toBe("Claude");
  expect(who().textContent).toBe("Claude");
  expect(await page("model", "opus")).toEqual(["opus"]);
  expect(find("[data-default-mark]")).toBeNull();
  expect(who().textContent).toBe("opus");
  // With no default marked to go back by, the chosen one pressed again chooses nothing.
  await page("model", "opus");
  expect(usePhone.getState().startSheet.choice.model).toBe("");
  expect(who().textContent).toBe("Claude");
  // It takes no effort from a phone, so none is offered.
  expect(find("[data-phone-start-effort-option]")).toBeNull();
});

it("names the models as the desktop does, says what the default runs, and keeps the effort chosen for the send", async () => {
  const frame = catalog(TARGETS) as Extract<ServerFrame, { type: "start_catalog" }>;
  await open({
    ...frame,
    kinds: [{ id: "claude", models: ["opus", "sonnet"], efforts: ["low", "high", "xhigh"] }, { id: "grok", models: [], efforts: [] }],
    agents: [{ agent: "claude-code", device_id: null, state: "ready", models: ["opus", "sonnet"], model_labels: { opus: "Opus 5.6", sonnet: "Sonnet 5.6" }, cli_default_model: "opus", model_efforts: { opus: { default: "xhigh" }, sonnet: { default: "high" } }, profile_models: [] }],
  });
  // What runs, not that it is the default; the page says which the default is.
  expect(who().textContent).toBe("Opus 5.6· xhigh");
  expect(await page("model", "sonnet")).toEqual(["Opus 5.6", "Sonnet 5.6"]);
  // The default keeps its mark after another is chosen.
  const marked = () => all("[data-default-mark]").map((mark) => [mark.closest<HTMLElement>("button")!.textContent, mark.getAttribute("aria-label")]);
  expect(marked()).toEqual([["Opus 5.6", "Default"], ["high", "Default"]]);
  expect(who().textContent).toBe("Sonnet 5.6· high");
  expect(lit("effort")).toEqual(["high"]);
  expect(await page("effort", "low")).toEqual(["low", "high", "xhigh"]);
  expect(usePhone.getState().startSheet.choice).toMatchObject({ model: "sonnet", effort: "low" });
  expect(who().getAttribute("aria-label")).toBe("Claude, Model: Sonnet 5.6, Effort: low");
  expect(lit("effort")).toEqual(["low"]);
  // Both ways back to the agent's own default: the lit effort pressed again, and the default's own.
  await page("effort", "low");
  expect(usePhone.getState().startSheet.choice.effort).toBe("");
  await page("effort", "xhigh");
  await page("effort", "high");
  expect(usePhone.getState().startSheet.choice.effort).toBe("");
  expect(who().textContent).toBe("Sonnet 5.6· high");
  await page("model", "opus");
  expect(usePhone.getState().startSheet.choice.model).toBe("");
  expect(who().textContent).toBe("Opus 5.6· xhigh");
  // An agent whose start takes no effort says none, and its page has no strip.
  await page("kind", "grok");
  expect(who().textContent).toBe("Grok");
  expect(find("[data-phone-start-effort-option]")).toBeNull();
});

// PRD agent-profiles-phase2 D-11, B3: the agent list says how much is left of the week of the account a start here runs in, only on a
// machine that lists profiles, and `—` where that is not known.
it("says what is left of the account each agent starts in where the machine lists profiles, and the agents alone where it lists none", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 22, 9, 0, 0));
  const read = (used: number): LimitCell => ({ state: "reading", freshness: "fresh", observed_at_ms: 0, value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: Date.now() / 1000 + 3_600 } }] } });
  const usage = { preferences: { pinned: [], hidden: [] }, agents: [{ agent: "claude", limits: read(10), profiles: [{ label: "work", limits: read(82) }, { label: "same", shared: true as const }] }, { agent: "codex", limits: read(40) }] };
  const at = async (...targets: StartTarget[]) => {
    await act(async () => applyFrame(catalog(targets)));
    return (await page("kind")).slice(0, 3);
  };
  await open(catalog(TARGETS));
  await act(async () => applyFrame({ type: "usage", ...usage }));
  expect(await at(target("c1", "hide", "main", true))).toEqual(["Claude", "Codex", "Antigravity"]);
  expect(await at({ ...target("c1", "hide", "main", true), profiles: { claude: "work" } })).toEqual(["Claude Code · work18% left", "Codex60% left", "Antigravity—"]);
  expect(who().getAttribute("aria-label")).toBe("Claude Code · work");
  // A profile in the agent's default account says that account's figure.
  expect((await at({ ...target("c1", "hide", "main", true), profiles: { claude: "same" } }))[0]).toBe("Claude Code · same90% left");
  expect(await at({ ...target("rc1", "contong", "main", true, "mini", "mini"), profiles: {} })).toEqual(["Claude Code—", "Codex—", "Antigravity—"]);
});

it("types the model of an agent the computer lists none for, and an empty line is the agent's own", async () => {
  await open({ ...catalog(TARGETS), kinds: [{ id: "claude", models: ["opus"] }, { id: "hermes", models: [] }], agents: [{ agent: "claude-code", device_id: null, state: "ready", models: ["opus"], profile_models: [] }], remembered: { kind: "hermes", models: {} } } as unknown as ServerFrame);
  const type = async (name: string) => {
    await press("[data-phone-start-agent]");
    const line = find("[data-agent-model-name]") as HTMLInputElement;
    expect(line.placeholder).toBe("Default model");
    expect(find("[data-agent-model-reason]")!.textContent).toBe("There is no model list to choose from.");
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(line, name);
      line.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await press("[data-phone-sheet-back]");
    return who().dataset.model;
  };
  expect(who().dataset.model).toBe("");
  expect(await type(" vendor/model ")).toBe("vendor/model");
  expect(who().textContent).toContain("vendor/model");
  expect(await type("")).toBe("");
  // An agent with a list keeps its rows and has no line.
  await press("[data-phone-start-agent]");
  await press('[data-phone-start-kind-option="claude"]');
  expect(find("[data-agent-model-name]")).toBeNull();
  expect(all("[data-phone-start-model-option]")).toHaveLength(1);
});
