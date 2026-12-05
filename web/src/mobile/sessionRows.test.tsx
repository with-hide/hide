// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { legacyAgentRow } from "../../test/legacyAgentRow";
import { SidebarAgentRow, type AgentRowMenu } from "../components/sidebar-agent-row";
import { TooltipProvider } from "../components/ui/tooltip";
import { clientI18n } from "../i18n/translator";
import type { AgentRow, SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { App } from "./App";
import type { PhoneAgent } from "./protocol";
import { patch, usePhone } from "./store";

// The phone's session row is the desktop's row part (mission-131, operator decision 2026-12-05): the same session put in the
// sidebar's row and in the phone's list reads the same, the status mark and the agent's logo, the title and the time, the
// question or the result on line two by the desktop's rule (none while it works), and the project on line three.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
const phoneInitial = usePhone.getState();
const shellInitial = useShellStore.getState();
afterEach(async () => {
  usePhone.setState(phoneInitial, true);
  useShellStore.setState(shellInitial, true);
  await clientI18n.changeLanguage("en");
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const MENU: AgentRowMenu = { items: () => [], onSelect: () => {}, rename: () => {} };
const PROJECT = "herdr-ide";

/** One session as both lists carry it: what it is, and the line the core says of it. */
type Session = { pane: string; kind: string; group: "needs_you" | "done" | "working"; mark: "turn" | "done" | "going"; status: "question" | "done" | "working"; line: string; mode: "request" | "news" | "waiting" };

const SESSIONS: Session[] = [
  { pane: "ask", kind: "codex", group: "needs_you", mark: "turn", status: "question", line: "배포 전에 테스트를 다시 돌릴까요?", mode: "request" },
  { pane: "read", kind: "claude", group: "done", mark: "done", status: "done", line: "PR #41 올림", mode: "news" },
  { pane: "work", kind: "claude", group: "working", mark: "going", status: "working", line: "파서 고치는 중", mode: "waiting" },
];

function desktopRow(session: Session): AgentRow {
  const working = session.group === "working";
  const row = legacyAgentRow({
    id: session.pane, pane_id: session.pane, identity_label: `작업 ${session.pane}`, agent_kind: session.kind, group: session.group, mark: session.mark, status_code: session.status,
    activity: working ? "working" : "stopped", demand: session.status === "question" ? "question" : "none", unread: session.group === "done", emphasized: !working,
    detail: session.line, changed_at_unix_ms: null, last_prompt_at_unix_ms: Date.now() - 5 * 60_000,
  });
  return { ...row, state: { ...row.state, line: { text: session.line, mode: session.mode, tone: { kind: session.mode === "request" ? "warning" : session.mode === "news" ? "news" : "subtle", read: false } } } };
}

function phoneRow(session: Session): PhoneAgent {
  const working = session.group === "working";
  return {
    device_id: "local", pane_id: session.pane, root_pane_id: session.pane, group: session.group, mark: session.mark, wait: null, descendants_working: 0, agent_kind: session.kind,
    title: `작업 ${session.pane}`, place: `${PROJECT} · main`, project: PROJECT, device_label: null, changed_at_unix_ms: Date.now() - 5 * 60_000, working,
    line: { text: session.line, mode: session.mode, tone: session.mode === "request" ? "warning" : session.mode === "news" ? "news" : "subtle" },
    status_code: session.status, demand: session.status === "question" ? "question" : "none", emphasized: !working, holds_notification: session.group === "needs_you",
  };
}

/** What a row's part shows: the status mark's state, the logo, and the text of each line. */
function read(row: Element) {
  const body = row.querySelector("[data-session-row-body]")!;
  return {
    size: body.getAttribute("data-session-row-body"),
    logo: body.querySelector("[data-agent-mark]")?.getAttribute("data-agent-mark") ?? null,
    detail: body.querySelector("[data-session-row-detail]")?.textContent?.replace(/\s+/g, " ").trim() ?? null,
    project: body.querySelector("[data-session-row-foot]")?.textContent ?? null,
  };
}

async function desktop(session: Session) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(
    <TooltipProvider><ul>
      <SidebarAgentRow agent={desktopRow(session)} device={null} place={`${PROJECT} › main`} depth={0} selected={false} onOpen={() => {}} onOpenPullRequest={() => {}} inset="0" menu={MENU} />
    </ul></TooltipProvider>,
  ));
  const row = container.querySelector("li")!;
  const shown = { ...read(row), mark: row.querySelector("[data-agent-status-mark]")!.getAttribute("data-agent-status-mark") };
  await act(async () => root.unmount());
  return shown;
}

it("draws the same session in the phone's list as the desktop's row draws it, the logo, the three lines and line two's rule", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  // The desktop shows logos (View › agent logos), the operator's mode; the phone always draws the logo.
  useShellStore.setState({ rest: { ui_state: { agent_logo_mode: "shown" } } as SnapshotRest });
  const rows = SESSIONS.map((session) => ({ kind: "agent" as const, ...phoneRow(session) }));
  patch({ screen: "app", tab: "agents", groups: (["needs_you", "done", "working"] as const).map((group) => ({ group, count: 1, rows: rows.filter((row) => row.group === group) })) });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<App />));
  try {
    for (const session of SESSIONS) {
      // 작업 중 stands on the 에이전트 tab, 내 차례 and 읽을 것 on 알림 (mission-131).
      await act(async () => patch({ tab: session.group === "working" ? "agents" : "attention" }));
      const phoneItem = container.querySelector(`[data-phone-row="local|${session.pane}"]`)!;
      const phone = { ...read(phoneItem), mark: phoneItem.querySelector("[data-phone-mark]")!.getAttribute("data-phone-mark") };
      const desk = await desktop(session);
      expect(desk.size).toBe("row");
      expect(phone.size).toBe("phone");
      expect(phone.mark).toBe(desk.mark);
      expect(phone.logo).toBe(desk.logo);
      expect(phone.logo).not.toBeNull();
      expect(phone.detail).toBe(desk.detail);
      expect(phone.project).toBe(PROJECT);
      expect(desk.project).toBe(PROJECT);
    }
    // Line two is the question or the result, and a working row has none, its sentence being its detail's.
    await act(async () => patch({ tab: "attention" }));
    const detail = (pane: string) => container.querySelector(`[data-phone-row="local|${pane}"] [data-session-row-detail]`)?.textContent ?? null;
    expect(detail("ask")).toContain("배포 전에 테스트를 다시 돌릴까요?");
    expect(detail("read")).toContain("PR #41 올림");
    await act(async () => patch({ tab: "agents" }));
    expect(container.querySelector('[data-phone-row="local|work"]')).not.toBeNull();
    expect(detail("work")).toBeNull();
  } finally {
    await act(async () => root.unmount());
  }
});
