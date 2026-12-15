// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { clientI18n } from "../i18n/translator";
import type { AgentRow } from "../snapshot";
import { legacyAgentRow } from "../../test/legacyAgentRow";
import { useShellStore } from "../store";
import { SidebarAgentRow, type AgentRowMenu, type SidebarTreeSlot } from "./sidebar-agent-row";
import { TooltipProvider } from "./ui/tooltip";

// The sidebar's one session row (mission-132, final.html ②): three lines, the title, the mission chip and the
// time, then the question in 내 차례 or the result in 읽을 것 and nothing otherwise, then the project and the
// chips; inside the project tree the project is left out, since the rows above say it.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
afterEach(async () => {
  await clientI18n.changeLanguage("en");
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const MENU: AgentRowMenu = { items: () => [], onSelect: () => {}, rename: () => {} };
const PLACE = "herdr-ide › prd/rows";

function agent(id: string, patch: Parameters<typeof legacyAgentRow>[0]): AgentRow {
  return legacyAgentRow({ id, pane_id: id, identity_label: "봇 스레드 정리·hook 적용 미션", agent_kind: "claude", group: "working", status_code: "working", activity: "working", detail: null, changed_at_unix_ms: null, emphasized: false, unread: false, demand: "none", last_prompt_at_unix_ms: Date.now() - 44 * 60_000, ...patch });
}

const asking = () => {
  const row = agent("ask", { group: "needs_you", status_code: "question", demand: "question", activity: "stopped", detail: "릴리스 페이지를 확인하고 릴리스를 시작하세요", unread: true, emphasized: true });
  return { ...row, state: { ...row.state, ask: { verb: "answer" as const, what: "릴리스 페이지를 확인하고 릴리스를 시작하세요", more: 0 } } };
};

async function render(row: AgentRow, over: { place?: string | null; device?: string | null; tree?: SidebarTreeSlot | null; ask?: boolean; onOpenMission?: (id: string) => void } = {}) {
  await clientI18n.changeLanguage("ko");
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(
    <TooltipProvider><ul>
      <SidebarAgentRow agent={row} device={over.device ?? null} place={over.place === undefined ? PLACE : over.place} depth={0} tree={over.tree ?? null} ask={over.ask ?? false} selected={false} onOpen={() => {}} onOpenPullRequest={() => {}} onOpenMission={over.onOpenMission} inset="0" menu={MENU} />
    </ul></TooltipProvider>,
  ));
  const lines = {
    head: container.querySelector("[data-session-row-head]"),
    detail: container.querySelector("[data-session-row-detail]"),
    foot: container.querySelector("[data-session-row-foot]"),
  };
  return { container, lines, unmount: () => act(async () => root.unmount()) };
}

it("draws a 내 차례 row as the title and time, the question, then the project and the chips, so the project never pushes the title out", async () => {
  const { lines, unmount } = await render(asking(), { ask: true, device: "mini" });
  try {
    expect(lines.head?.textContent).toBe("봇 스레드 정리·hook 적용 미션44분");
    expect(lines.head?.querySelector("[data-agent-place], [data-device-chip]")).toBeNull();
    expect(lines.detail?.textContent).toContain("릴리스 페이지를 확인하고 릴리스를 시작하세요");
    expect(lines.foot?.querySelector("[data-agent-place]")?.textContent).toBe("herdr-ide");
    expect(lines.foot?.querySelector('[data-device-chip="mini"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("draws a 읽을 것 row's result on its second line, and a working row with none", async () => {
  const done = await render(agent("done", { group: "done", status_code: "done", activity: "stopped", detail: "PR #41 올림", unread: true }));
  try {
    expect(done.lines.detail?.textContent).toContain("PR #41 올림");
    expect(done.lines.foot?.textContent).toBe("herdr-ide");
  } finally {
    await done.unmount();
  }
  // A working row's sentence is the core's `waiting` line (`agentRow.ts`, LineMode), which the row keeps to its hover.
  const busy = agent("work", { detail: "파서 고치는 중" });
  const working = await render({ ...busy, state: { ...busy.state, line: { text: "파서 고치는 중", mode: "waiting", tone: { kind: "subtle", read: false } } } });
  try {
    expect(working.lines.detail).toBeNull();
    expect(working.lines.foot?.textContent).toBe("herdr-ide");
  } finally {
    await working.unmount();
  }
});

it("leaves the project out inside the project tree, where the row is indented instead, and keeps the question", async () => {
  const tree: SidebarTreeSlot = { place: { depth: 0, last: true, rails: [] }, open: null, onToggle: () => {}, fold: "0", popover: null };
  const { container, lines, unmount } = await render(asking(), { place: null, tree });
  try {
    expect(lines.head?.textContent).toBe("봇 스레드 정리·hook 적용 미션44분");
    expect(lines.detail?.textContent).toContain("릴리스 페이지를 확인하고 릴리스를 시작하세요");
    expect(lines.foot).toBeNull();
    expect(container.querySelector("[data-agent-place]")).toBeNull();
  } finally {
    await unmount();
  }
});

// Operator decision 2026-12-06: rows stand 8 apart, 4 above and below each, so a three-line row never reads as one block with the next.
it("pads every row by the xs spacing step above and below, through the one row part", async () => {
  const { container, unmount } = await render(agent("work", {}));
  try {
    const body = container.querySelector("[data-session-row-body]")!;
    expect(body.className).toMatch(/\bpy-xs\b/);
    expect(container.querySelector("li")!.className).not.toMatch(/\bpy-xs\b/);
  } finally {
    await unmount();
  }
});

// Operator decision 2026-12-06: a Conductor's mission chip stands on line one beside the time, as before the three lines,
// in the tree and in a raised list alike; line three keeps the project and the other chips.
it("draws a Conductor's mission chip on its first line, before the time, and leaves it off the third", async () => {
  const saved = useShellStore.getState();
  const mission = { id: "mission-15", title: "봇 베타", status: "running", device_id: "local", conductor: { pane_id: "lead", session: null }, nodes: [], closed_at_unix_ms: null };
  useShellStore.setState({ rest: { missions: { items: [mission], failed: null } } as never });
  const tree: SidebarTreeSlot = { place: { depth: 0, last: true, rails: [] }, open: null, onToggle: () => {}, fold: "0", popover: null };
  try {
    for (const over of [{}, { place: null, tree }]) {
      const { lines, unmount } = await render(agent("lead", {}), { ...over, onOpenMission: () => {} });
      try {
        const head = [...lines.head!.querySelectorAll("[data-mission-chip], [data-agent-elapsed]")].map((part) => part.hasAttribute("data-mission-chip") ? "chip" : "time");
        expect(head).toEqual(["chip", "time"]);
        expect(lines.foot?.querySelector("[data-mission-chip]") ?? null).toBeNull();
      } finally {
        await unmount();
      }
    }
  } finally {
    useShellStore.setState(saved, true);
  }
});

it("keeps a former handoff's own mark even with an old thread destination", async () => {
  const saved = useShellStore.getState();
  const planner = { id: "planner", name: "Planner", default: false, look: { animal: "owl", color: "teal" }, photo: null };
  useShellStore.setState({ desk: { settings: { enabled: true }, bots: [planner] } as never });
  const { container, unmount } = await render({ ...agent("former", {}), ...{ opens: { bot: "planner", thread: 7 } } });
  try {
    expect(container.querySelector("[data-agent-status-mark]")).not.toBeNull();
    expect(container.querySelector("[data-bot-face]")).toBeNull();
  } finally {
    await unmount();
    useShellStore.setState(saved, true);
  }
});
