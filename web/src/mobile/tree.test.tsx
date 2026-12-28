// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useInterfaceTranslation } from "../i18n/translator";
import { App } from "./App";
import { HostList } from "./HostList";
import { HOSTS_KEY } from "./hosts";
import type { AgentGroup, PhoneAgent, PhoneDevice } from "./protocol";
import { applyFrame, patch, usePhone } from "./store";
import { openDetail } from "./connection";
import { openHead } from "./testPage";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
// jsdom has none, and a conversation watches what it holds.
globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
const initial = usePhone.getState();
afterEach(() => {
  usePhone.setState(initial, true);
  vi.unstubAllGlobals();
  localStorage.clear();
  history.replaceState(null, "", "/");
});

function agent(pane: string, over: Partial<PhoneAgent> = {}): PhoneAgent {
  return { device_id: "local", pane_id: pane, root_pane_id: pane, group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: `작업 ${pane}`, place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: false, holds_notification: false, ...over };
}

const top = (row: PhoneAgent) => ({ kind: "agent" as const, ...row });
const working = (rows: PhoneAgent[], more: PhoneAgent[] = [], extra: Partial<AgentGroup> = {}): AgentGroup => ({ group: "working", count: rows.length + more.length, rows: rows.map(top), ...(more.length ? { more: more.map(top) } : {}), ...extra });
const kids = (n: number, from = 0) => Array.from({ length: n }, (_, at) => agent(`c${from + at}`));

async function mount(groups: AgentGroup[], devices: PhoneDevice[] = []) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // The rows stand in 작업 중, on the 에이전트 tab (mission-131).
  patch({ screen: "app", groups, devices, tab: "agents" });
  const container = document.createElement("div");
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  return { container, unmount: () => act(async () => root.unmount()) };
}

const click = (container: HTMLElement, selector: string) => act(async () => container.querySelector<HTMLElement>(selector)!.click());
const panes = (container: HTMLElement, within: string) => [...container.querySelectorAll(`${within} [data-phone-agent]`)].map((row) => row.getAttribute("data-phone-agent"));

describe("a parent's children on the list", () => {
  it("stay folded under the parent until its toggle opens them, and only the toggle does", async () => {
    const parent = agent("p", { children: kids(2), descendants: { asking: 0, working: 2, done: 0 } });
    const { container, unmount } = await mount([working([parent])]);
    try {
      expect(container.querySelector('[data-phone-children="local|p"]')).toBeNull();
      await click(container, '[data-phone-children-toggle="local|p"]');
      expect(panes(container, '[data-phone-children="local|p"]')).toEqual(["local|c0", "local|c1"]);
      await click(container, '[data-phone-children-toggle="local|p"]');
      expect(container.querySelector('[data-phone-children="local|p"]')).toBeNull();
      // The parent's own row opens the parent, never its children.
      await click(container, '[data-phone-agent="local|p"]');
      expect(usePhone.getState().detail?.key).toEqual({ device_id: "local", pane_id: "p" });
      expect(container.querySelector('[data-phone-children="local|p"]')).toBeNull();
    } finally {
      await unmount();
    }
  });

  it("open at first when the core opened them, and keep what this phone chose through the next lists", async () => {
    const parent = agent("p", { children_open: true, children: kids(1), descendants: { asking: 1, working: 0, done: 0 } });
    const { container, unmount } = await mount([working([parent])]);
    try {
      expect(container.querySelector('[data-phone-children="local|p"]')).not.toBeNull();
      await click(container, '[data-phone-children-toggle="local|p"]');
      expect(container.querySelector('[data-phone-children="local|p"]')).toBeNull();
      const frame = { type: "agents" as const, devices: [], interface_language: null, color_theme: null };
      await act(async () => applyFrame({ ...frame, groups: [working([parent])] }));
      expect(container.querySelector('[data-phone-children="local|p"]')).toBeNull();
      // Once the parent leaves the list, the choice is not kept.
      await act(async () => applyFrame({ ...frame, groups: [working([agent("other")])] }));
      expect(usePhone.getState().childrenOpen).toEqual({});
    } finally {
      await unmount();
    }
  });

  it("show five siblings and open the rest in place", async () => {
    const parent = agent("p", { children_open: true, children: kids(5), more_children: kids(2, 5) });
    const { container, unmount } = await mount([working([parent])]);
    try {
      expect(panes(container, '[data-phone-children="local|p"]')).toHaveLength(5);
      await click(container, '[data-phone-fold="children:local|p"]');
      expect(panes(container, '[data-phone-children="local|p"]')).toHaveLength(7);
      expect(container.querySelector('[data-phone-fold="children:local|p"]')).toBeNull();
    } finally {
      await unmount();
    }
  });

  it("wear the desktop pane header's chip at the head of the third line, its name spelling out every state", async () => {
    const first = agent("c0", { mark: "going" });
    const parent = agent("p", { children: [first, ...kids(2, 1)], descendants: { asking: 1, working: 1, done: 1 }, subagents: 3, line: { text: "Reviewing", mode: "news", tone: "subtle" } });
    const { container, unmount } = await mount([working([parent])]);
    try {
      const chip = container.querySelector('[data-phone-children-toggle="local|p"]')!;
      // `≡ ● 3 · • 3 ⌄`: the first child's mark, the children, the subagents (operator decision 2026-11-22, D).
      expect(chip.querySelector("[data-phone-tree-mark]")?.getAttribute("data-phone-tree-mark")).toBe("going");
      expect(chip.querySelector("[data-tree-chip-count]")?.textContent).toBe("3");
      expect(chip.querySelector("[data-tree-chip-subagents]")?.textContent).toBe("3");
      expect(chip.getAttribute("aria-label")).toBe("Child agents 3 · 1 asking you · 1 working · 1 finished · 3 subagents working");
      // It leads the row's third line, before the project, as the desktop row's foot leads with where the row belongs (mission-131).
      const foot = container.querySelector('[data-phone-row="local|p"] [data-session-row-foot]')!;
      expect(foot.firstElementChild).toBe(chip);
    } finally {
      await unmount();
    }
  });
});

describe("an agent's children from its detail's title", () => {
  it("are counted in the sheet, which turns to them, and a child's row there opens that child", async () => {
    const parent = agent("p", { children: kids(2), descendants: { asking: 0, working: 2, done: 0 }, line: { text: "Reviewing", mode: "news", tone: "subtle" } });
    const { container, unmount } = await mount([working([parent])]);
    try {
      await act(async () => openDetail({ device_id: "local", pane_id: "p" }));
      const sheet = await openHead(container);
      const children = sheet.querySelector<HTMLElement>("[data-phone-head-children]")!;
      expect(children.getAttribute("aria-label")).toBe("Child agents 2 · 2 working");
      await act(async () => children.click());
      expect(panes(sheet, '[data-phone-children="local|p"]')).toEqual(["local|c0", "local|c1"]);
      await act(async () => sheet.querySelector<HTMLElement>('[data-phone-agent="local|c1"]')!.click());
      expect(usePhone.getState().detail?.key).toEqual({ device_id: "local", pane_id: "c1" });
      // The conversation it was opened from stays under it, its sheet closed.
      expect(document.querySelector('[data-phone-head-sheet][data-state="open"]')).toBeNull();
    } finally {
      await unmount();
    }
  });
});

describe("a chip with nothing hung under its row", () => {
  it("counts the descendants it still has, and draws no chevron when it opens nothing", async () => {
    // A second-level row whose children the list folded flat: no children here, only how many and in which state.
    const parent = agent("p", { descendants: { asking: 1, working: 2, done: 0 } });
    const { container, unmount } = await mount([working([parent])]);
    try {
      const chip = container.querySelector('[data-phone-tree-chip="local|p"]')!;
      expect(chip.querySelector("[data-tree-chip-count]")?.textContent).toBe("3");
      expect(chip.getAttribute("aria-label")).toBe("1 asking you · 2 working");
      expect(chip.querySelectorAll("svg")).toHaveLength(1);
    } finally {
      await unmount();
    }
  });
});

describe("an agent's subagents on the list", () => {
  const named = (n: number) => Array.from({ length: n }, (_, at) => ({ id: `s${at}`, kind: "Explore", task: `task ${at}`, started_unix_ms: Date.now() - 60_000 }));
  const subagentIds = (container: HTMLElement, within: string) => [...container.querySelectorAll(`${within} [data-phone-subagent]`)].map((line) => line.getAttribute("data-phone-subagent"));

  it("open under the same toggle after the children, the rest as one line, with nothing to press", async () => {
    const parent = agent("p", { children: kids(1), subagents: 7, subagent_rows: named(5) });
    const { container, unmount } = await mount([working([parent])]);
    try {
      const toggle = container.querySelector('[data-phone-children-toggle="local|p"]')!;
      expect(toggle.getAttribute("aria-label")).toBe("Child agents 1 · 7 subagents working");
      expect(toggle.querySelector("[data-tree-chip-subagents]")?.textContent).toBe("7");
      expect(container.querySelector("[data-phone-subagent]")).toBeNull();
      await click(container, '[data-phone-children-toggle="local|p"]');
      const list = container.querySelector('[data-phone-children="local|p"]')!;
      expect([...list.children].map((item) => item.hasAttribute("data-phone-subagent") ? "subagent" : item.hasAttribute("data-phone-subagent-more") ? "more" : "child")).toEqual(["child", "subagent", "subagent", "subagent", "subagent", "subagent", "more"]);
      expect(subagentIds(container, '[data-phone-children="local|p"]')).toEqual(["s0", "s1", "s2", "s3", "s4"]);
      expect(list.querySelector("[data-phone-subagent-more]")!.textContent).toBe("2 more");
      expect(list.querySelector('[data-phone-subagent="s0"]')!.textContent).toContain("Explore");
      expect(list.querySelector('[data-phone-subagent="s0"] button, [data-phone-subagent-more] button')).toBeNull();
    } finally {
      await unmount();
    }
  });

  it("open a row that has no children, and an agent that names none says how many work", async () => {
    const parent = agent("p", { subagents: 2 });
    const { container, unmount } = await mount([working([parent])]);
    try {
      expect(container.querySelector('[data-phone-children-toggle="local|p"]')!.getAttribute("aria-label")).not.toContain("Child");
      await click(container, '[data-phone-children-toggle="local|p"]');
      expect(container.querySelector('[data-phone-children="local|p"] [data-phone-subagent-more]')!.textContent).toBe("2 subagents working");
    } finally {
      await unmount();
    }
  });
});

describe("a group's fold", () => {
  it("counts every top row, lists the first few and opens the rest in place with its sleeping ones named", async () => {
    const group = working(kids(3), kids(2, 3), { more_asleep: 1 });
    const { container, unmount } = await mount([group]);
    try {
      expect(container.querySelector("[data-phone-group-count]")!.textContent).toBe("5");
      expect(panes(container, '[data-phone-group="working"]')).toHaveLength(3);
      const fold = container.querySelector('[data-phone-fold="group:working"]')!;
      expect(fold.textContent).toContain("Show 2 more");
      expect(fold.textContent).toContain("1 asleep included");
      await click(container, '[data-phone-fold="group:working"]');
      expect(panes(container, '[data-phone-group="working"]')).toHaveLength(5);
      expect(container.querySelector('[data-phone-fold="group:working"]')).toBeNull();
    } finally {
      await unmount();
    }
  });

  // Operator 2026-12-22: the core sends 쉬는 중 (wire id `seen`) folded for the desktop, one from before the task rule its first few shown.
  it("stands 쉬는 중 open under the desktop's name, and folds and unfolds it whole from its head, kept on this phone", async () => {
    const sent: AgentGroup[] = [{ group: "seen", count: 4, rows: [], more: kids(4).map(top) }, { group: "seen", count: 4, rows: kids(3).map(top), more: kids(1, 3).map(top) }];
    for (const resting of sent) {
      const { container, unmount } = await mount([working([agent("w")]), resting]);
      const head = container.querySelector('[data-phone-group="seen"] h2')!;
      const fold = container.querySelector('[data-phone-fold="resting"]')!;
      try {
        expect(head.textContent).toBe("Resting4Fold");
        expect(panes(container, '[data-phone-group="seen"]')).toEqual(["local|c0", "local|c1", "local|c2", "local|c3"]);
        await click(container, '[data-phone-fold="resting"]');
        expect(head.textContent).toBe("Resting4Show");
        expect(fold.getAttribute("aria-expanded")).toBe("false");
        expect(panes(container, '[data-phone-group="seen"]')).toEqual([]);
        expect(panes(container, '[data-phone-group="working"]')).toEqual(["local|w"]);
        expect(localStorage.getItem("hide.phone.resting")).toBe("closed");
      } finally {
        await click(container, '[data-phone-fold="resting"]');
        await unmount();
      }
      expect(localStorage.getItem("hide.phone.resting")).toBeNull();
    }
  });
});

describe("the device sheet", () => {
  function Sheet({ machines }: { machines: PhoneDevice[] }) {
    const { t } = useInterfaceTranslation();
    return <HostList t={t} choose={() => undefined} machines={machines} activeRoom={"a".repeat(43)} active={{ online: true, lastSeen: null, needs: 3, working: 9 }} />;
  }

  it("draws the devices the Mac reaches set in under its row, dimmed while not connected, and a check on the one being viewed", async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    const room = "a".repeat(43);
    localStorage.setItem(HOSTS_KEY, JSON.stringify([{ room, name: "MacBook Pro", noiseKey: "b".repeat(43), credential: "credential", protocol: 2, lastSeen: null }]));
    const machines: PhoneDevice[] = [
      { device_id: "local", label: null, local: true, connected: true, needs_you: 3, working: 9 },
      { device_id: "mini", label: "Mac mini", connected: true, needs_you: 1, working: 3, link: "ssh" },
      { device_id: "ubuntu", label: "Ubuntu", connected: true, needs_you: 0, working: 0, link: "wsl" },
      // A Mac before `link`, and a paired computer: neither wears a mark.
      { device_id: "old", label: "Old box", connected: false, needs_you: 0, working: 0 },
      { device_id: "imac", label: "iMac", connected: true, needs_you: 0, working: 1, link: "peer" },
    ];
    const container = document.createElement("div");
    const root = createRoot(container);
    await act(async () => root.render(<Sheet machines={machines} />));
    try {
      const reached = container.querySelector('[data-phone-devices="true"]')!;
      const mini = reached.querySelector('[data-phone-device-row="mini"]')!;
      expect(mini.textContent).toContain("Mac mini");
      expect(mini.querySelector("[data-phone-device-link]")?.textContent).toBe("SSH");
      expect(mini.querySelector("[data-phone-counts]")?.getAttribute("data-phone-counts")).toBe("1:3");
      expect(mini.querySelector("[data-phone-counts]")?.textContent).toBe("Needs You 1 · Working 3");
      // Nothing waits and nothing works there: no number is drawn.
      expect(reached.querySelector('[data-phone-device-row="ubuntu"] [data-phone-counts]')?.textContent).toBe("");
      expect(reached.querySelector('[data-phone-device-row="ubuntu"] [data-phone-device-link]')?.textContent).toBe("WSL");
      expect(reached.querySelector('[data-phone-device-row="imac"] [data-phone-device-link]')).toBeNull();
      const old = reached.querySelector('[data-phone-device-row="old"]')!;
      expect(old.getAttribute("data-connected")).toBe("false");
      expect(old.className).toContain("opacity-(--opacity-dimmed)");
      expect(old.querySelector("[data-phone-device-link]")).toBeNull();
      expect(old.querySelector("[data-phone-counts]")).toBeNull();
      expect(old.textContent).toContain("Not connected");
      // The Mac's own row is the one being viewed: a check says so, its words to a screen reader, after its counts.
      const mac = container.querySelector('[data-phone-host="true"]')!;
      expect(mac.getAttribute("data-phone-host-viewing")).toBe("true");
      expect(mac.textContent).toContain("Viewing now");
      expect(mac.querySelector("[data-phone-counts]")?.getAttribute("data-phone-counts")).toBe("3:9");
      // Removing moved off the row: no button on it but the row itself.
      expect(container.querySelectorAll('button[aria-label="Remove computer"]')).toHaveLength(0);
      expect(container.querySelector("[data-phone-add]")?.textContent).toBe("Add device");
    } finally {
      await act(async () => root.unmount());
    }
  });
});
