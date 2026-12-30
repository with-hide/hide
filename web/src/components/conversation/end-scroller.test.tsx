// @vitest-environment jsdom
import { act, useRef, type RefObject } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { forgetScrolls, goToEnd, keepScroll, keptScroll, scrollToItem } from "../../conversationScroll";
import { EndScroller } from "./end-scroller";

// jsdom lays nothing out. This models what a browser does with a box laid out from its end up: its `scrollTop` is 0 at the end, below 0
// above it and, on the iPhone, over 0 while a finger pulls past the end; words that come move no `scrollTop`, and a margin under them
// takes their end out of what scrolls. Expectations come from docs/ui-behavior/phone-app/conversation.md, Scrolling a conversation.
const KEY = "test:conversation";
let rows: [string, number][], room: number, top: number;
let root: Root, host: HTMLElement, ref: RefObject<HTMLDivElement | null>;
let writes: number;
/** The words of a row that spans the view, in lines of 20 px that stand at its foot: what is over them is not laid out yet. */
let long: { row: string; lines: number; drawn: number };
let watched: (() => void)[];
const near = { top: vi.fn(), end: vi.fn() };

const box = () => ref.current!;
const words = () => box().firstElementChild as HTMLElement;
const tucked = () => 0 - (Number.parseFloat(words().style.marginBottom) || 0);
const total = () => rows.reduce((sum, [, tall]) => sum + tall, 0);
const high = () => Math.max(room, total() - tucked());
/** Where a row's top stands under the box's top edge, which is what a reader sees. */
const seen = (key: string) => {
  const under = rows.slice(rows.findIndex(([one]) => one === key)).reduce((sum, [, tall]) => sum + tall, 0);
  return room - top + tucked() - under;
};
const laidOut = () => act(async () => watched.forEach((tell) => tell()));
const scroll = (to: number) => act(async () => { top = to; box().dispatchEvent(new Event("scroll")); });
/** Finger `identifier` comes down or leaves on `on`. */
const finger = (type: "touchstart" | "touchend", identifier = 1, on: Element = words()) => act(async () => { on.dispatchEvent(new TouchEvent(type, { bubbles: true, changedTouches: [{ identifier } as Touch] })); });
const rests = () => act(async () => { vi.advanceTimersByTime(200); });

function Conversation({ follows }: { follows: boolean }) {
  ref = useRef<HTMLDivElement>(null);
  return <EndScroller box={ref} scrollKey={KEY} follows={follows} onNearTop={near.top} onNearEnd={near.end}><ol>{rows.map(([key]) => <li key={key} data-scroll-anchor={key}>{key === long.row ? Array.from({ length: long.lines }, (_, at) => <p key={`${long.drawn} ${at}`} data-line={at} />) : null}</li>)}</ol></EndScroller>;
}
const draw = async (follows = true) => {
  await act(async () => root.render(<Conversation follows={follows} />));
  await laidOut();
};
const line = (at: number) => words().querySelector<HTMLElement>(`[data-line="${at}"]`)!.getBoundingClientRect().top;
/** Reads twenty rows of 100 px in a room of 400, `up` above the end, with the scroll at rest. */
const reading = async (up: number) => {
  await draw();
  await scroll(-up);
  await rests();
  writes = 0;
};

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  rows = Array.from({ length: 20 }, (_, at) => [`r${at}`, 100]);
  [room, top, writes, watched, long] = [400, 0, 0, [], { row: "", lines: 0, drawn: 0 }];
  vi.stubGlobal("ResizeObserver", class {
    constructor(readonly tell: () => void) { watched.push(tell); }
    observe() {}
    disconnect() { watched = watched.filter((one) => one !== this.tell); }
  });
  const isBox = (element: Element) => (element as HTMLElement).dataset.endFirst !== undefined;
  vi.spyOn(Element.prototype, "clientHeight", "get").mockImplementation(function (this: Element) { return isBox(this) ? room : 0; });
  vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) { return isBox(this) ? high() : 0; });
  vi.spyOn(Element.prototype, "scrollTop", "get").mockImplementation(() => top);
  vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation((to: number) => { writes += 1; top = Math.min(0, Math.max(to, room - high())); });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (isBox(this)) return { top: 0, bottom: room, height: room } as DOMRect;
    const { scrollAnchor: key, line } = (this as HTMLElement).dataset;
    if (line !== undefined) {
      const foot = seen(long.row) + rows.find(([one]) => one === long.row)![1];
      const at = foot - (long.lines - Number(line)) * 20;
      return { top: at, bottom: at + 20, height: 20 } as DOMRect;
    }
    if (key === undefined) return { top: room - top + tucked() - total(), bottom: room - top + tucked() } as DOMRect;
    const tall = rows.find(([one]) => one === key)![1];
    return { top: seen(key), bottom: seen(key) + tall, height: tall } as DOMRect;
  });
  document.elementFromPoint = (_, y) => {
    const at = [...words().querySelectorAll("[data-line], [data-scroll-anchor]")].filter((one) => { const { top, bottom } = one.getBoundingClientRect(); return top <= y && bottom > y; });
    return at.at(-1) ?? null;
  };
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  forgetScrolls();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

// Operator report 2026-12-28: an iPhone drew a frame of nothing and stood the words elsewhere each time a page wrote the scroll under a bounce.
it("writes no scroll at the end, whatever comes: under a bounce, as words grow and as the keyboard takes room", async () => {
  await draw();
  await finger("touchstart");
  await scroll(60);
  rows.push(["new", 80]);
  await draw();
  await finger("touchend");
  for (const back of [40, 12, 0]) {
    await scroll(back);
    await laidOut();
  }
  await rests();
  room = 180;
  await laidOut();
  rows.at(-1)![1] = 160;
  await laidOut();
  expect([writes, top, tucked()]).toEqual([0, 0, 0]);
});

it("keeps the row being read where it stands over words that come and a keyboard that rises, and is moved by nothing above it", async () => {
  await reading(700);
  const at = seen("r10");
  rows.push(["new", 80]);
  await draw();
  expect(seen("r10")).toBe(at);
  room = 150;
  await laidOut();
  expect(seen("r10")).toBe(at);
  writes = 0;
  rows[2]![1] = 340;
  rows.unshift(["older", 500]);
  await draw();
  expect([seen("r10"), writes]).toEqual([at, 0]);
});

// Operator report 2026-12-28: pulled up to where a long answer began, the words sprang back by what the answer's first lines were laid out to.
it("moves nothing as lines come in over the one being read, inside its own message, under a finger or at rest", async () => {
  rows[10] = ["r10", 1_000];
  long = { row: "r10", lines: 40, drawn: 0 };
  await reading(1_000);
  await finger("touchstart");
  await scroll(-1_040);
  const at = line(12);
  rows[10]![1] = 1_284;
  await laidOut();
  expect([line(12), writes, tucked()]).toEqual([at, 0, 0]);
  await finger("touchend");
  await rests();
  rows[10]![1] = 1_300;
  await laidOut();
  expect([line(12), writes]).toEqual([at, 0]);
});

it("holds the foot of the message being read where its lines are drawn anew as words come under it", async () => {
  rows[10] = ["r10", 1_000];
  long = { row: "r10", lines: 40, drawn: 0 };
  await reading(1_000);
  const at = line(12);
  long.drawn = 1;
  rows.push(["new", 80]);
  await draw();
  expect(line(12)).toBe(at);
});

it("tucks what comes under a throw away until it rests, writing no scroll before that", async () => {
  await reading(700);
  await finger("touchstart");
  await scroll(-800);
  const down = seen("r9");
  rows.push(["one", 80]);
  await draw();
  expect(seen("r9")).toBe(down);
  await finger("touchend");
  await scroll(-900);
  const coasting = seen("r8");
  rows.push(["two", 50]);
  await draw();
  expect([seen("r8"), writes]).toEqual([coasting, 0]);
  await rests();
  expect([seen("r8"), tucked(), top]).toEqual([coasting, 0, -1030]);
});

it("waits for the last finger, and hears one leave whose row was drawn again under it", async () => {
  await reading(700);
  const row = words().querySelector('[data-scroll-anchor="r12"]')!;
  await finger("touchstart", 1, row);
  await finger("touchstart", 2);
  rows.push(["one", 80]);
  await draw();
  await finger("touchend", 2);
  await rests();
  expect([writes, tucked()]).toEqual([0, 80]);
  rows = rows.filter(([key]) => key !== "r12");
  await draw();
  await finger("touchend", 1, row);
  await rests();
  expect(tucked()).toBe(0);
});

it("shows what was tucked away once a throw that reached the end rests there", async () => {
  await reading(300);
  await finger("touchstart");
  await scroll(-100);
  rows.push(["one", 80]);
  await draw();
  await finger("touchend");
  await scroll(0);
  await rests();
  expect([top, tucked()]).toEqual([0, 0]);
});

it("goes to the end at once when asked, from a throw too, and stays there", async () => {
  await reading(700);
  await scroll(-900);
  await act(async () => { goToEnd(ref.current); });
  expect(top).toBe(0);
  rows.push(["new", 80]);
  await draw();
  expect(top).toBe(0);
});

it("comes back to the row it was left at once the conversation holds it, and to the end when it was left there", async () => {
  await reading(700);
  await act(async () => root.unmount());
  const place = keptScroll(KEY);
  expect(place).toEqual({ anchor: "r9", offset: 0 });
  root = createRoot(host);
  top = 0;
  const held = rows;
  rows = [];
  await draw();
  rows = held;
  await draw();
  expect(top).toBe(-700);
  await act(async () => { goToEnd(ref.current); });
  await act(async () => root.unmount());
  expect(keptScroll(KEY)).toBeNull();
  root = createRoot(host);
});

it("comes back to its row as words that come late make it reachable, and takes the end once the keyboard takes room from a place that shows it as well", async () => {
  const all = rows;
  keepScroll(KEY, { anchor: "r3", offset: 0 });
  rows = all.slice(3, 6);
  await draw();
  rows = all.slice(3, 12);
  await draw();
  expect(seen("r3")).toBe(0);
  await act(async () => root.unmount());
  root = createRoot(host);
  keepScroll(KEY, { anchor: "r3", offset: -250 });
  [rows, top] = [all.slice(3, 9), 0];
  await draw();
  expect(top).toBe(0);
  room = 200;
  await laidOut();
  expect(top).toBe(0);
  rows.push(["new", 80]);
  await draw();
  expect(top).toBe(0);
});

it("holds a place come back to near the end as what stands over the box comes with its words", async () => {
  keepScroll(KEY, { anchor: "r15", offset: -90 });
  await draw();
  const at = seen("r15");
  expect([at, top]).toEqual([-90, -10]);
  rows.at(-1)![1] = 101;
  room = 350;
  await laidOut();
  expect(seen("r15")).toBe(at);
});

it("opens at the end where the row it was left at is gone", async () => {
  keepScroll(KEY, { anchor: "gone", offset: 0 });
  await draw();
  expect(top).toBe(0);
});

it("holds the place where what is held ends before the conversation does, as the page after joins, and stays at an end that was asked for", async () => {
  await draw(false);
  await scroll(0);
  await rests();
  expect(near.end).toHaveBeenCalled();
  const at = seen("r18");
  rows.push(["after", 300]);
  await draw(false);
  expect(seen("r18")).toBe(at);
  await act(async () => { goToEnd(ref.current); });
  rows.push(["newest", 300]);
  await draw();
  expect(top).toBe(0);
});

it("tells that the top nears two screens before it, so a throw goes on into the page before", async () => {
  await reading(500);
  expect(near.top).not.toHaveBeenCalled();
  await scroll(-900);
  expect(near.top).toHaveBeenLastCalledWith(true);
});

// The rows held are drawn before the page before is asked for, and one pull can reach the top of both: no other scroll follows it.
it("goes on telling a reader at the top as rows join over them, until enough stand there", async () => {
  await draw();
  await scroll(room - total());
  near.top.mockClear();
  rows.unshift(["o1", 100]);
  await draw();
  expect(near.top).toHaveBeenLastCalledWith(true);
  near.top.mockClear();
  rows.unshift(["o0", 2_000]);
  await draw();
  expect(near.top).not.toHaveBeenCalled();
});

it("tells of too little over the reader as it is laid out, before any scroll", async () => {
  rows = rows.slice(0, 5);
  await draw();
  expect(near.top).toHaveBeenLastCalledWith(false);
});

it("stays at a row brought into view on purpose", async () => {
  await draw();
  const row = words().querySelector<HTMLElement>('[data-scroll-anchor="r8"]')!;
  row.scrollIntoView = () => { top = -700; box().dispatchEvent(new Event("scroll")); };
  await act(async () => scrollToItem(row, { block: "center" }));
  await rests();
  const at = seen("r8");
  rows.push(["new", 80]);
  await draw();
  room = 250;
  await laidOut();
  expect(seen("r8")).toBe(at);
});
