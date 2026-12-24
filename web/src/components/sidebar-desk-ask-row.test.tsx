// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { SCENE_BOTS } from "../gallery/botFixtures";
import { clientI18n } from "../i18n/translator";
import { deskReads, type DeskAsk, type DeskThreadLine } from "../ownAsks";
import type { Automation, DeskJobsSection, DeskSection, DeskThreadRow, DeskThreadsSection, Mission, SnapshotRest } from "../snapshot";
import { missionsAsking } from "../../test/notices";
import { useShellStore } from "../store";
import { SidebarDeskAskRow, SidebarDeskThreadRow } from "./sidebar-desk-ask-row";
import { TooltipProvider } from "./ui/tooltip";
import { blankMission } from "../blankRows";

let root: Root;
let saved: ReturnType<typeof useShellStore.getState>;
beforeEach(async () => {
  saved = useShellStore.getState();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => { await clientI18n.changeLanguage("ko"); });
});
afterEach(async () => {
  await act(async () => root.unmount());
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

const ask = (bot?: string): DeskAsk => ({ id: "a1", thread: 7, bot: bot ?? "hide", menu: { replies: 0, unread: false, running: 0 }, title: "1.3.1 서명 확인해 줘", since_unix_ms: Date.now(), ask: { kind: "bot", line: "서명 키를 새로 만들까요?" }, device_id: "local" });

async function render(one: DeskAsk, bots: DeskSection["bots"]) {
  await act(async () => {
    useShellStore.setState({ desk: { bots } as DeskSection });
    root.render(<TooltipProvider><ul><SidebarDeskAskRow ask={one} inset="0" actions={createActions(() => true)} /></ul></TooltipProvider>);
  });
}

// PRD Hide Bot 2 B18 (drawings ③ and ⑥): a bot's ask in 내 차례 wears that bot's face; on a session row's lines
// (mission-132 ②) its question is line two, and no third line names the bot, whose face says it (operator 2026-12-06).
it("wears the asking bot's face, says what it asks on line two and names no bot on a third line, Hide Bot's face where no bot is listed", async () => {
  const lines = () => [...document.querySelectorAll("[data-session-row-detail], [data-session-row-foot]")].map((line) => line.textContent);
  await render(ask("b2"), SCENE_BOTS);
  expect(document.querySelector('[data-bot-face="penguin:teal"]')).not.toBeNull();
  expect(lines()).toEqual(["서명 키를 새로 만들까요?"]);
  expect(document.querySelector("[data-desk-ask-line]")?.closest("[data-session-row-detail]")).not.toBeNull();
  await render(ask(), []);
  expect(document.querySelector("[data-hide-bot-face]")).not.toBeNull();
  expect(lines()).toEqual(["서명 키를 새로 만들까요?"]);
});

// PRD bot-other-device, frames 3 and 5: a bot of another device wears its own face, which the window's bots do not hold,
// and a third line names it with its device.
it("wears another device's bot's face and names it with its device on a third line", async () => {
  const lines = () => [...document.querySelectorAll("[data-session-row-detail], [data-session-row-foot]")].map((line) => line.textContent);
  const device_bot = { id: "core:mini:bot:b2", device_id: "mini", device: "맥미니", name: "빌드", look: { animal: "penguin" as const, color: "teal" as const } };
  await render({ ...ask("hide"), asker: device_bot.id, device_bot, ask: { kind: "approval", card: "command" } }, []);
  expect(document.querySelector('[data-bot-face="penguin:teal"]')).not.toBeNull();
  expect(lines()).toEqual(["맥미니에서 할 일을 허락해 주세요", "빌드 · 맥미니"]);
  await render({ ...ask("hide"), asker: device_bot.id, device_bot, lost: { at_unix_ms: 1 } }, []);
  expect(lines()).toEqual(["하던 일이 멈췄어요 · 다시 시킬까요?", "빌드 · 맥미니"]);
});

// Operator 2026-12-03: a bot's line in 내 차례 is the operator's turn to answer it, so its press opens the thread with
// the keyboard asked for in the reply box.
it("opens its thread asking for the reply box's keyboard", async () => {
  const actions = createActions(() => true);
  const opened = vi.spyOn(actions, "openDeskThread").mockImplementation(() => undefined);
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS } as DeskSection });
    root.render(<TooltipProvider><ul><SidebarDeskAskRow ask={ask()} inset="0" actions={actions} /></ul></TooltipProvider>);
  });
  await act(async () => document.querySelector<HTMLElement>("[data-desk-ask-open='7']")!.click());
  expect(opened).toHaveBeenCalledWith(7);
});

const threadRowOf = (unread: boolean): DeskThreadRow => ({ number: 7, opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: 1, agent: "claude", title: "1.3.1 서명 확인해 줘", text: "1.3.1 서명 확인해 줘", text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 1, state: "asking", wait: null, unread, mark: "turn", mark_read: !unread, blocked: null, rev: 1, bot: "hide", projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: 1 });
const threadsWith = (row: DeskThreadRow): DeskThreadsSection => ({ rows: [row], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 1, reads: 0, active: 0 }, asking: [7], active: [], unread: row.unread, asks: [], unreadable: false, sources: [], resting: [], reads: [], bots: [] });

async function renderLine(one: DeskAsk, threads: DeskThreadsSection, props: { rest?: boolean; task?: boolean }, send: (event: { kind: string; payload: unknown }) => boolean) {
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS } as DeskSection, deskThreads: threads });
    root.render(<TooltipProvider><ul><SidebarDeskAskRow ask={one} inset="0" actions={createActions(send as never)} {...props} /></ul></TooltipProvider>);
  });
}

const menuItems = () => [...document.body.querySelectorAll<HTMLElement>("[data-menu-item]")].map((item) => `${item.dataset.menuItem}${item.hasAttribute("data-disabled") ? " (off)" : ""}`);

// Operator 2026-12-04, one interface for every 내 차례 line: the bot's line opens the thread's one menu on a
// right-click as a session row opens its own, and its 읽음으로 표시 is the line's 무시하기, read through the last reply.
it("opens the thread's one menu on a right-click, whose 읽음으로 표시 reads the thread through its last reply", async () => {
  const sent: { kind: string; payload: unknown }[] = [];
  await renderLine(ask("b2"), threadsWith(threadRowOf(true)), {}, (event) => { sent.push(event); return true; });
  await act(async () => { document.body.querySelector("[data-desk-ask-context='7']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(menuItems()).toEqual(["open", "repeat", "read", "unread (off)", "quote", "reference", "copy", "stop (off)", "cancel (off)", "delete"]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-menu-item='read']")!.click());
  expect(sent.filter((event) => event.kind === "desk_thread_seen").map((event) => event.payload)).toEqual([{ thread: 7 }]);
});

// In the 태스크 list the time gives way to ⋯ as a session row's does, and a line read rests in 쉬는 중 with its turn
// mark dimmed and its line in a resting row's grey, where 안 읽음으로 표시 brings it back.
it("draws the 태스크 row's time slot, and rests read with the turn mark dimmed and 안 읽음으로 표시 to undo", async () => {
  const sent: { kind: string; payload: unknown }[] = [];
  await renderLine(ask("b2"), threadsWith(threadRowOf(false)), { task: true, rest: true }, (event) => { sent.push(event); return true; });
  expect(document.querySelector("[data-desk-ask-more='7']")).not.toBeNull();
  expect(document.querySelector("[data-desk-ask-rest='true'] [data-mark='turn']")?.getAttribute("data-mark-read")).toBe("true");
  expect(document.querySelector("[data-desk-ask-line]")?.className).toContain("text-muted-foreground");
  await act(async () => { document.body.querySelector("[data-desk-ask-context='7']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
  expect(menuItems().slice(2, 4)).toEqual(["read (off)", "unread"]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-menu-item='unread']")!.click());
  expect(sent.filter((event) => event.kind === "desk_thread_seen").map((event) => event.payload)).toEqual([{ thread: 7, unread: true }]);
});

it("reads and undoes a retained ask from both menu entry points after its full row was cut", async () => {
  const sent: { kind: string; payload: unknown }[] = [];
  const one = { ...ask("b2"), menu: { replies: 2, unread: true, running: 1 } };
  const section = { ...threadsWith(threadRowOf(true)), rows: [], live_more: 1, asks: [one] };
  const send = (event: { kind: string; payload: unknown }) => { sent.push(event); return true; };
  await renderLine(one, section, { task: true }, send);
  await act(async () => {
    document.querySelector("[data-desk-ask-more='7']")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  });
  expect(menuItems()).toContain("read");
  await act(async () => document.querySelector<HTMLElement>("[data-menu-item='read']")!.click());

  // There can still be a later unread reply when the ask's reply is read.
  await renderLine(one, { ...section, asks: [], resting: [one] }, { task: true, rest: true }, send);
  await act(async () => {
    document.querySelector("[data-desk-ask-context='7']")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  });
  expect(menuItems()).toContain("unread");
  await act(async () => document.querySelector<HTMLElement>("[data-menu-item='unread']")!.click());
  expect(sent.filter((event) => event.kind === "desk_thread_seen").map((event) => event.payload)).toEqual([{ thread: 7 }, { thread: 7, unread: true }]);
});

// mission-132 bot-reads: a thread is a session whose parent is its bot, so its finished reply not read is a line to
// read drawn as a session's finished turn is, with the 볼 것 chip a session row shows for a View its bot opened, from
// what the core says the thread made (its row's `made`, mission-135).
const finished: DeskThreadRow = { ...threadRowOf(true), title: "3장 슬라이드 정리해줘", state: "done", mark: "done", mark_read: false, bot: "b2", preview: { kind: "text", text: "**3장**을 12장으로 줄였어요\n다음은 4장" }, last_reply_at_unix_ms: Date.now() };
const read: DeskThreadLine = { thread: 7, row: finished, since_unix_ms: Date.now(), device_id: "local" };
const file = (seen: boolean, id = "v1") => ({ id, kind: "page" as const, label: `chapter-${id}.html`, thumb: null, seen, pr_state: null, device_id: "local", checkout: "/work/lecture", path: `/work/lecture/chapter-${id}.html` as string | null, url: null as string | null, project: null });
// The bot opened them, so 한눈에 lists them too, where opening one finds it.
const jobsWith = (outputs: ReturnType<typeof file>[]): DeskJobsSection => ({ jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: outputs.map((output) => ({ ...output, project: undefined, pane_id: null, thread: 7, bot: "b2", opened_at_unix_ms: null })), bot_files_more: {} } });

async function renderRead(outputs: ReturnType<typeof file>[], send: (event: { kind: string; payload: unknown }) => boolean = () => true, row: DeskThreadRow = finished) {
  const actions = createActions(send as never);
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS, settings: { enabled: true } } as DeskSection, deskJobs: jobsWith(outputs) });
    root.render(<TooltipProvider><ul><SidebarDeskThreadRow line={{ ...read, row: { ...row, made: { outputs } } }} inset="0" actions={actions} /></ul></TooltipProvider>);
  });
  return actions;
}

it("draws the done mark and its bot's face, #N and its first post, the reply's line and the View it opened, with no line naming the bot", async () => {
  await renderRead([file(false), file(false, "v2")]);
  const row = document.querySelector("[data-desk-read='7']")!;
  expect(row.querySelector("[data-mark='done']")).not.toBeNull();
  expect(row.querySelector('[data-bot-face="penguin:teal"]')).not.toBeNull();
  expect(row.querySelector("[data-session-row-head]")?.textContent).toContain("#7 3장 슬라이드 정리해줘");
  expect(row.querySelector("[data-desk-read-line]")?.textContent).toBe("3장을 12장으로 줄였어요");
  expect(row.querySelector("[data-session-row-foot]")?.textContent).toBe("chapter-v1.html외 1개");
  // One chip names the first View not looked at, and how many more there are.
  expect(row.querySelectorAll("[data-look-chip]")).toHaveLength(1);
});

// issue 3867: the line wears the thread's own mark, the one its post in the room wears, not a fixed green; a
// stopped thread whose reply is not read is the white dot to read there and here.
it("draws a stopped unread thread's white mark as its room does, not the finished green", async () => {
  await renderRead([], () => true, { ...finished, state: "stopped", mark: "unread" });
  const mark = document.querySelector("[data-desk-read='7'] [data-mark]");
  expect(mark?.getAttribute("data-mark")).toBe("unread");
  expect(mark?.querySelector("circle")?.getAttribute("class")).toContain("fill-foreground");
});

it("prefers Hide AI's summary of the reply, and shows no chip once every View it opened was looked at", async () => {
  await renderRead([file(true)], () => true, { ...finished, summary: "12장으로 줄임" });
  expect(document.querySelector("[data-desk-read-line]")?.textContent).toBe("12장으로 줄임");
  expect(document.querySelector("[data-look-chip]")).toBeNull();
  // With no chip the row has no third line at all.
  expect(document.querySelector("[data-session-row-foot]")).toBeNull();
});

// Verify round 2 of mission-135, V2-1: the View is a page the core lists in the thread's made and 한눈에 no longer holds; it
// opens by its id all the same.
it("opens the View at once on the thread's desk from its chip, and the thread's replies from the line", async () => {
  const sent: { kind: string; payload: unknown }[] = [];
  const actions = await renderRead([{ ...file(false), path: null, url: "https://example.org/v1" }], (event) => { sent.push(event); return true; });
  await act(async () => useShellStore.setState({ deskJobs: jobsWith([]) }));
  const opened = vi.spyOn(actions, "openDeskThread");
  await act(async () => document.querySelector<HTMLElement>("[data-look-chip='v1']")!.click());
  expect(opened).toHaveBeenCalledWith(7);
  expect(sent.filter((event) => event.kind === "desk_view_open").map((event) => event.payload)).toEqual([{ kind: "output", device_id: "local", checkout: "/work/lecture", id: "v1", thread: 7 }]);
  opened.mockClear();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-read-open='7']")!.click());
  expect(opened).toHaveBeenCalledWith(7);
});

// Operator 2026-12-23: a thread an automation keeps, repeating or once, wears the bolt on its bot's face at work, to read and
// when it asks, so it reads apart from work the operator asked for, whose face stays bare.
it("marks the bot's face of a thread an automation keeps, whatever the thread does, and no other thread's", async () => {
  const wakes = (thread: number, schedule: Automation["schedule"]) => ({ id: `a${thread}`, name: "수강생 알림", schedule, next_run_at_unix_ms: 1, thread: { number: thread, bot: "b2", state: "done" } }) as Automation;
  const rows = async (...items: Automation[]) => {
    await act(async () => {
      useShellStore.setState({ desk: { bots: SCENE_BOTS, settings: { enabled: true } } as DeskSection, deskJobs: jobsWith([]), automations: { items, unseen: 0 } });
      const line = { ...read, row: { ...finished, state: "thinking" as const, mark: "going" as const } };
      root.render(<TooltipProvider><ul>
        <SidebarDeskThreadRow line={line} work inset="0" actions={createActions(() => true)} />
        <SidebarDeskThreadRow line={read} inset="0" actions={createActions(() => true)} />
        <SidebarDeskAskRow ask={ask("b2")} inset="0" actions={createActions(() => true)} />
      </ul></TooltipProvider>);
    });
    expect(document.querySelectorAll('[data-bot-face="penguin:teal"]')).toHaveLength(3);
    return ["[data-desk-work]", "[data-desk-read]", "[data-desk-ask]"].map((row) => document.querySelector(`${row} [data-automation-face]`) !== null);
  };
  expect(await rows(wakes(7, { kind: "every_hours", hours: 1, time: "00:00" }))).toEqual([true, true, true]);
  expect(await rows(wakes(7, { kind: "once", date: "2026-12-24", time: "09:00" }))).toEqual([true, true, true]);
  expect(await rows(wakes(8, { kind: "daily", time: "09:00" }))).toEqual([false, false, false]);
});

// mission-147 (operator decision 2026-12-11): a mission a thread started has no row of its own; the thread's row stands for
// it, wearing the sidebar Conductor row's one-line chip for each mission the core says it stands for (`row_missions`), with
// the warning edge and `!` while the mission waits on the operator. The chip opens the mission's map; the row its thread.
function mission(id: string, extra: Partial<Mission> = {}): Mission {
  return { ...blankMission(), id, title: `Mission ${id}`, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "p1", name: "conductor", agent_kind: "claude", session: { device_id: "mac", agent: "claude", session_id: "s-1" }, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra };
}
// Mission 1 asks the operator a decision.
const deciding = { decision: "Which?", question: { key: 1, why: null, recommend: null, node: null, asked_at_unix_ms: 1 } };
const missionsRest = (asking: string[]) => ({ missions: { items: [mission("mission-1", deciding), mission("mission-2")] }, navigator: { notices: missionsAsking(asking) } }) as unknown as SnapshotRest;
const chips = () => [...document.querySelectorAll<HTMLElement>("[data-mission-chip]")].map((chip) => `${chip.dataset.missionChip}${chip.dataset.missionChipTurn ? " !" : ""}`);

it("wears a chip for each mission it stands for, edged while one waits on the operator, opening the map from the chip and the thread from the row", async () => {
  const actions = createActions(() => true);
  const opened = vi.spyOn(actions, "openDeskThread").mockImplementation(() => undefined);
  const map = vi.spyOn(actions, "openMission").mockImplementation(() => undefined);
  const working: DeskThreadRow = { ...threadRowOf(false), state: "working", mark: "waiting", row_missions: ["mission-1", "mission-2", "mission-gone"] };
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS, settings: { enabled: true } } as DeskSection, deskJobs: jobsWith([]), rest: missionsRest(["mission-1"]) });
    root.render(<TooltipProvider><ul><SidebarDeskThreadRow line={{ thread: 7, row: working, since_unix_ms: Date.now(), device_id: "local" }} work inset="0" actions={actions} /></ul></TooltipProvider>);
  });
  // A mission the window does not hold is no chip, as a Conductor row's is not.
  expect(chips()).toEqual(["mission-1 !", "mission-2"]);
  expect(document.querySelector("[data-mission-chip='mission-1']")?.closest("[data-session-row-head]")).not.toBeNull();
  await act(async () => document.querySelector<HTMLElement>("[data-mission-chip='mission-2']")!.click());
  expect(map).toHaveBeenCalledWith("mission-2");
  expect(opened).not.toHaveBeenCalled();
  await act(async () => document.querySelector<HTMLElement>("[data-desk-work-open='7']")!.click());
  expect(opened).toHaveBeenCalledWith(7);
});

it("wears the chips on the thread's 내 차례 line too, and none on a thread that stands for no mission", async () => {
  await act(async () => useShellStore.setState({ rest: missionsRest([]) }));
  await renderLine(ask("b2"), threadsWith({ ...threadRowOf(true), row_missions: ["mission-1"] }), {}, () => true);
  expect(chips()).toEqual(["mission-1"]);
  await renderLine(ask("b2"), threadsWith(threadRowOf(true)), {}, () => true);
  expect(chips()).toEqual([]);
});

// Mission-156, E3 (review O2): a bot's hotkey conversation, which the room's list leaves out, stands as one line to read
// like any thread (`deskReads` finds its row among the section's sources) and its press opens that same conversation.
it("lists a hotkey conversation's answer as a line to read and opens that conversation from it", async () => {
  const hotkey: DeskThreadRow = { ...finished, number: 12, source: "hotkey", title: "캘린더에 넣기" };
  const section = { ...threadsWith(threadRowOf(false)), rows: [], sources: [hotkey], reads: [12] };
  const [line] = deskReads(section, [12], "local");
  expect(line?.row.number).toBe(12);
  const actions = createActions(() => true);
  const opened = vi.spyOn(actions, "openDeskThread").mockImplementation(() => undefined);
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS, settings: { enabled: true } } as DeskSection, deskThreads: section, deskJobs: jobsWith([]) });
    root.render(<TooltipProvider><ul><SidebarDeskThreadRow line={line!} inset="0" actions={actions} /></ul></TooltipProvider>);
  });
  expect(document.querySelector("[data-desk-read='12'] [data-session-row-head]")?.textContent).toContain("#12 캘린더에 넣기");
  await act(async () => document.querySelector<HTMLElement>("[data-desk-read='12'] button, [data-desk-read='12'] [role='button']")!.click());
  expect(opened.mock.calls[0]?.[0]).toBe(12);
});

// Operator 2026-12-18: talked to in its room, the bot is at work, its conversation one row of 작업 중 under the bot's
// name alone, since the conversation has no number for people; a press opens the room.
it("names a bot's room conversation at work by the bot alone and opens the room from it", async () => {
  const room: DeskThreadRow = { ...threadRowOf(false), number: 4503599627370496, source: "conversation", title: "호봇", state: "thinking", mark: "going" };
  const actions = createActions(() => true);
  const opened = vi.spyOn(actions, "openDeskThread").mockImplementation(() => undefined);
  await act(async () => {
    useShellStore.setState({ desk: { bots: SCENE_BOTS, settings: { enabled: true } } as DeskSection, deskJobs: jobsWith([]) });
    root.render(<TooltipProvider><ul><SidebarDeskThreadRow line={{ thread: room.number, row: room, since_unix_ms: Date.now(), device_id: "local" }} work inset="0" actions={actions} /></ul></TooltipProvider>);
  });
  const title = document.querySelector(`[data-desk-work='${room.number}'] [data-session-row-head]`)?.textContent ?? "";
  expect(title).toContain("호봇");
  expect(title).not.toContain(`#${room.number}`);
  await act(async () => document.querySelector<HTMLElement>(`[data-desk-work-open='${room.number}']`)!.click());
  expect(opened).toHaveBeenCalledWith(room.number);
});
