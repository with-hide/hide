// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DeskJob, DeskThreadPage } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { standingSessions, ThreadFilesButton, ThreadHead, ThreadPanelToggle, threadSessions, useThreadFilesRequest, type ThreadFolder, type ThreadSession, type ThreadSessionLine } from "./desk-thread-panel";

// Expected answers are final.html ⑥⑦ (operator 2026-12-05): the thread's head is two rows as a pane's head is, the first
// the bot's face, `#n <title>`, `파일` and ✕, the second `작업공간 ↗` led by one status mark per session that still stands,
// what the sessions made, and `답글 n · <time>` at its right; the marks list each session's name and state, and a press
// on a line or on the one session's mark goes to that session.

const card = (pane: string, title: string, extra: Partial<DeskJob> = {}): DeskJob => ({
  id: `pane:${pane}`, agent_id: null, pane_id: pane, title, agent_kind: "claude", project: { workspace_id: "w", label: "w" }, location: { kind: "checkout", label: "main" },
  state: "open", activity: "working", queue_position: null, now: null, plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
  reason: null, failure: null, ask: null, mark: null, mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: 0, read: true, mission: null, workers: [],
  ...extra,
});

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

const session = (pane: string, title: string, extra: Partial<DeskJob> = {}): ThreadSession => ({ job: `j-${pane}`, pane, card: card(pane, title, extra) });

type DesktopProps = Extract<Parameters<typeof ThreadHead>[0], { panel: unknown }>;
type PhoneProps = Extract<Parameters<typeof ThreadHead>[0], { size: "phone" }>;

async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider>{node}</TooltipProvider>));
  return host;
}

async function head(props: Partial<DesktopProps> = {}) {
  return render(<ThreadHead thread={11} title="나 세금떄문에.. 지금 절세할수있는거" panel={<span data-panel="true" />} chips={null} workspace={null} files={null} onClose={() => undefined} {...props} />);
}

const part = (node: Element) => (node.matches("[data-panel]") ? "panel" : node.matches("[data-files]") ? "files" : node.matches("[data-desk-thread-title]") ? `title:${node.textContent}` : node.matches("[data-desk-thread-chips]") ? `chips:${node.children.length}` : node.matches("[data-desk-thread-workspace]") ? "workspace" : node.matches("[data-desk-thread-close]") ? "close" : node.tagName);

it("is one row in the window: the panel toggle and 파일 at its left end, #n and title, the chips, 작업공간 ↗ and ✕", async () => {
  const closed: string[] = [];
  const host = await head({ workspace: { lines: [], onOpen: () => undefined, onSession: () => undefined }, chips: <span data-chip="true" />, files: <span data-files="true" />, onClose: () => closed.push("closed") });
  const rows = [...host.querySelectorAll<HTMLElement>("[data-desk-thread-head-row]")];
  expect(rows).toHaveLength(1);
  expect([...rows[0]!.children].map(part)).toEqual(["panel", "files", "title:#11 나 세금떄문에.. 지금 절세할수있는거", "chips:1", "workspace", "close"]);
  // No views chip and no replies line: the list holds the Views, and the head is one row.
  expect(host.querySelector("[data-desk-views], [data-desk-thread-replies-at]")).toBeNull();
  await act(async () => host.querySelector<HTMLElement>("[data-desk-thread-close]")!.click());
  expect(closed).toEqual(["closed"]);
});

it("keeps the phone's two rows: ‹, the face, #n and title, 파일; then 작업공간 ↗, what was made and 답글 n · time", async () => {
  const props: PhoneProps = { size: "phone", thread: 11, title: "나 세금떄문에.. 지금 절세할수있는거", face: <span data-face="true" />, replies: 53, at: Date.now() - 17 * 3_600_000, workspace: { lines: [], onOpen: () => undefined, onSession: () => undefined }, made: <span data-made="true" />, files: <span data-files="true" />, onClose: () => undefined };
  const host = await render(<ThreadHead {...props} />);
  const [first, second] = [...host.querySelectorAll<HTMLElement>("[data-desk-thread-head-row]")];
  expect([...first!.children].map((node) => (node.matches("[data-face]") ? "face" : node.matches("[data-desk-thread-close]") ? "back" : part(node)))).toEqual(["back", "face", "title:#11 나 세금떄문에.. 지금 절세할수있는거", "files"]);
  expect(second!.firstElementChild?.matches("[data-desk-thread-workspace]")).toBe(true);
  expect(second!.querySelector("[data-made]")).not.toBeNull();
  expect(second!.lastElementChild?.textContent).toBe("Replies 53·17h");
});

it("draws the panel toggle with the list's count, PanelLeftOpen or PanelLeftClose, and the orange dot over the green one", async () => {
  const toggled: string[] = [];
  const closed = await render(<ThreadPanelToggle open={false} count={14} asks unseen chord="⌘E" onToggle={() => toggled.push("toggle")} />);
  const button = closed.querySelector<HTMLElement>("[data-desk-thread-toggle]")!;
  expect(button.dataset.deskThreadToggle).toBe("closed");
  expect(button.textContent).toBe("14");
  expect(button.querySelector(".lucide-panel-left-open")).not.toBeNull();
  expect(button.dataset.deskThreadToggleDot).toBe("turn");
  await act(async () => button.click());
  expect(toggled).toEqual(["toggle"]);
  const open = await render(<ThreadPanelToggle open count={3} asks={false} unseen chord="⌘E" onToggle={() => undefined} />);
  const shown = open.querySelector<HTMLElement>("[data-desk-thread-toggle]")!;
  expect(shown.getAttribute("aria-expanded")).toBe("true");
  expect(shown.querySelector(".lucide-panel-left-close")).not.toBeNull();
  expect(shown.dataset.deskThreadToggleDot).toBe("look");
  const quiet = await render(<ThreadPanelToggle open={false} count={2} asks={false} unseen={false} chord="⌘E" onToggle={() => undefined} />);
  expect(quiet.querySelector<HTMLElement>("[data-desk-thread-toggle]")!.dataset.deskThreadToggleDot).toBeUndefined();
});

it("leads 작업공간 ↗ with a mark per session, lists each by name and state, and goes to the session pressed", async () => {
  const pressed: string[] = [];
  const lines: ThreadSessionLine[] = [
    { session: session("p1", "tax-saving-2026", { mark: "quiet" }), name: "tax-saving-2026", words: "Resting" },
    { session: session("p2", "tax-saving-2026-b", { mark: "turn" }), name: "tax-saving-2026-b", words: "Waiting on you" },
    { session: session("p3", "tax-calendar-2026", { mark: "asleep" }), name: "tax-calendar-2026", words: "Asleep" },
  ];
  const host = await head({ workspace: { lines, onOpen: () => pressed.push("workspace"), onSession: (one) => pressed.push(one.pane!) } });
  const marks = host.querySelector<HTMLElement>("[data-desk-thread-workspace-marks]")!;
  expect([...marks.querySelectorAll("[data-mark]")].map((mark) => mark.getAttribute("data-mark"))).toEqual(["quiet", "turn", "asleep"]);
  expect(marks.getAttribute("aria-label")).toBe("3 sessions, 0 working: tax-saving-2026 · Resting, tax-saving-2026-b · Waiting on you, tax-calendar-2026 · Asleep");
  await act(async () => host.querySelector<HTMLElement>("[data-desk-thread-workspace-open]")!.click());
  expect(pressed).toEqual(["workspace"]);
  // Several sessions: the marks pressed open the list rather than picking one.
  await act(async () => marks.click());
  expect(pressed).toEqual(["workspace"]);
  const listed = [...document.body.querySelectorAll<HTMLElement>("[data-desk-thread-session]")];
  expect(listed.map((line) => [line.querySelector("[data-mark]")?.getAttribute("data-mark"), line.textContent])).toEqual([["quiet", "tax-saving-2026Resting"], ["turn", "tax-saving-2026-bWaiting on you"], ["asleep", "tax-calendar-2026Asleep"]]);
  await act(async () => listed[1]!.click());
  expect(pressed).toEqual(["workspace", "p2"]);
});

it("goes straight to the one session there is when its mark is pressed, and draws no marks with none standing", async () => {
  const pressed: string[] = [];
  const one = await head({ workspace: { lines: [{ session: session("p1", "only", { mark: "going" }), name: "only", words: "" }], onOpen: () => undefined, onSession: (s) => pressed.push(s.pane!) } });
  await act(async () => one.querySelector<HTMLElement>("[data-desk-thread-workspace-marks]")!.click());
  expect(pressed).toEqual(["p1"]);
  const none = await head({ workspace: { lines: [], onOpen: () => undefined, onSession: () => undefined } });
  expect(none.querySelector("[data-desk-thread-workspace-marks]")).toBeNull();
  expect(none.querySelector("[data-desk-thread-workspace-open]")).not.toBeNull();
});

it("keeps every session the thread started, in order, and counts as standing only those with a pane and an open card", () => {
  const sessions = threadSessions({ spawned: [{ job_id: "a", pane_id: "p1", card: null }, { job_id: "b", pane_id: null, card: null }, { job_id: "c", pane_id: "p3", card: card("p3", "closed", { state: "closed" }) }] } as unknown as DeskThreadPage, { a: card("p9", "moved") });
  expect(sessions.map((one) => [one.job, one.pane])).toEqual([["a", "p9"], ["b", null], ["c", "p3"]]);
  expect(standingSessions(sessions).map((one) => one.job)).toEqual(["a"]);
});

// Doop 12-04 ⑨, 3; mission-152: a thread's 파일, on its head row and at its list column head's right end (`back`), acts
// by the thread's one rule (`onPress`, `threadFilesPress`): a press, or ⇧⌘E (`request`), opens or closes a project at
// once, and with several and none remembered first opens `Open file tree`, one row per project. Drawn as the head row
// draws it: the chord heard above the button, which a thread with no project does not draw there.
function FilesRow({ folders, request, press, onPick, back = false, shown = null, remembered = null }: { folders: ThreadFolder[]; request: number; press: () => boolean; onPick: (project: string) => void; back?: boolean; shown?: string | null; remembered?: string | null }) {
  const { picking, onPicking } = useThreadFilesRequest(request, press);
  return folders.length > 0 || back ? <ThreadFilesButton back={back} folders={folders} shown={shown} remembered={remembered} chord={null} picking={picking} onPicking={onPicking} onPress={press} onPick={onPick} /> : null;
}
async function files(folders: ThreadFolder[], log: string[], request = 0, more: { back?: boolean; asks?: boolean; shown?: string | null; remembered?: string | null } = {}) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  const press = () => { log.push("press"); return more.asks === true; };
  const pick = (id: string) => void log.push(`pick ${id}`);
  const draw = (count: number) => root.render(<TooltipProvider><FilesRow folders={folders} request={count} press={press} onPick={pick} back={more.back} shown={more.shown} remembered={more.remembered} /></TooltipProvider>);
  await act(async () => draw(request));
  return { press: (count: number) => act(async () => draw(count)) };
}
const APP: ThreadFolder = { id: "ws-app", label: "app", path: "/repo/app" };
const DOCS: ThreadFolder = { id: "ws-docs", label: "docs", path: "/repo/docs" };

it("presses a thread's one project's 파일 with a click or the chord, and opens the pick of several only when the rule asks for it", async () => {
  const log: string[] = [];
  const one = await files([APP], log, 4);
  expect(log, "a request made before it stood presses nothing").toEqual([]);
  await act(async () => document.querySelector<HTMLElement>("[data-desk-thread-files]")!.click());
  await one.press(5);
  expect(log).toEqual(["press", "press"]);
  document.body.innerHTML = "";
  // Several with one remembered: the press opens it, and no menu.
  log.length = 0;
  const remembered = await files([APP, DOCS], log, 0, { remembered: "ws-docs" });
  await remembered.press(1);
  expect(log).toEqual(["press"]);
  expect(document.querySelector("[data-desk-thread-folder]")).toBeNull();
  document.body.innerHTML = "";
  // Several and none remembered: the rule asks for the pick, one row per project, and a row opens its project.
  log.length = 0;
  const several = await files([APP, DOCS], log, 0, { asks: true });
  await several.press(1);
  expect(Array.from(document.querySelectorAll<HTMLElement>("[data-desk-thread-folder]")).map((row) => row.textContent)).toEqual(["app/repo/app", "docs/repo/docs"]);
  await act(async () => document.querySelector<HTMLElement>('[data-desk-thread-folder="ws-docs"]')!.click());
  expect(log).toEqual(["press", "pick ws-docs"]);
  // One project's 파일 is a toggle and says so; several's is a menu's trigger, which says it is open instead.
  const trigger = document.querySelector<HTMLElement>('[data-desk-thread-files="2"]')!;
  expect([trigger.hasAttribute("aria-pressed"), trigger.getAttribute("aria-expanded")]).toEqual([false, "false"]);
});

it("draws the list column head's 파일 dimmed and pressing nothing for a thread with no project, and the list icon while the tree stands", async () => {
  const log: string[] = [];
  await files([], log, 0, { back: true });
  const off = document.querySelector<HTMLElement>("[data-desk-thread-files]")!;
  expect([off.getAttribute("aria-disabled"), off.dataset.listFiles]).toEqual(["true", "off"]);
  await act(async () => off.click());
  expect(log, "a dimmed 파일 presses nothing").toEqual([]);
  document.body.innerHTML = "";
  await files([APP], log, 0, { back: true, shown: "ws-app" });
  const back = document.querySelector<HTMLElement>("[data-desk-thread-files]")!;
  expect([back.dataset.listFiles, back.getAttribute("aria-label")]).toEqual(["tree", "Back to the list"]);
  await act(async () => back.click());
  expect(log).toEqual(["press"]);
});

// PRD bot-thread-analysis B1, B2: the head names the thread by Hide AI's title, and its first post shows on the
// title's hover, its start and `…` when the row holds only part of it.
it("shows the first post on the title's hover, the title on the head", async () => {
  vi.useFakeTimers();
  try {
    const host = await head({ title: "봇 스레드 대화분석", post: "세션처럼 봇 스레드에도 같은 분석을 붙여 줘\n목차는 빼고…" });
    const title = host.querySelector<HTMLElement>("[data-desk-thread-title]")!;
    expect(title.textContent).toBe("#11 봇 스레드 대화분석");
    await act(async () => { title.dispatchEvent(new MouseEvent("pointermove", { bubbles: true })); vi.advanceTimersByTime(1_000); });
    const hint = document.querySelector<HTMLElement>("[data-thread-post-hint]")!;
    expect(hint.textContent).toBe("First post세션처럼 봇 스레드에도 같은 분석을 붙여 줘\n목차는 빼고…");
  } finally { vi.useRealTimers(); }
});

it("keeps the title's own hint while the row holds no words of its post", async () => {
  vi.useFakeTimers();
  try {
    const host = await head({ title: "봇 스레드 대화분석", post: null });
    const title = host.querySelector<HTMLElement>("[data-desk-thread-title]")!;
    await act(async () => { title.dispatchEvent(new MouseEvent("pointermove", { bubbles: true })); vi.advanceTimersByTime(1_000); });
    expect(document.querySelector("[data-thread-post-hint]")).toBeNull();
    expect(document.querySelector("[role=tooltip]")?.textContent).toBe("#11 봇 스레드 대화분석");
  } finally { vi.useRealTimers(); }
});
