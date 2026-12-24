// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Actions } from "../../actions";
import type { DeskThreadCall } from "../../deskThreadCall";
import type { DeskBotFilter, DeskThreadRow, DeskThreadsOpened, DeskThreadsPage, DeskThreadsRead } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { ThreadsList, type ThreadsListPages } from "./threads-list";

// Mission-168 T1 (Doop frame 11), contract B20: every thread of the bot, in `진행 중` and `끝남`, the one that moved last
// first, 50 at a time; found by title, words written in it or #n, or kept to where it was opened and one project. The
// core's answers are given here as it answers `threads`, one read per group; what the section carries is never asked
// for again. The groups' reads go side by side, so a test's answer is the `끝남` read's, the `진행 중` one finding none.

const calls = vi.hoisted(() => ({ made: [] as unknown[], answer: (call: unknown): unknown => call, going: null as ((call: unknown) => unknown) | null }));
vi.mock("../../deskThreadCall", async (load) => ({
  ...(await load<typeof import("../../deskThreadCall")>()),
  callDeskThreads: (call: unknown) => {
    calls.made.push(call);
    const read = (call as { threads?: DeskThreadsRead }).threads;
    if (read?.ongoing === true) return Promise.resolve(calls.going ? calls.going(call) : { ok: true, value: { rows: [], hits: [], next: null, rev: 1, unreadable: [] } });
    return Promise.resolve(calls.answer(call));
  },
}));

const NOW = new Date(2026, 11, 15, 14, 0).getTime();
const HOUR = 3_600_000;
const APP = { id: "w-app", label: "hide-app", gone: false };
const START = { id: "w-start", label: "video-studio", gone: false };
const row = (number: number, hours: number, extra: Partial<DeskThreadRow> = {}): DeskThreadRow => ({
  number, bot: "b1", opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: NOW - hours * HOUR, agent: "claude", title: `스레드 ${number}`, text: `첫 말 ${number}`, text_cut: false, files: 0, attachments: [],
  preview: { kind: "text", text: `답 ${number}` }, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [START], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: NOW - hours * HOUR, ...extra,
});

let root: Root;
let opened: unknown[][];
let filters: unknown[][];
let left: unknown[];
const presses = { onOpen: (thread: number) => void opened.push([thread]), onMenu: () => undefined };
const actions = { openDeskThread: (...given: unknown[]) => void opened.push(given), deskBotFilter: (...given: unknown[]) => void filters.push(["filter", ...given]), deskBotOpened: (...given: unknown[]) => void filters.push(["opened", ...given]), deskBotPicks: (...given: unknown[]) => void filters.push(["picks", ...given]) } as unknown as Actions;

const section = (rows: DeskThreadRow[], { more = false, rev = 1, sweep = 0, filter = null, opened: from = null, going = [], sources = [], sourcesMore = 0, listed = 44 }: { more?: boolean; rev?: number; sweep?: number; filter?: DeskBotFilter | null; opened?: DeskThreadsOpened | null; going?: number[]; sources?: DeskThreadRow[]; sourcesMore?: number; listed?: number | null } = {}) => act(async () => useShellStore.setState({
  desk: { lane: { bot_filters: filter ? { b1: filter } : {}, bot_opened: from ? { b1: from } : {} }, bots: [{ id: "b1", name: "마케팅", project: { id: START.id, name: START.label, gone: false } }] } as never,
  deskThreads: {
    rows, live_rows: [], sources, ...(sourcesMore > 0 ? { sources_more: { b1: sourcesMore } } : {}), asks: [], resting: [], sweep_rev: sweep, asking: [], reads: going, active: [],
    bots: [{
      bot: "b1", rows_rev: rev, more, ...(listed === null ? {} : { listed, opened: { room: 36, automation: 2, outside: 5 } }),
      outside: [{ place: "connection", id: "c", name: "Hermes", threads: 3, last_at_unix_ms: 1 }, { place: "hotkey", threads: 2, last_at_unix_ms: 1 }],
      parts: [{ project: START, start: true, threads: 40, recent: [] }, { project: null, start: false, threads: 4, recent: [] }],
    }],
  } as never,
}));
const render = (kept = { find: "", scroll: 0 }, pages?: ThreadsListPages) => act(async () => root.render(<TooltipProvider><ThreadsList bot="b1" jobs={{}} presses={presses} actions={actions} kept={kept} pages={pages} onLeave={(place) => void left.push(place)} /></TooltipProvider>));
const settle = (ms = 0) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)];
const listed = () => all("[data-desk-thread-row]").map((one) => Number(one.dataset.deskThreadRow));
const groups = () => all("[data-desk-threads-group]").map((group) => [group.getAttribute("aria-label"), group.querySelector("[data-desk-glance-group-count]")?.textContent ?? null]);
const type = async (words: string) => {
  const field = document.body.querySelector<HTMLInputElement>("[data-desk-threads-find]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, words);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await settle(250);
};
/** The `끝남` group's reads, whose answers a test gives. */
const reads = () => calls.made.flatMap((call) => ("threads" in (call as object) && (call as Extract<DeskThreadCall, { threads: unknown }>).threads.ongoing === false ? [(call as Extract<DeskThreadCall, { threads: unknown }>).threads] : []));
const spotOf = (one: DeskThreadRow) => ({ at_unix_ms: one.last_at_unix_ms, thread: one.number });
const page = (rows: DeskThreadRow[], extra: Partial<DeskThreadsPage> = {}) => ({ ok: true, value: { rows, hits: [], next: null, rev: 1, unreadable: [], ...extra } });
/** The calls that end a search under way, apart from the reads. */
const stops = () => calls.made.filter((call) => "threads_stop" in (call as object)).length;
const unreadable = () => document.body.querySelector("[data-desk-threads-unreadable]")?.textContent ?? null;

beforeEach(() => {
  vi.useFakeTimers({ now: NOW });
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  opened = [];
  filters = [];
  left = [];
  calls.made.length = 0;
  calls.answer = () => { throw new Error("nothing is asked"); };
  calls.going = null;
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
  useShellStore.setState({ desk: null, deskThreads: null, daemon: null, connection: "connecting" });
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("lists what the section holds in what goes on and what is over, newest first, without asking the core, the outside threads and the hotkey's talk among them", async () => {
  const hermes = row(5, 0.5, { source: "connection", opener: { kind: "connection", id: "c", name: "Hermes" } });
  const peek = row(7, 40, { source: "hotkey" });
  await section([row(1, 1), row(2, 30), row(3, 3, { projects: [START, APP] }), row(4, 80), hermes, row(6, 2, { bot: "other" })], { going: [3], sources: [peek] });
  await render();
  expect(groups()).toEqual([["In progress", "1"], ["Done", "5"]]);
  expect(listed()).toEqual([3, 5, 1, 2, 7, 4]);
  expect(all("[data-desk-thread-row-number]").map((one) => one.textContent)).toEqual(["#3", "#5", "#1", "#2", "#4"]);
  expect(all("[data-desk-thread-row-end]").map((end) => end.textContent)).toEqual(["3h", "30m", "1h", "Yesterday", "Dec 13", "Dec 12"]);
  // Where a thread from outside came from leads its line (frame 11).
  expect(all("[data-desk-thread-row='5'] [data-desk-thread-row-words], [data-desk-thread-row='7'] [data-desk-thread-row-words]").map((one) => one.textContent)).toEqual(["From Hermes · 답 5", "From Hide & Peek · 답 7"]);
  // At work too, once its session says what it does in place of its bot's step.
  const child_work = { sessions: [{ job: "j", pane_id: "w1:p1", title: "Fix the screen", agent_kind: "claude", mark: "going" as const, started_at_unix_ms: 1 }] };
  await section([{ ...hermes, state: "thinking", mark: "going", rev: 9, child_work }], { going: [5] });
  expect(document.body.querySelector("[data-desk-thread-row='5'] [data-desk-thread-row-words]")?.textContent).toBe("From Hermes · Fix the screen");
  await section([row(1, 1), row(2, 30), row(3, 3, { projects: [START, APP] }), row(4, 80), hermes, row(6, 2, { bot: "other" })], { going: [3], sources: [peek] });
  // Inventory Q-21: a thread names the projects it worked in besides its bot's start folder, here alone.
  expect(all("[data-desk-thread-row-projects]").map((one) => one.textContent)).toEqual(["hide-app"]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-thread-row='3'] [data-desk-thread-row-open]")!.click());
  expect([opened, calls.made]).toEqual([[[3]], []]);
});

// round-3 (mission-169 S5, S15, S17; 정한 것 28, 41), as the core's `threads` read puts them: a thread an automation opened
// and still wakes rests between its runs, in neither group, until the list asks for what automations opened; a work thread
// a bot's follow-up wakes goes on with its next time; a thread whose automation is done is over.
it("leaves a resting automation thread out of 끝남 and keeps a follow-up thread in 진행 중", async () => {
  const automation = { kind: "automation" as const, id: "a1", name: "인프런 질문 확인", day: "12-15" };
  const auto = (id: string, thread: number, done = false) => ({ id, name: id, done, schedule: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: null, thread: { number: thread, bot: "b1", state: "done" } });
  await act(async () => useShellStore.setState({ automations: { unseen: 0, items: [auto("watch", 1), auto("follow", 2), auto("over", 3, true)] } as never }));
  await section([row(1, 1, { opener: automation }), row(2, 2), row(3, 3, { opener: automation }), row(4, 4)]);
  await render();
  expect(groups()).toEqual([["In progress", "1"], ["Done", "2"]]);
  expect(listed()).toEqual([2, 3, 4]);
  // 거르기 › 자동화가 lists the resting one too.
  await section([row(1, 1, { opener: automation }), row(3, 3, { opener: automation })], { opened: { kind: "automation" } });
  await render();
  expect(listed()).toEqual([1, 3]);
  // Its one group names what it lists (S17, Doop frame mN_3Rr61nf), not 끝남.
  expect(groups()).toEqual([["Opened by automations", "2"]]);
  expect(document.body.querySelector("[data-desk-threads-group='automation']")?.textContent).toContain("Opened by automations 2 · resting ones too");
  await act(async () => useShellStore.setState({ automations: null }));
});

it("keeps working time live across midnight while a finished thread turns to yesterday", async () => {
  vi.setSystemTime(new Date(2026, 11, 15, 23, 59, 59));
  const moved_at_unix_ms = Date.now() - 119_000;
  await section([row(1, 0, { moved_at_unix_ms, state: "working" }), row(2, 1, { moved_at_unix_ms })]);
  await render();
  const times = () => all("[data-desk-thread-row-end]").map((item) => item.textContent);
  expect(times()).toEqual(["1m", "1m"]);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(times()).toEqual(["2m", "Yesterday"]);
});

describe("a list longer than the section holds", () => {
  const everyone = (count: number) => Array.from({ length: count }, (_, at) => row(200 - at, at + 1));
  // A thread opened long ago that moved just now is past the section's rows, so only the core can place it.
  const old = row(1, 0.2);
  /** The list drawn over `order` in the core, whose newest fifty but `old` the section holds, and a scroll to its end. */
  const longList = async (order: DeskThreadRow[]) => {
    calls.answer = (call) => {
      const { from } = (call as { threads: DeskThreadsRead }).threads;
      const start = from ? order.findIndex((one) => one.number === from.thread) + 1 : 0;
      const rows = order.slice(start, start + 50);
      return page(rows, { next: start + 50 < order.length ? spotOf(rows.at(-1)!) : null });
    };
    await section(order.slice(1, 51), { more: true });
    await render();
    await settle();
    const box = document.body.querySelector<HTMLElement>("[data-desk-glance-page-scroll]")!;
    return async () => { await act(async () => { box.scrollTop = 4_400; box.dispatchEvent(new Event("scroll", { bubbles: true })); box.scrollTop = 0; }); await settle(); };
  };
  // jsdom lays nothing out: the list stands far from its end until a test moves it there.
  beforeEach(() => {
    Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 5_000 });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 500 });
  });
  afterEach(() => {
    delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight;
    delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
  });

  it("reads the rest 50 at a time as the list nears its end, counting a group only once it is whole", async () => {
    const order = [old, ...everyone(120)];
    const toEnd = await longList(order);
    expect(listed()).toEqual(order.slice(0, 50).map((one) => one.number));
    expect(groups().at(-1)![1], "the group goes on past what was read").toBeNull();
    await toEnd();
    expect(listed()).toHaveLength(100);
    await toEnd();
    expect(listed()).toEqual(order.map((one) => one.number));
    expect(groups().every(([, count]) => count !== null)).toBe(true);
    await toEnd();
    expect(reads().map((read) => [read.bot, read.place, read.from?.thread ?? null])).toEqual([["b1", "all", null], ["b1", "all", order[49]!.number], ["b1", "all", order[99]!.number]]);
  });

  it("moves a row the section holds at once, and reads one only a page brought again once a thread of the bot moved", async () => {
    const order = [old, ...everyone(60)];
    await (await longList(order))();
    expect(listed()).toHaveLength(61);
    order[55] = { ...order[55]!, title: "새 이름", rev: 2 };
    await section([row(200, 0, { title: "방금 움직임", rev: 2 }), ...order.slice(2, 51)], { more: true, rev: 2 });
    await settle();
    expect(document.body.querySelector("[data-desk-thread-row='200'] [data-desk-thread-row-title]")?.textContent).toBe("방금 움직임");
    expect(document.body.querySelector(`[data-desk-thread-row='${order[55]!.number}'] [data-desk-thread-row-title]`)?.textContent).toBe("새 이름");
    expect(listed()).toHaveLength(61);
  });
});

it("finds a thread by the words written in it, asking on until the core read everything, and opens it at the message", async () => {
  await section([row(1, 1), row(2, 2, { title: "썸네일 문구 후보" })]);
  await render();
  let answer!: (value: unknown) => void;
  const found = row(40, 300);
  calls.answer = (call) => {
    const { from } = (call as { threads: DeskThreadsRead }).threads;
    // The first answer read its share and found one by its title; the next one is still being read.
    return from ? new Promise((resolve) => { answer = resolve; }) : page([row(2, 2, { title: "썸네일 문구 후보" })], { next: { at_unix_ms: 9, thread: 9, part: 3 } });
  };
  await type("썸네일");
  expect([listed(), document.body.querySelector("[data-desk-threads-state]")?.textContent]).toEqual([[2], "Searching…"]);
  expect(reads()).toEqual([{ bot: "b1", place: "all", filter: null, ongoing: false, find: "썸네일", from: null, search: { list: expect.any(String), turn: 1 } }, { bot: "b1", place: "all", filter: null, ongoing: false, find: "썸네일", from: { at_unix_ms: 9, thread: 9, part: 3 }, search: reads()[0]!.search }]);
  await act(async () => answer(page([found], { hits: [{ thread: 40, item: 17, text: "지난 썸네일은 글자가 작았어요" }] })));
  await settle();
  expect([listed(), document.body.querySelector("[data-desk-threads-state]")]).toEqual([[2, 40], null]);
  const line = document.body.querySelector("[data-desk-thread-row='40'] [data-desk-thread-row-words='found']")!;
  expect([line.textContent, line.querySelector("[data-markdown-lit]")?.textContent]).toEqual(["지난 썸네일은 글자가 작았어요", "썸네일"]);
  for (const thread of [2, 40]) await act(async () => document.body.querySelector<HTMLElement>(`[data-desk-thread-row='${thread}'] [data-desk-thread-row-open]`)!.click());
  expect(opened).toEqual([[2], [40, "b1", { item: 17, exact: true }]]);
});

it("drops the answer to words changed since, says when nothing matches, and clears the field back to every thread", async () => {
  await section([row(1, 1), row(2, 2)]);
  await render();
  const waiting: ((value: unknown) => void)[] = [];
  calls.answer = (call) => ("threads" in (call as object) ? new Promise((resolve) => waiting.push(resolve)) : { ok: true, value: {} });
  await type("옛 말");
  expect(stops()).toBe(0);
  await type("새 말");
  expect(stops(), "the core reads no further for words that went").toBe(1);
  await act(async () => waiting[0]!(page([row(9, 1)], { next: { at_unix_ms: 1, thread: 1 } })));
  await settle();
  expect([listed(), reads()], "the first search ends with the words it was for").toEqual([[], [expect.objectContaining({ find: "옛 말" }), expect.objectContaining({ find: "새 말" })]]);
  await act(async () => waiting[1]!(page([])));
  await settle();
  expect(document.body.querySelector("[data-desk-threads-empty='find']")?.textContent).toBe("No matching threadClear the search");
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-clear]")!.click());
  expect([listed(), document.activeElement?.getAttribute("data-desk-threads-find")]).toEqual([[1, 2], "true"]);
});

const openFilter = () => act(async () => document.body.querySelector("[data-desk-threads-filter]")!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 })));
const items = (mark: string) => all(`[data-desk-threads-${mark}]`).map((item) => [item.textContent, item.getAttribute("data-state")]);

it("picks where the threads were opened and one project from 거르기, each the core's to keep, with how many each holds", async () => {
  const rows = [row(1, 1), row(2, 2, { projects: [] }), row(3, 3, { opener: { kind: "automation", id: "a", name: "새 댓글", day: "12-18" } })];
  await section(rows);
  await render();
  expect(document.body.querySelector("[data-desk-threads-filter]")?.textContent).toBe("All");
  await openFilter();
  expect(items("opened")).toEqual([["All43", "checked"], ["In this room36", "unchecked"], ["Automations2", "unchecked"], ["Outside talk (Hermes, Hide & Peek)5", "unchecked"]]);
  expect(items("project")).toEqual([["All projects", "checked"], ["video-studio40", "unchecked"], ["No project4", "unchecked"]]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-opened='automation']")!.click());
  expect(filters).toEqual([["opened", "b1", { kind: "automation" }]]);
  await section(rows, { opened: { kind: "automation" } });
  expect([listed(), document.body.querySelector("[data-desk-threads-filter]")?.textContent]).toEqual([[3], "Automations"]);
  await openFilter();
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-project='none']")!.click());
  expect(filters.at(-1)).toEqual(["filter", "b1", { kind: "no_project" }]);
  // Both narrow the list, and its button names both.
  await section(rows, { opened: { kind: "room" }, filter: { kind: "no_project" } });
  expect([listed(), document.body.querySelector("[data-desk-threads-filter]")?.textContent]).toEqual([[2], "In this room · No project"]);
  await section([rows[0]!], { opened: { kind: "room" }, filter: { kind: "no_project" } });
  expect(document.body.querySelector("[data-desk-threads-empty='filter']")?.textContent).toBe("No thread matches the filterShow every thread");
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-clear]")!.click());
  expect(filters.at(-1), "one event clears both").toEqual(["picks", "b1", { filter: null, opened: null }]);
});

it("names one place outside 개요 picked in 거르기 as the core lists it now, with its count, and lists only what came from there", async () => {
  const hermes = row(5, 0.5, { source: "connection", opener: { kind: "connection", id: "c", name: "Hermes" } });
  const muse = row(6, 1, { source: "program", opener: { kind: "operator", from: "Muse" } });
  // Kept under the name it had when picked; the connection is its id, and goes by its newest name.
  await section([row(1, 1), hermes, muse], { opened: { kind: "place", place: "connection", id: "c", name: "Hermes old" } });
  await render();
  expect([listed(), document.body.querySelector("[data-desk-threads-filter]")?.textContent]).toEqual([[5], "Hermes"]);
  await openFilter();
  expect(items("opened").at(-1)).toEqual(["Hermes3", "checked"]);
});

it("comes back to the words and the scroll it was left at, and says where it is left", async () => {
  Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 5_000 });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 500 });
  try {
    calls.answer = () => page([row(2, 2, { title: "썸네일 문구" })]);
    await section([row(1, 1), row(2, 2, { title: "썸네일 문구" })]);
    await render({ find: "썸네일", scroll: 320 });
    await settle(250);
    const box = document.body.querySelector<HTMLElement>("[data-desk-glance-page-scroll]")!;
    expect([document.body.querySelector<HTMLInputElement>("[data-desk-threads-find]")!.value, box.scrollTop, listed()]).toEqual(["썸네일", 320, [2]]);
    await act(async () => { box.scrollTop = 140; box.dispatchEvent(new Event("scroll", { bubbles: true })); });
    await act(async () => root.render(<></>));
    expect(left).toEqual([{ find: "썸네일", scroll: 140 }]);
  } finally {
    delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight;
    delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
  }
});

// Review round 1, finding 10: what the list read stands again under ‹, rows past the first page with it, read no further.
it("stands on the pages it had read when it comes back, past the first one, without reading them again", async () => {
  const older = Array.from({ length: 30 }, (_, at) => row(100 - at, at + 2));
  calls.answer = () => page(older);
  const pages: ThreadsListPages = { going: { current: null }, over: { current: null } };
  await section([row(200, 1)], { more: true });
  await render(undefined, pages);
  await settle();
  const shown = listed();
  expect(shown).toHaveLength(31);
  const asked = reads().length;
  await act(async () => root.render(<></>));
  await render(undefined, pages);
  expect([listed(), reads().length]).toEqual([shown, asked]);
});

// Review round 3, finding 1: a list read past its first page keeps the core's counts through ‹.
it("keeps its groups' counts when it comes back on pages that go on past what was read", async () => {
  const first = Array.from({ length: 50 }, (_, at) => row(300 - at, at + 2));
  calls.answer = () => page(first, { next: spotOf(first.at(-1)!), total: 120 } as Partial<DeskThreadsPage>);
  const pages: ThreadsListPages = { going: { current: null }, over: { current: null } };
  // jsdom lays nothing out: the list stands far from its end, so it reads no further than its first page.
  Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 5_000 });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 500 });
  try {
    await section([row(400, 1)], { more: true });
    await render(undefined, pages);
    await settle();
    expect(groups()).toEqual([["Done", "120"]]);
    await act(async () => root.render(<></>));
    await render(undefined, pages);
    expect(groups()).toEqual([["Done", "120"]]);
  } finally {
    delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight;
    delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
  }
});

// Review round 1, finding 2: the section holds only the newest of the hotkey's conversations.
it("asks the core for every thread while the section left Hide & Peek conversations out, and counts by its answer", async () => {
  const peek = row(7, 40, { source: "hotkey" });
  const older = row(3, 300, { source: "hotkey" });
  calls.answer = () => page([peek, older], { total: 2 } as Partial<DeskThreadsPage>);
  await section([], { sources: [peek], sourcesMore: 1 });
  await render();
  await settle();
  expect(reads().map((read) => read.place)).toEqual(["all"]);
  expect([listed(), groups()]).toEqual([[7, 3], [["Done", "2"]]]);
});

// Review round 1, finding 3: 다시 시도 reads again each group that failed or left threads unread, 진행 중 too.
it("tries again the group that could not read every thread, whichever it is", async () => {
  const goingReads: unknown[] = [];
  calls.going = (call) => { goingReads.push(call); return page([], { unreadable: [9] }); };
  calls.answer = () => page([]);
  await section([row(1, 1)]);
  await render();
  await type("썸네일");
  expect(unreadable()).toBe("Couldn't read 1 thread whole");
  const before = goingReads.length;
  calls.going = (call) => { goingReads.push(call); return page([]); };
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-retry]")!.click());
  await settle();
  expect([goingReads.length > before, unreadable()]).toEqual([true, null]);
});

it("says a page could not be read where it would stand, and reads on from there when asked again", async () => {
  const rows = Array.from({ length: 50 }, (_, at) => row(100 - at, at));
  calls.answer = () => ({ ok: false, code: "socket_closed" });
  await section(rows.slice(0, 2), { more: true });
  await render();
  await settle();
  expect(document.body.querySelector("[data-desk-threads-state='failed']")).not.toBeNull();
  calls.answer = () => page(rows);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-retry]")!.click());
  await settle();
  expect([listed().length, document.body.querySelector("[data-desk-threads-state]")]).toEqual([50, null]);
});

it("catches up with a thread that moves while a search goes on, by what moved since alone, and reads on where it was", async () => {
  await section([row(1, 1)]);
  await render();
  const moved = row(30, 0.1, { rev: 4 });
  const left = { at_unix_ms: 9, thread: 9 };
  let answer!: (value: unknown) => void;
  calls.answer = (call) => {
    const read = (call as { threads: DeskThreadsRead }).threads;
    if (read.since !== undefined) return page([moved], { rev: 9, hits: [{ thread: 30, item: 8, text: "썸네일을 다시 봤어요" }] });
    return read.from ? new Promise((resolve) => { answer = resolve; }) : page([], { next: left, rev: 4 });
  };
  await type("썸네일");
  // Thread 30 stood below where the search goes on from, and an answer brought it to the top with the words in it.
  await section([row(1, 1)], { rev: 2 });
  expect(reads()).toHaveLength(2);
  await act(async () => answer(page([])));
  await settle();
  expect([listed(), reads().map((read) => [read.from ?? null, read.since ?? null])]).toEqual([[30], [[null, null], [left, null], [null, 4]]]);
  // It is read once: the next turn asks from what had changed by that answer.
  await section([row(1, 1)], { rev: 3 });
  await settle();
  expect(reads().at(-1)!.since).toBe(9);
});

it("says how many threads a search could not read whole in place of no match, and tries them again", async () => {
  await section([row(1, 1)]);
  await render();
  calls.answer = () => page([], { unreadable: [7, 8] });
  await type("썸네일");
  expect([unreadable(), document.body.querySelector("[data-desk-threads-empty]")]).toEqual(["Couldn't read 2 threads whole", null]);
  calls.answer = () => page([row(7, 5), row(8, 6)]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-retry]")!.click());
  await settle();
  expect([unreadable(), listed()]).toEqual([null, [7, 8]]);
});

it("keeps a single warning across pages with both a match and gaps until a fresh search", async () => {
  await section([row(1, 1)]);
  await render();
  const match = row(7, 5);
  calls.answer = (call) => (call as { threads: DeskThreadsRead }).threads.from
    ? page([match], { hits: [{ thread: 7, item: 2, text: "썸네일" }], unreadable: [7] })
    : page([], { next: { at_unix_ms: 5, thread: 7, part: 2 }, unreadable: [7] });
  await type("썸네일");
  expect([listed(), unreadable()]).toEqual([[7], "Couldn't read 1 thread whole"]);
  calls.answer = () => page([match]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-retry]")!.click());
  await settle();
  expect([listed(), unreadable()]).toEqual([[7], null]);

  calls.answer = () => page([match], { unreadable: [7] });
  await type("회의");
  expect(unreadable()).toBe("Couldn't read 1 thread whole");
  calls.answer = () => page([]);
  await type("달력");
  expect(unreadable()).toBeNull();
});

// A thread stands by when it last moved, so one that moves is ahead of every page still to come. The core here answers as
// hide-core does: a bounded share of the records at a time, held to the place each answer named and to the count of
// changes, since a thread can move within the millisecond of the newest, or to a time before it once a clock is set back.
// Five hundred threads are enough for every turn a search takes: its first read stops at a page of matches with more to
// come, it catches up with what moved, reads on where it was, and catches up again; each answer draws every match found so
// far, so a longer list only costs time (issue 4070 of with-hide/hide).
it("reaches every thread with the words once, whatever moves while five hundred are searched", async () => {
  const held = Array.from({ length: 500 }, (_, at) => ({ number: at + 1, at: at + 1, says: (at + 1) % 5 === 0, rev: 0 }));
  type Held = (typeof held)[number];
  const rowOf = (one: Held) => row(one.number, 0, { last_at_unix_ms: one.at, rev: one.rev });
  const after = (one: Held, spot: { at_unix_ms: number; thread: number }) => one.at - spot.at_unix_ms || one.number - spot.thread;
  let rev = 0;
  const move = (from: number, count: number, at: number) => {
    for (const one of held.filter((thread) => thread.number >= from && thread.number < from + count)) Object.assign(one, { at, rev: (rev += 1), says: one.says || one.number % 5 === 0 });
  };
  let asked = 0;
  let long = 0;
  const moved: number[] = [];
  calls.answer = (call) => {
    if (!("threads" in (call as object))) return { ok: true, value: {} };
    const { from, since } = (call as { threads: DeskThreadsRead }).threads;
    asked += 1;
    const order = [...held].sort((a, b) => b.at - a.at || b.number - a.number);
    const rest = order.filter((one) => (since == null || one.rev > since) && (!from || after(one, from) < 0 || (from.part !== undefined && after(one, from) === 0)));
    const share = rest.slice(0, 24);
    // Every fifth answer ends inside a thread's record, which the next goes on in.
    const inside = asked % 5 === 0 && share.length > 1 ? share.pop()! : null;
    if (inside) long += 1;
    const last = share.at(-1);
    const next = inside ? { at_unix_ms: inside.at, thread: inside.number, part: 2 } : rest.length > share.length && last ? { at_unix_ms: last.at, thread: last.number } : null;
    const answer = page(share.filter((one) => one.says).map(rowOf), { next, rev });
    // Several pages' worth of threads not read yet move while the first read goes on, some of them again while what moved
    // is being read, and the oldest once the search reads on.
    const moves: Record<number, () => void> = { 3: () => move(60, 120, 500), 8: () => move(150, 60, 499), 14: () => move(150, 60, 499), 22: () => move(1, 30, 500) };
    const now = moves[asked];
    if (now) {
      now();
      moved.push(asked);
      // The section tells the screen a thread of the bot moved; with nothing moved it stays as it was.
      useShellStore.setState(({ deskThreads }) => ({ deskThreads: deskThreads && { ...deskThreads, bots: deskThreads.bots!.map((bot) => ({ ...bot, rows_rev: rev })) } }));
    }
    return answer;
  };
  await section([]);
  await render();
  await type("본문에만 있는 말");
  for (let turns = 0, last = 0; turns < 200 && last !== asked; turns += 1) {
    last = asked;
    await settle();
    document.body.querySelector("[data-desk-glance-page-scroll]")!.dispatchEvent(new Event("scroll", { bubbles: true }));
  }
  const found = listed();
  expect(new Set(found).size, "each once").toBe(found.length);
  expect([...found].sort((a, b) => a - b)).toEqual(held.filter((one) => one.says).map((one) => one.number));
  expect([long > 2, document.body.querySelector("[data-desk-threads-state]")]).toEqual([true, null]);
  expect(moved, "every move happened while the search went on").toEqual([3, 8, 14, 22]);
});

it("reads a search again from its top under another name once its socket is back, and so does 다시 시도", async () => {
  const all = Array.from({ length: 60 }, (_, at) => row(60 - at, at));
  // The core ends a closed socket's lists and takes none of their names again.
  const over = new Set<string>();
  calls.answer = (call) => {
    if (!("threads" in (call as object))) return { ok: true, value: {} };
    const { from, search } = (call as { threads: DeskThreadsRead }).threads;
    if (over.has(search!.list)) return { ok: false, code: "desk_threads_stopped" };
    const rest = from ? all.slice(all.findIndex((one) => one.number === from.thread) + 1) : all;
    return page(rest.slice(0, 24), { next: rest.length > 24 ? spotOf(rest[23]!) : null });
  };
  const connected = (connection: "live" | "reconnecting") => act(async () => useShellStore.setState({ connection }));
  await connected("live");
  await section([]);
  await render();
  await type("본문에만 있는 말");
  for (let turns = 0; turns < 3; turns += 1) await settle();
  const name = () => reads().at(-1)!.search!.list;
  const first = name();
  over.add(first);
  await connected("reconnecting");
  await connected("live");
  for (let turns = 0; turns < 3; turns += 1) await settle();
  expect([name() === first, listed().length, document.body.querySelector("[data-desk-threads-state]")]).toEqual([false, 60, null]);
  // Another core behind the same socket counts its changes from its own start: the list is read from its top again.
  const held = name();
  const before = reads().length;
  await act(async () => useShellStore.setState({ daemon: { core_instance: "bbbb" } as never }));
  for (let turns = 0; turns < 3; turns += 1) await settle();
  expect([name() === held, reads()[before]!.from, reads()[before]!.since, listed().length]).toEqual([false, null, undefined, 60]);
  // A list whose name the core let go for another reason is asked for anew by the operator.
  over.add(name());
  await type("다른 말");
  expect(document.body.querySelector("[data-desk-threads-state='failed']")).not.toBeNull();
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-retry]")!.click());
  for (let turns = 0; turns < 3; turns += 1) await settle();
  expect([listed().length, document.body.querySelector("[data-desk-threads-state]")]).toEqual([60, null]);
});

it("pages a core's threads by number where it has no list by when they moved, and finds among all of them", async () => {
  const older = Array.from({ length: 70 }, (_, at) => row(at + 1, 200 + at, at === 3 ? { title: "썸네일" } : {}));
  calls.answer = (call) => {
    const { before } = (call as { list: { before: number } }).list;
    const rows = older.filter((one) => one.number < before);
    return { ok: true, value: { rows: rows.slice(-50), more: rows.length > 50 } };
  };
  await section([row(71, 1), row(72, 2)], { more: true, listed: null });
  await render();
  await settle();
  // jsdom gives the list no height, so it reads on until nothing is left.
  expect(listed()).toEqual([71, 72, ...older.map((one) => one.number)]);
  await type("썸네일");
  expect(listed()).toEqual([4]);
  await type("#72");
  expect([listed(), calls.made.every((call) => "list" in (call as object))]).toEqual([[72], true]);
});
