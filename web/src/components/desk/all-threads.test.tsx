// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actions } from "../../actions";
import type { DeskThreadCall } from "../../deskThreadCall";
import type { DeskBotFilter, DeskThreadRow, DeskThreadsPage, DeskThreadsRead } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { AllThreads } from "./all-threads";

// Contract B20 and drawing 10: every thread of the bot, the one that moved last first under its day, 50 at a time; found
// by title, words written in it or #n, or kept to one project. The core's answers are given here as it answers
// `threads`; what the section carries is never asked for again.

const calls = vi.hoisted(() => ({ made: [] as unknown[], answer: (call: unknown): unknown => call }));
vi.mock("../../deskThreadCall", async (load) => ({
  ...(await load<typeof import("../../deskThreadCall")>()),
  callDeskThreads: (call: unknown) => {
    calls.made.push(call);
    return Promise.resolve(calls.answer(call));
  },
}));

const NOW = new Date(2026, 11, 15, 14, 0).getTime();
const HOUR = 3_600_000;
const APP = { id: "w-app", label: "hide-app" };
const START = { id: "w-start", label: "video-studio" };
const row = (number: number, hours: number, extra: Partial<DeskThreadRow> = {}): DeskThreadRow => ({
  number, bot: "b1", opener: { kind: "operator" }, at_unix_ms: 1, last_at_unix_ms: NOW - hours * HOUR, agent: "claude", title: `스레드 ${number}`, text: `첫 말 ${number}`, text_cut: false, files: 0, attachments: [],
  preview: { kind: "text", text: `답 ${number}` }, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [START], ...extra,
});

let root: Root;
let opened: unknown[][];
let filters: unknown[][];
const presses = { onOpen: (thread: number) => void opened.push([thread]), onMenu: () => undefined };
const actions = { openDeskThread: (...given: unknown[]) => void opened.push(given), deskBotFilter: (...given: unknown[]) => void filters.push(given) } as unknown as Actions;

const section = (rows: DeskThreadRow[], { more = false, rev = 1, sweep = 0, filter = null, listed = 44 }: { more?: boolean; rev?: number; sweep?: number; filter?: DeskBotFilter | null; listed?: number | null } = {}) => act(async () => useShellStore.setState({
  desk: { lane: { bot_filters: filter ? { b1: filter } : {} }, bots: [{ id: "b1", name: "마케팅", project: { id: START.id, name: START.label, gone: false } }] } as never,
  deskThreads: {
    rows, live_rows: [], asks: [], resting: [], sweep_rev: sweep,
    bots: [{ bot: "b1", rows_rev: rev, more, ...(listed === null ? {} : { listed }), parts: [{ project: START, start: true, threads: 40, recent: [] }, { project: null, start: false, threads: 4, recent: [] }] }],
  } as never,
}));
const render = () => act(async () => root.render(<TooltipProvider><AllThreads bot="b1" jobs={{}} presses={presses} actions={actions} onBack={() => undefined} onFold={() => undefined} /></TooltipProvider>));
const settle = (ms = 0) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
const all = (selector: string) => [...document.body.querySelectorAll<HTMLElement>(selector)];
const listed = () => all("[data-desk-thread-row]").map((one) => Number(one.dataset.deskThreadRow));
const days = () => all("[data-desk-threads-day]").map((day) => [day.getAttribute("aria-label"), day.querySelector("[data-desk-glance-group-count]")?.textContent ?? null]);
const type = async (words: string) => {
  const field = document.body.querySelector<HTMLInputElement>("[data-desk-threads-find]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, words);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await settle(250);
};
const reads = () => calls.made.flatMap((call) => ("threads" in (call as object) ? [(call as Extract<DeskThreadCall, { threads: unknown }>).threads] : []));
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
  calls.made.length = 0;
  calls.answer = () => { throw new Error("nothing is asked"); };
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
  useShellStore.setState({ desk: null, deskThreads: null, daemon: null, connection: "connecting" });
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("lists what the section holds under the day each last moved, newest first, without asking the core, and never an outside thread", async () => {
  await section([row(1, 1), row(2, 30), row(3, 3, { projects: [START, APP] }), row(4, 80), row(5, 0.5, { source: "connection", opener: { kind: "connection", id: "c", name: "Hermes" } }), row(6, 2, { bot: "other" })]);
  await render();
  expect(days()).toEqual([["Today", "2"], ["Yesterday", "1"], ["December 12", "1"]]);
  expect(listed()).toEqual([1, 3, 2, 4]);
  expect(all("[data-desk-thread-row-number]").map((one) => one.textContent)).toEqual(["#1", "#3", "#2", "#4"]);
  expect(all("[data-desk-thread-row-end]").map((end) => end.textContent)).toEqual(["1h", "3h", "Yesterday", "Dec 12"]);
  // Inventory Q-21: a thread names the projects it worked in besides its bot's start folder, here alone.
  expect(all("[data-desk-thread-row-projects]").map((one) => one.textContent)).toEqual(["hide-app"]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-thread-row='3'] [data-desk-thread-row-open]")!.click());
  expect([opened, calls.made]).toEqual([[[3]], []]);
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

it("reads the rest 50 at a time as the list nears its end, counting a day only once it is whole", async () => {
  const everyone = Array.from({ length: 120 }, (_, at) => row(200 - at, at + 1));
  // A thread opened long ago that moved just now is past the section's rows, so only the core can place it.
  const old = row(1, 0.2);
  const order = [old, ...everyone];
  calls.answer = (call) => {
    const { from } = (call as { threads: DeskThreadsRead }).threads;
    const start = from ? order.findIndex((one) => one.number === from.thread) + 1 : 0;
    const rows = order.slice(start, start + 50);
    return page(rows, { next: start + 50 < order.length ? spotOf(rows.at(-1)!) : null });
  };
  // jsdom lays nothing out: the list stands far from its end until a test moves it there.
  Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 5_000 });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 500 });
  try {
    await section(everyone.slice(0, 50), { more: true });
    await render();
    await settle();
    expect(listed()).toEqual(order.slice(0, 50).map((one) => one.number));
    expect(days().at(-1)![1], "the last day goes on past what was read").toBeNull();
    const box = document.body.querySelector<HTMLElement>("[data-desk-glance-page-scroll]")!;
    const toEnd = async () => { await act(async () => { box.scrollTop = 4_400; box.dispatchEvent(new Event("scroll", { bubbles: true })); box.scrollTop = 0; }); await settle(); };
    await toEnd();
    expect(listed()).toHaveLength(100);
    await toEnd();
    expect(listed()).toEqual(order.map((one) => one.number));
    expect(days().every(([, count]) => count !== null)).toBe(true);
    await toEnd();
    expect(reads().map((read) => [read.bot, read.place, read.from?.thread ?? null])).toEqual([["b1", "room", null], ["b1", "room", order[49]!.number], ["b1", "room", order[99]!.number]]);

    // A row the section holds moves at once; one only a page brought is read again once a thread of the bot moved.
    order[110] = { ...order[110]!, title: "새 이름", rev: 2 };
    await section([row(200, 0, { title: "방금 움직임", rev: 2 }), ...everyone.slice(1, 50)], { more: true, rev: 2 });
    await settle();
    expect(document.body.querySelector("[data-desk-thread-row='200'] [data-desk-thread-row-title]")?.textContent).toBe("방금 움직임");
    expect(document.body.querySelector(`[data-desk-thread-row='${order[110]!.number}'] [data-desk-thread-row-title]`)?.textContent).toBe("새 이름");
    expect(listed()).toHaveLength(121);
  } finally {
    delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight;
    delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
  }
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
  expect(reads()).toEqual([{ bot: "b1", place: "room", filter: null, find: "썸네일", from: null, search: { list: expect.any(String), turn: 1 } }, { bot: "b1", place: "room", filter: null, find: "썸네일", from: { at_unix_ms: 9, thread: 9, part: 3 }, search: reads()[0]!.search }]);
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

it("keeps one project's threads by the chip picked, the core's filter, its number the threads it lists", async () => {
  const rows = [row(1, 1), row(2, 2, { projects: [] })];
  await section(rows);
  await render();
  const chips = () => all("[data-desk-threads-filter] button");
  expect(chips().map((chip) => [chip.textContent, chip.dataset.state])).toEqual([["All44", "on"], ["video-studio40", "off"], ["No project4", "off"]]);
  await act(async () => chips()[2]!.click());
  expect(filters).toEqual([["b1", { kind: "no_project" }]]);
  await section(rows, { filter: { kind: "no_project" } });
  expect([listed(), chips().map((chip) => chip.dataset.state)]).toEqual([[2], ["off", "off", "on"]]);
  await section([rows[0]!], { filter: { kind: "no_project" } });
  expect(document.body.querySelector("[data-desk-threads-empty='filter']")?.textContent).toBe("No thread of this project hereShow all projects");
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-threads-clear]")!.click());
  expect(filters.at(-1)).toEqual(["b1", null]);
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
