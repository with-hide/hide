// @vitest-environment jsdom
// The phone's start sheet (docs/UI_BEHAVIOR.md, The phone app): where over the text as words, the device, the project and
// the branch, each opening its own list; the project list gathers each device's projects once, a device that is not connected
// dimmed and not choosable, and past hided's cap ends with one line counting the places left out.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { LimitCell } from "../generated/hided-ws";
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
}

// The sheets draw into the document, not into the container.
const find = (selector: string) => document.body.querySelector<HTMLElement>(selector);
const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)];
const press = async (selector: string) => act(async () => find(selector)!.click());
const words = () => find('[data-phone-start-where="true"]')!.textContent;

it("puts where over the text: the machine named as its system says, the project, then the branch of its main checkout", async () => {
  await open(catalog(TARGETS));
  expect(words()).toBe("This PC" + "hide" + "›" + "main");
  const order = all("[data-phone-start-where], [data-phone-start-text], [data-phone-start-who]").map((node) => Object.keys(node.dataset)[0]);
  expect(order).toEqual(["phoneStartWhere", "phoneStartText", "phoneStartWho"]);
});

it("lists each device's projects once with their branch counts, and leaves a disconnected device's projects unchoosable", async () => {
  await open(catalog(TARGETS, 3));
  await press('[data-phone-start-project]');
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
  expect(find('[data-phone-start-list="project"]')).toBeNull();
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
});

it("draws no branch for a folder, and an older Mac's places as projects of their own", async () => {
  await open(catalog([target("c3", "notes", null, true)]));
  expect(find("[data-phone-start-branch]")).toBeNull();
  await act(async () => root!.unmount());
  root = null;
  usePhone.setState(initial, true);
  await open(catalog([{ id: "c1", device_id: "local", place: "hide · main", device_label: null, connected: true }]));
  expect(words()).toBe("This PC" + "hide · main");
});

it("puts who under the text: the agent, then the model with the CLI's default first", async () => {
  await open(catalog(TARGETS));
  expect(find('[data-phone-start-who="true"]')!.textContent).toBe("Claude" + "Default");
  await press("[data-phone-start-model]");
  expect(all('[data-phone-start-list="model"] [data-phone-start-option]').map((row) => row.textContent)).toEqual(["Default", "opus"]);
});

// PRD agent-profiles-phase2 D-11, B3: the agent list says how much is left of the week of the account a start here runs in, only on a
// machine that lists profiles, and `—` where that is not known.
it("says what is left of the account each agent starts in where the machine lists profiles, and the agents alone where it lists none", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 22, 9, 0, 0));
  const read = (used: number): LimitCell => ({ state: "reading", freshness: "fresh", observed_at_ms: 0, value: { windows: [{ kind: "weekly", scope: { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: Date.now() / 1000 + 3_600 } }] } });
  const usage = { preferences: { pinned: [], hidden: [] }, agents: [{ agent: "claude", limits: read(10), profiles: [{ label: "work", limits: read(82) }, { label: "same", shared: true as const }] }, { agent: "codex", limits: read(40) }] };
  const rows = () => [...find('[data-phone-start-list="kind"]')!.querySelectorAll<HTMLElement>("[data-phone-start-option]")].slice(0, 3).map((row) => row.textContent);
  const at = async (...targets: StartTarget[]) => {
    if (find('[data-phone-start-list="kind"]')) await act(async () => find('[data-phone-start-list="kind"] [data-phone-start-option="claude"]')!.click());
    await act(async () => applyFrame(catalog(targets)));
    await press("[data-phone-start-kind]");
    return rows();
  };
  await open(catalog(TARGETS));
  await act(async () => applyFrame({ type: "usage", ...usage }));
  expect(await at(target("c1", "hide", "main", true))).toEqual(["Claude", "Codex", "Grok"]);
  expect(await at({ ...target("c1", "hide", "main", true), profiles: { claude: "work" } })).toEqual(["Claude Code · work18% left", "Codex60% left", "Grok—"]);
  expect(find("[data-phone-start-kind]")!.textContent).toBe("Claude Code · work");
  // A profile in the agent's default account says that account's figure.
  expect((await at({ ...target("c1", "hide", "main", true), profiles: { claude: "same" } }))[0]).toBe("Claude Code · same90% left");
  expect(await at({ ...target("rc1", "contong", "main", true, "mini", "mini"), profiles: {} })).toEqual(["Claude Code—", "Codex—", "Grok—"]);
});
