// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { clientI18n } from "./i18n/translator";
import { BacklogItemPanel } from "./BacklogTab";
import { emptyScope } from "../test/legacyAgentScope";
import { MissedRow } from "./SessionRecord";
import type { BacklogOrigin, DeskSection, MissedWork, SessionWorkSummary, SnapshotRest, ThreadSource, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";

// PRD bot-thread-analysis D-08, D-09, D-11, D-14, B9-B13, B17 (Doop IU3tK-WzHi "최종 ②", 놓친 것): a Hide Bot thread's
// missed line sits in 개요 백로그's 놓친 것 as a session's does, named by the thread chip (the bot's face and
// `<bot name> #n`) where a session's names its session; the chip opens the thread at the message its turn answered,
// `백로그에 추가` goes to the project whose list holds it, `무시하기` puts it away, and a deleted thread dims the chip.

const LOCAL = "node";
const rest = { navigator: { devices: [{ id: LOCAL, kind: "local", label: "Mac" }] } } as unknown as SnapshotRest;
const desk = { settings: { enabled: true }, bots: [{ id: "jekyll", default: false, name: "지킬", look: { animal: "fox", color: "teal" }, photo: null }] } as unknown as DeskSection;
const home = { id: "/work/herdr-ide", device_id: LOCAL, label: "herdr-ide", path: "/work/herdr-ide", checkouts: [], tasks: { source: { kind: "local" } } } as unknown as Workspace;

const line = (over: Partial<MissedWork> = {}): MissedWork => ({ id: "m1", kind: "follow_up", text: "앱 tray 동작을 실제 앱에서 확인", status: "open", at_unix_ms: 1, turn_offset: 12, issue_repository: null, issue_number: null, backlog_key: null, creating: false, ...over });
const owner = (thread: ThreadSource | undefined): SessionWorkSummary => ({
  session: thread ? { device_id: LOCAL, agent: "hide-bot", session_id: String(thread.number) } : { device_id: LOCAL, agent: "claude", session_id: "s1" },
  title: thread ? "봇 스레드 대화분석" : "입력창 정리 세션", fallback_title: "", native_title: null, manual_title: null, cwd: null, ended_at_unix_ms: null, open_missed: 1, subtree_open_missed: 1, missed: [line()],
  ...(thread ? { thread } : {}),
});

let container: HTMLDivElement;
let root: Root;
let events: Parameters<DispatchFn>[0][];
let saved: ReturnType<typeof useShellStore.getState>;
let savedUi: ReturnType<typeof useUiStore.getState>;

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  saved = useShellStore.getState();
  savedUi = useUiStore.getState();
  useShellStore.setState({ rest, desk, agents: [] });
  events = [];
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => { await clientI18n.changeLanguage("en"); });
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  useShellStore.setState(saved, true);
  useUiStore.setState(savedUi, true);
  vi.unstubAllGlobals();
});

async function draw(record: SessionWorkSummary, missed = line()) {
  const actions = createActions((event) => { events.push(event); return true; });
  await act(async () => root.render(<TooltipProvider><ul><MissedRow missed={missed} record={record} home={home} actions={actions} /></ul></TooltipProvider>));
}
const q = <T extends Element = HTMLElement>(selector: string) => container.querySelector<T>(selector);
const press = (selector: string) => act(async () => q<HTMLElement>(selector)!.click());

it("names a thread's line by its chip, which opens the thread at the message its turn answered", async () => {
  await draw(owner({ bot: "jekyll", bot_name: "지킬", number: 75 }));
  expect(q("[data-missed-source]")?.getAttribute("data-missed-source")).toBe("thread");
  const chip = q<HTMLButtonElement>("[data-pane-thread]")!;
  expect(chip.textContent).toBe("지킬#75");
  expect(chip.getAttribute("aria-label")).toBe("Open 지킬 #75 봇 스레드 대화분석 at this passage");
  await press("[data-pane-thread]");
  expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "jekyll", thread: 75, seek: { thread: 75, item: 12 } });
});

it("adds a thread's line to the backlog of the project whose list holds it, and puts it away with 무시하기", async () => {
  await draw(owner({ bot: "jekyll", bot_name: "지킬", number: 75 }));
  await press("[data-missed-backlog-add]");
  expect(events.filter((event) => event.kind === "backlog_add").map((event) => event.payload)).toEqual([
    expect.objectContaining({ workspace_id: "/work/herdr-ide", title: "앱 tray 동작을 실제 앱에서 확인", missed: { session: { device_id: LOCAL, agent: "hide-bot", session_id: "75" }, id: "m1" } }),
  ]);
  const skip = [...container.querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent === "Skip")!;
  await act(async () => skip.click());
  expect(events.filter((event) => event.kind === "session_missed_status").map((event) => event.payload)).toEqual([{ session: { device_id: LOCAL, agent: "hide-bot", session_id: "75" }, id: "m1", status: "dismissed" }]);
});

it("takes a thread's missed question with 무시하기 alone, as a session's", async () => {
  await draw(owner({ bot: "jekyll", bot_name: "지킬", number: 72 }), line({ kind: "ask", text: "계정 선택을 직접 할지, 새 세션으로 이어갈지" }));
  expect(q("[data-missed-backlog-add]")).toBeNull();
  expect([...container.querySelectorAll("button")].map((button) => button.textContent)).toEqual(["Skip", "지킬#72"]);
});

it("dims the chip of a thread deleted since, which opens nothing", async () => {
  await draw(owner({ bot: "jekyll", bot_name: "지킬", number: 75, gone: true }));
  const chip = q<HTMLButtonElement>("[data-pane-thread]")!;
  expect(chip.getAttribute("aria-disabled")).toBe("true");
  expect(chip.className).toContain("opacity-(--opacity-dimmed)");
  expect(chip.getAttribute("aria-label")).toBe("지킬 #75 봇 스레드 대화분석 was deleted");
  await press("[data-pane-thread]");
  expect(useUiStore.getState().deskRoom.thread).toBeNull();
});

it("keeps a session's line naming its session, which opens its record", async () => {
  await draw(owner(undefined));
  expect(q("[data-missed-source]")?.getAttribute("data-missed-source")).toBe("session");
  expect(q("[data-pane-thread]")).toBeNull();
  expect(container.textContent).toContain("입력창 정리 세션 · Suggestion");
});

// B11: the backlog item a thread's line became names the same chip where a session's item names its session.
it("names the thread chip as the origin of a backlog item a thread's line became", async () => {
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  const key = "local:/work/herdr-ide#4";
  const workspace = { ...home, is_git: true, branches: ["main"], default_branch: "main", registered: true, temporary: false, pinned: false, inactive_checkouts: { expanded: false, checkout_ids: [] }, agent_scope: emptyScope(),
    tasks: { source: null, overflow: false, tasks: [{ key, source: "local", id: "L-4", url: null, title: "앱 tray 동작을 실제 앱에서 확인", open: true, labels: [], author: null, assignees: [], created_at_unix_ms: null, updated_at_unix_ms: null }] } } as unknown as Workspace;
  const origin: BacklogOrigin = { workspace_id: workspace.id, device_id: LOCAL, task_key: key, phase: "ready", session: { device_id: LOCAL, agent: "hide-bot", session_id: "75" }, session_title: "봇 스레드 대화분석", missed_text: "앱 tray 동작을 실제 앱에서 확인", flow_name: null, request: null, answer: null, thread: { bot: "jekyll", bot_name: "지킬", number: 75, item: 12 } };
  useShellStore.setState({ connection: "live", rest: { ...rest, navigator: { ...rest.navigator, workspaces: [workspace] }, issue_work: { name: null, origins: [origin] } } as unknown as SnapshotRest });
  const actions = createActions((event) => { events.push(event); return true; });
  await act(async () => root.render(<TooltipProvider><BacklogItemPanel panel={{ kind: "item", workspaceId: workspace.id, taskKey: key }} projects={[{ workspace, agents: [], device: null }]} actions={actions} /></TooltipProvider>));
  expect(q("[data-item-origin-session]")).toBeNull();
  expect(q("[data-item-origin-thread]")?.textContent).toContain("지킬#75");
  await press("[data-item-origin-thread] [data-pane-thread]");
  expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 75, seek: { thread: 75, item: 12 } });
});
