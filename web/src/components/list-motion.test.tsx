// @vitest-environment jsdom
// A row whose group changes slides there from where it was drawn, and the rows it passes make room
// (operator decision 2026-12-03); one change moves once (operator decision 2026-12-06): a row that only
// shifted because a line came above it lands without a slide, and an update that reorders nothing leaves
// a running slide to finish instead of starting it over. What the list asks of the browser, read from the slides it starts.
import { act, useRef, type CSSProperties } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ListMotion } from "./list-motion";

/** One slide the list started: the element's key, its frames and options, and the running animation the stub plays. */
type Slide = { key: string; frames: Keyframe[]; options: KeyframeAnimationOptions; animation: FakeAnimation };
type FakeAnimation = { id: string; playState: AnimationPlayState; currentTime: number; duration: number; offset: number; cancelled: boolean };
const ROW = 20;
const MOVE_MS = 500;
/** Where a slide starts: `rows` rows below (or, negative, above) where the element now stands. */
const below = (rows: number) => `translateY(${rows * ROW}px)`;
let slides: Slide[] = [];
const running = new WeakMap<Element, FakeAnimation[]>();

/** How far a running slide still holds its element from its place: linear, which is all the list reads. */
const holds = (animation: FakeAnimation) => (animation.playState === "running" ? animation.offset * (1 - animation.currentTime / animation.duration) : 0);

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  slides = [];
  // jsdom lays nothing out: every moving element stands under the ones before it, in document order, as tall as its
  // `data-h` (one 20 px row by default), and is drawn where its running slides hold it, as a browser draws a transform.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const all = [...document.querySelectorAll<HTMLElement>("[data-motion-key]")];
    const height = (element: HTMLElement) => Number(element.dataset.h ?? ROW);
    const index = all.indexOf(this as HTMLElement);
    const top = all.slice(0, index).reduce((sum, element) => sum + height(element), 0) + (running.get(this) ?? []).reduce((sum, animation) => sum + holds(animation), 0);
    const h = height(this as HTMLElement);
    return { top, height: h, bottom: top + h, left: 0, right: 0, width: 0, x: 0, y: top, toJSON: () => ({}) } as DOMRect;
  });
  Element.prototype.animate = function (this: Element, frames: Keyframe[] | PropertyIndexedKeyframes | null, options?: number | KeyframeAnimationOptions) {
    const first = (frames as Keyframe[])[0] ?? {};
    const offset = typeof first.transform === "string" ? Number.parseFloat(first.transform.replace("translateY(", "")) : 0;
    const timing = options as KeyframeAnimationOptions;
    const animation: FakeAnimation = { id: "", playState: "running", currentTime: 0, duration: Number(timing.duration), offset, cancelled: false };
    running.set(this, [...(running.get(this) ?? []), animation]);
    slides.push({ key: (this as HTMLElement).dataset.motionKey ?? "", frames: frames as Keyframe[], options: timing, animation });
    return Object.assign(animation, {
      cancel() { animation.cancelled = true; animation.playState = "idle"; },
      effect: { getComputedTiming: () => ({ endTime: animation.duration }) },
    }) as unknown as Animation;
  };
  Element.prototype.getAnimations = function (this: Element) {
    return (running.get(this) ?? []).filter((animation) => animation.playState === "running") as unknown as Animation[];
  };
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  // @ts-expect-error jsdom has no Web Animations; the stub goes with the test.
  delete Element.prototype.animate;
  // @ts-expect-error as above.
  delete Element.prototype.getAnimations;
  document.body.replaceChildren();
});

/** A row and how many 20 px lines it draws (its line two, a result line). */
type Row = string | { id: string; lines: number };
type Groups = { working: Row[]; resting: Row[]; restingOpen: boolean };
const id = (row: Row) => (typeof row === "string" ? row : row.id);
const tall = (row: Row) => (typeof row === "string" ? undefined : String(row.lines * ROW));

function List({ groups }: { groups: Groups }) {
  const root = useRef<HTMLDivElement>(null);
  const item = (row: Row) => <li key={id(row)} data-motion-key={`task:${id(row)}`} data-h={tall(row)}>{id(row)}</li>;
  return (
    <div ref={root} style={{ "--accent": "lit", "--motion-list-move": String(MOVE_MS / 1000) } as CSSProperties}>
      <ListMotion root={root}>
        <h3 data-motion-key="head:working">작업 중</h3>
        <ul>{groups.working.map(item)}</ul>
        <button data-motion-key="fold:rest" data-motion-holds={groups.restingOpen ? undefined : groups.resting.map((row) => `task:${id(row)}`).join(" ")}>쉬는 중</button>
        {groups.restingOpen ? <ul>{groups.resting.map(item)}</ul> : null}
      </ListMotion>
    </div>
  );
}

async function mount(groups: Groups): Promise<{ root: Root; show: (next: Groups) => Promise<void> }> {
  const host = document.createElement("div"); document.body.append(host);
  const root = createRoot(host);
  await act(async () => root.render(<List groups={groups} />));
  slides = [];
  return { root, show: async (next) => { await act(async () => root.render(<List groups={next} />)); } };
}

const moving = (key: string) => slides.filter((slide) => slide.key === key && "transform" in (slide.frames[0] ?? {}));
const from = (key: string) => moving(key)[0]?.frames[0];

it("slides a row that starts working from its place in 쉬는 중 to the top of 작업 중, and moves the rows it passes", async () => {
  const list = await mount({ working: ["a"], resting: ["b", "c"], restingOpen: true });
  // Before, in rows: head 0, a 1, fold 2, b 3, c 4. After: head 0, b 1, a 2, fold 3, c 4.
  await list.show({ working: ["b", "a"], resting: ["c"], restingOpen: true });
  expect(from("task:b")).toEqual({ transform: below(2) });
  expect(from("task:a")).toEqual({ transform: below(-1) });
  expect(from("fold:rest")).toEqual({ transform: below(-1) });
  expect(from("task:c")).toBeUndefined();
  // The row that arrived in a new group lands with a light that fades; the rows that made room do not.
  expect(slides.filter((slide) => "backgroundColor" in (slide.frames[0] ?? {})).map((slide) => slide.key)).toEqual(["task:b"]);
});

it("brings a row out of a folded 쉬는 중 from the fold's own line, fading in", async () => {
  const list = await mount({ working: ["a"], resting: ["b"], restingOpen: false });
  // Before, in rows: head 0, a 1, fold 2 holding b. After: head 0, b 1, a 2, fold 3.
  await list.show({ working: ["b", "a"], resting: [], restingOpen: false });
  expect(from("task:b")).toEqual({ transform: below(1), opacity: 0 });
});

it("lands the rows under a row that gained a line without a slide", async () => {
  const list = await mount({ working: ["a", "b"], resting: ["c"], restingOpen: true });
  // a's result line comes: everything under it stands one row lower, and nothing moved in the order.
  await list.show({ working: [{ id: "a", lines: 2 }, "b"], resting: ["c"], restingOpen: true });
  expect(slides).toEqual([]);
});

it("slides the rows a moving row passes and lands the one a line above only shifted", async () => {
  const list = await mount({ working: ["a", "b", "c", "d"], resting: [], restingOpen: true });
  // Before, in rows: head 0, a 1, b 2, c 3, d 4. After: head 0, c 1, a 2 (two lines), b 4, d 5.
  await list.show({ working: ["c", { id: "a", lines: 2 }, "b", "d"], resting: [], restingOpen: true });
  expect(from("task:c")).toEqual({ transform: below(2) });
  expect(from("task:a")).toEqual({ transform: below(-1) });
  // b was passed by c, so it slides from where it was drawn, a's new line included.
  expect(from("task:b")).toEqual({ transform: below(-2) });
  // d kept its place in the order: a's line alone moved it, and it lands at once.
  expect(from("task:d")).toBeUndefined();
});

it("leaves a running slide to finish when a line comes while it runs, never starting it over", async () => {
  const list = await mount({ working: ["a"], resting: ["b", "c"], restingOpen: true });
  await list.show({ working: ["b", "a"], resting: ["c"], restingOpen: true });
  const first = slides.filter((slide) => "transform" in (slide.frames[0] ?? {}));
  expect(first.map((slide) => slide.key)).toEqual(["task:b", "task:a", "fold:rest"]);
  // Halfway through, b's result line comes and pushes a and the fold, still sliding, one row further down.
  for (const slide of first) slide.animation.currentTime = MOVE_MS / 2;
  slides = [];
  await list.show({ working: [{ id: "b", lines: 2 }, "a"], resting: ["c"], restingOpen: true });
  // Nothing reordered: the running slides keep their course to the new places, and none starts again.
  expect(first.some((slide) => slide.animation.cancelled)).toBe(false);
  expect(slides).toEqual([]);
});

it("moves nothing when an update while a slide runs changes no place", async () => {
  const list = await mount({ working: ["a"], resting: ["b"], restingOpen: true });
  await list.show({ working: ["b", "a"], resting: [], restingOpen: true });
  const first = [...slides];
  for (const slide of first) slide.animation.currentTime = MOVE_MS / 2;
  slides = [];
  await list.show({ working: ["b", "a"], resting: [], restingOpen: true });
  expect(slides).toEqual([]);
  expect(first.some((slide) => slide.animation.cancelled)).toBe(false);
});

it("moves nothing under a reduced-motion setting", async () => {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: query === "(prefers-reduced-motion: reduce)" }));
  const list = await mount({ working: ["a"], resting: ["b"], restingOpen: true });
  await list.show({ working: ["b", "a"], resting: [], restingOpen: true });
  expect(slides).toEqual([]);
});

it("slides no row that starts and ends past the same edge of the window, and one that crosses it", async () => {
  vi.stubGlobal("innerHeight", 10 * ROW);
  const rows = Array.from({ length: 40 }, (_, at) => `r${at}`);
  const list = await mount({ working: rows, resting: [], restingOpen: true });
  // The last row comes to the top, and every other makes room for it one row down.
  await list.show({ working: ["r39", ...rows.slice(0, 39)], resting: [], restingOpen: true });
  expect(from("task:r39")).toEqual({ transform: below(39) });
  expect(from("task:r0")).toEqual({ transform: below(-1) });
  expect(from("task:r30")).toBeUndefined();
});
