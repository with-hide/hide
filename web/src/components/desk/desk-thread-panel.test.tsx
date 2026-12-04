// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskJob, DeskMission } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { useShellStore } from "../../store";
import { ThreadFilesButton, ThreadTabStrip, useThreadFilesRequest, type ThreadFolder, type ThreadSessionTab } from "./desk-thread-panel";

// Expected answers are PRD Hide Bot 2 B39 and B48 (drawing tabs.html): `답글 n` stands outside the row that slides, every
// session tab is in that row with none folded away, and a Conductor's tab leads with the mission mark in place of its
// agent's, its turn mark kept, while another session's tab keeps its agent's.

const card = (pane: string, title: string, extra: Partial<DeskJob> = {}): DeskJob => ({
  id: `pane:${pane}`, agent_id: null, pane_id: pane, title, agent_kind: "claude", project: { workspace_id: "w", label: "w" }, location: { kind: "checkout", label: "main" },
  state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: true, mission: null, workers: [],
  ...extra,
});
const MISSION: DeskMission = { id: "mission-126", title: "1.3.1 릴리스", status: "running", done: 1, total: 4, turn: "decision", delay: null };

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function strip(tabs: ThreadSessionTab[], onClose: () => void = () => undefined) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><ThreadTabStrip thread={7} replies={3} tabs={tabs} active="j8" onReplies={() => undefined} onSession={() => undefined} onClose={onClose} /></TooltipProvider>));
  return host;
}

it("keeps 답글 n outside the sliding row, lists every session tab in it, and marks a Conductor's tab with its mission (B39, B48)", async () => {
  const tabs: ThreadSessionTab[] = Array.from({ length: 9 }, (_, at) => ({ job: `j${at}`, pane: `p${at}`, card: card(`p${at}`, `세션 ${at}`) }));
  tabs[0] = { job: "conductor", pane: "c1", card: card("c1", "Conductor", { mission: MISSION, mark: "turn", read: false }) };
  await strip(tabs);

  const slide = document.querySelector<HTMLElement>("[data-desk-thread-slide]")!;
  expect(slide.querySelector("[data-desk-thread-tab='replies']")).toBeNull();
  expect([...slide.querySelectorAll<HTMLElement>("[data-desk-thread-tab]")].map((tab) => tab.dataset.deskThreadTab)).toEqual(tabs.map((tab) => tab.job));
  const conductor = slide.querySelector<HTMLElement>("[data-desk-thread-tab='conductor']")!;
  expect(conductor.querySelector("[data-desk-thread-tab-mission]")?.getAttribute("data-desk-thread-tab-mission")).toBe("mission-126");
  expect(conductor.querySelector("[data-agent-mark]")).toBeNull();
  expect(conductor.querySelector("[data-mark]")).not.toBeNull();
  // Operator 2026-12-04: the unread dot first, as a thread row's, then a Workspace tab's order, the status mark, the
  // mission mark and the title, with nothing after it.
  const order = (tab: HTMLElement) => [...tab.querySelectorAll<HTMLElement>("[data-desk-thread-tab-new], [data-mark], [data-desk-thread-tab-mission], [data-agent-mark], .truncate")].map((part) => (part.matches("[data-desk-thread-tab-new]") ? "unread" : part.matches("[data-mark]") ? "status" : part.matches("[data-desk-thread-tab-mission]") ? "mission" : part.matches("[data-agent-mark]") ? "agent" : "title"));
  expect(order(conductor)).toEqual(["unread", "status", "mission", "title"]);
  const other = slide.querySelector<HTMLElement>("[data-desk-thread-tab='j1']")!;
  expect(other.querySelector("[data-desk-thread-tab-mission]")).toBeNull();
  expect(other.querySelector("[data-agent-mark]")).not.toBeNull();
});

// Doop page `봇 스레드 위쪽 정리 (12-04)`, frame ⑦: the strip is the thread's whole top, its ✕ at the strip's right end.
it("is the thread's top with its ✕ after the sliding tabs, and no line above it naming the bot, its agent or its model", async () => {
  const closed: string[] = [];
  const host = await strip([{ job: "j8", pane: "p8", card: card("p8", "세션") }], () => closed.push("closed"));
  const top = host.querySelector<HTMLElement>("[data-desk-thread-top='7']")!;
  expect(top.firstElementChild).toBe(top.querySelector("[role=tablist]"));
  const close = top.lastElementChild as HTMLElement;
  expect(close.dataset.deskThreadClose).toBe("true");
  expect(top.querySelector("[data-desk-thread-slide]")!.compareDocumentPosition(close) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(host.querySelector("[data-desk-thread-head], [data-desk-thread-agent], [data-desk-thread-model]")).toBeNull();
  await act(async () => close.click());
  expect(closed).toEqual(["closed"]);
});

// Doop 12-04 ⑨, 3: the replies tab's 파일 toggles its one project's folder; with several a press, or ⇧⌘E (`request`),
// first opens `Open file tree`, one row per project. Drawn as the replies tab's row draws it: the chord heard above the
// button, which a thread with no project does not draw.
function FilesRow({ folders, request, onToggle }: { folders: ThreadFolder[]; request: number; onToggle: (project: string) => void }) {
  const { picking, onPicking } = useThreadFilesRequest(request, folders, onToggle);
  return folders.length > 0 ? <ThreadFilesButton folders={folders} shown={null} chord={null} picking={picking} onPicking={onPicking} onToggle={onToggle} /> : null;
}
async function files(folders: ThreadFolder[], toggled: string[], request = 0) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  const toggle = (id: string) => void toggled.push(id);
  const draw = (count: number) => root.render(<TooltipProvider><FilesRow folders={folders} request={count} onToggle={toggle} /></TooltipProvider>);
  await act(async () => draw(request));
  return { press: (count: number) => act(async () => draw(count)) };
}
const APP: ThreadFolder = { id: "ws-app", label: "app", path: "/repo/app" };
const DOCS: ThreadFolder = { id: "ws-docs", label: "docs", path: "/repo/docs" };

it("toggles a thread's one project's folder with a press or the chord, and asks which of several first", async () => {
  const toggled: string[] = [];
  const one = await files([APP], toggled, 4);
  expect(toggled, "a request made before it stood presses nothing").toEqual([]);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-thread-files]")!.click());
  await one.press(5);
  expect(toggled).toEqual(["ws-app", "ws-app"]);
  document.body.innerHTML = "";
  const several = await files([APP, DOCS], toggled);
  await several.press(1);
  expect(Array.from(document.querySelectorAll<HTMLElement>("[data-desk-thread-folder]")).map((row) => row.textContent)).toEqual(["app/repo/app", "docs/repo/docs"]);
  await act(async () => document.querySelector<HTMLElement>('[data-desk-thread-folder="ws-docs"]')!.click());
  expect(toggled).toEqual(["ws-app", "ws-app", "ws-docs"]);
  // One project's 파일 is a toggle and says so; several's is a menu's trigger, which says it is open instead.
  const trigger = document.querySelector<HTMLElement>('[data-desk-thread-files="2"]')!;
  expect([trigger.hasAttribute("aria-pressed"), trigger.getAttribute("aria-expanded")]).toEqual([false, "false"]);
});

it("leaves a diagnostic for the chord on a thread with no project, which draws no 파일", async () => {
  const saved = useShellStore.getState();
  const notes: string[] = [];
  useShellStore.setState({ noteDiagnostic: (message: string) => void notes.push(message) });
  try {
    const toggled: string[] = [];
    const none = await files([], toggled);
    expect(document.querySelector("[data-desk-thread-files]")).toBeNull();
    await none.press(1);
    expect([toggled, notes]).toEqual([[], ["desk files: the thread's replies list no project's folder"]]);
  } finally {
    useShellStore.setState(saved, true);
  }
});
