// @vitest-environment jsdom
// A row whose group changes slides there from where it was drawn, and the rows it passes make room
// (operator decision 2026-12-03): what the list asks of the browser when a row moves, read from the slides it starts.
import { act, useRef, type CSSProperties } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ListMotion } from "./list-motion";

type Slide = { key: string; frames: Keyframe[] };
const ROW = 20;
/** Where a slide starts: `rows` rows below (or, negative, above) where the element now stands. */
const below = (rows: number) => `translateY(${rows * ROW}px)`;
let slides: Slide[] = [];

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  slides = [];
  // jsdom lays nothing out: every moving element stands one 20 px row below the one before it, in document order.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const top = [...document.querySelectorAll("[data-motion-key]")].indexOf(this) * ROW;
    return { top, height: ROW, bottom: top + ROW, left: 0, right: 0, width: 0, x: 0, y: top, toJSON: () => ({}) } as DOMRect;
  });
  Element.prototype.animate = function (this: Element, frames: Keyframe[] | PropertyIndexedKeyframes | null) {
    slides.push({ key: (this as HTMLElement).dataset.motionKey ?? "", frames: frames as Keyframe[] });
    return { id: "", cancel() {} } as unknown as Animation;
  };
  Element.prototype.getAnimations = () => [];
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

type Groups = { working: string[]; resting: string[]; restingOpen: boolean };

function List({ groups }: { groups: Groups }) {
  const root = useRef<HTMLDivElement>(null);
  return (
    <div ref={root} style={{ "--accent": "lit" } as CSSProperties}>
      <ListMotion root={root}>
        <h3 data-motion-key="head:working">작업 중</h3>
        <ul>{groups.working.map((id) => <li key={id} data-motion-key={`task:${id}`}>{id}</li>)}</ul>
        <button data-motion-key="fold:rest" data-motion-holds={groups.restingOpen ? undefined : groups.resting.map((id) => `task:${id}`).join(" ")}>쉬는 중</button>
        {groups.restingOpen ? <ul>{groups.resting.map((id) => <li key={id} data-motion-key={`task:${id}`}>{id}</li>)}</ul> : null}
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

const from = (key: string) => slides.find((slide) => slide.key === key && "transform" in (slide.frames[0] ?? {}))?.frames[0];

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

it("moves nothing under a reduced-motion setting", async () => {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: query === "(prefers-reduced-motion: reduce)" }));
  const list = await mount({ working: ["a"], resting: ["b"], restingOpen: true });
  await list.show({ working: ["b", "a"], resting: [], restingOpen: true });
  expect(slides).toEqual([]);
});
