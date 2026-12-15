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
const reads = () => calls.made.map((call) => (call as Extract<DeskThreadCall, { threads: unknown }>).threads);
const page = (rows: DeskThreadRow[], extra: Partial<DeskThreadsPage> = {}) => ({ ok: true, value: { rows, hits: [], next: null, ...extra } });
const spotOf = (one: DeskThreadRow) => ({ at_unix_ms: one.last_at_unix_ms, thread: one.number });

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
  useShellStore.setState({ desk: null, deskThreads: null });
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("lists what the section holds under the day each last moved, newest first, without asking the core, and never an outside thread", async () => {
  await section([row(1, 1), row(2, 30), row(3, 3, { projects: [START, APP] }), row(4, 80), row(5, 0.5, { source: "connection", opener: { kind: "connection", id: "c", name: "Hermes" } }), row(6, 2, { bot: "other" })]);
  await render();
  expect(days()).toEqual([["Today", "2"], ["Yesterday", "1"], ["December 12", "1"]]);
  expect(listed()).toEqual([1, 3, 2, 4]);
  expect(all("[data-desk-thread-row-end]").map((end) => end.textContent)).toEqual(["#1", "#3", "#2", "#4"]);
  // Inventory Q-21: a thread names the projects it worked in besides its bot's start folder, here alone.
  expect(all("[data-desk-thread-row-projects]").map((one) => one.textContent)).toEqual(["hide-app"]);
  await act(async () => document.body.querySelector<HTMLElement>("[data-desk-thread-row='3'] [data-desk-thread-row-open]")!.click());
  expect([opened, calls.made]).toEqual([[[3]], []]);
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
  expect(reads()).toEqual([{ bot: "b1", place: "room", filter: null, find: "썸네일", from: null }, { bot: "b1", place: "room", filter: null, find: "썸네일", from: { at_unix_ms: 9, thread: 9, part: 3 } }]);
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
  calls.answer = () => new Promise((resolve) => waiting.push(resolve));
  await type("옛 말");
  await type("새 말");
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

it("lists and finds among the rows it holds on a core that does not take the call", async () => {
  await section([row(1, 1), row(12, 2, { title: "썸네일" })], { more: true, listed: null });
  await render();
  expect(listed()).toEqual([1, 12]);
  await type("썸네일");
  expect(listed()).toEqual([12]);
  await type("#12");
  expect([listed(), calls.made]).toEqual([[12], []]);
});
