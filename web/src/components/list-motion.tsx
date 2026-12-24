import { Component, type ReactNode, type RefObject } from "react";

/**
 * A list whose rows slide to their new place when a change moves them, rather
 * than jumping (operator decision 2026-12-03): a 태스크 row whose state
 * changes travels to its new group, the rows it passes make room, and it lands
 * with a light that fades. Every element that can move carries
 * `data-motion-key`, one name per thing that holds across a re-render even
 * when the row is drawn again in another group's list; a folded group that
 * holds rows it does not draw names them in `data-motion-holds`, so a row
 * that comes out of it starts from the fold's line. A row whose mark changed
 * while it moved to another list keeps the mark's change of colour and fill
 * (`status-mark-circle`), as a row that stays in its list does.
 *
 * One change moves once (operator decision 2026-12-06): only an element
 * whose place in the order of moving things changed slides, the row that
 * moved and the rows it passed, or one that arrived from another list. A row
 * that only shifted because a line came or went above it (a row's line two,
 * a result line, a chip) keeps its place in the order and lands at once, and
 * a slide still running is left to finish unless this update moves its
 * element again, so an update that reorders nothing never starts one over.
 *
 * The places are read right before React writes the change
 * (`getSnapshotBeforeUpdate`) and right after it, in the same task, so a
 * scrolled list or a stuck head reads the same in both; each moved element
 * then plays from where it was drawn, a slide already running included. A
 * reduced-motion setting, a host with no Web Animations, or an update that
 * brings the list its `root` (a phone list that was not whole yet) moves nothing.
 */

/** What `getSnapshotBeforeUpdate` read of one key: the element, its place in the order and where it was drawn, its mark's paint. */
type Before = { element: HTMLElement | null; index: number; top: number; mark: Paint | null };
type Paint = { className: string; fillOpacity: string };

const MOTION_ID = "list-motion";
const EASE = "cubic-bezier(0.2, 0.8, 0.2, 1)";

/** A name for one moving thing, written by every row and head the list draws. */
export function motionKey(kind: string, ...ids: (string | number)[]): string {
  return [kind, ...ids].join(":");
}

export class ListMotion extends Component<{ root: RefObject<HTMLElement | null>; children: ReactNode }> {
  override getSnapshotBeforeUpdate(before: { root: RefObject<HTMLElement | null> }): Map<string, Before> | null {
    const root = this.props.root.current;
    return root && before.root === this.props.root && moves() ? readPlaces(root) : null;
  }

  override componentDidUpdate(_props: unknown, _state: unknown, before: Map<string, Before> | null) {
    const root = this.props.root.current;
    if (root && before) play(root, before);
  }

  override render() {
    return this.props.children;
  }
}

function moves(): boolean {
  return typeof Element.prototype.animate === "function" && !(window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false);
}

function movers(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>("[data-motion-key]")];
}

function readPlaces(root: HTMLElement): Map<string, Before> {
  const places = new Map<string, Before>();
  const held: [string, number, number][] = [];
  movers(root).forEach((element, index) => {
    const top = element.getBoundingClientRect().top;
    places.set(element.dataset.motionKey!, { element, index, top, mark: paintOf(element) });
    for (const key of (element.dataset.motionHolds ?? "").split(" ")) if (key) held.push([key, index, top]);
  });
  for (const [key, index, top] of held) if (!places.has(key)) places.set(key, { element: null, index, top, mark: null });
  return places;
}

function markCircle(element: HTMLElement): SVGElement | null {
  return element.querySelector<SVGElement>(".status-mark-circle");
}

function paintOf(element: HTMLElement): Paint | null {
  const circle = markCircle(element);
  return circle ? { className: circle.getAttribute("class") ?? "", fillOpacity: circle.getAttribute("fill-opacity") ?? "" } : null;
}

function seconds(root: HTMLElement, token: string): number {
  return Number.parseFloat(getComputedStyle(root).getPropertyValue(token)) || 0;
}

function play(root: HTMLElement, before: Map<string, Before>) {
  // What changed its place in the order, or arrived from another list; a shift of height alone keeps the place.
  const now = movers(root).filter((element, index) => {
    const was = before.get(element.dataset.motionKey!);
    return was !== undefined && (was.element !== element || was.index !== index);
  });
  // A slide still running is part of where `before` read the element; end it before reading where it now stands.
  for (const element of now) for (const running of element.getAnimations()) if (running.id === MOTION_ID) running.cancel();
  const places = now.map((element) => element.getBoundingClientRect());
  const move = seconds(root, "--motion-list-move") * 1000;
  now.forEach((element, index) => {
    const was = before.get(element.dataset.motionKey!);
    if (!was) return;
    const { top, height } = places[index]!;
    // A long list slides what a person can see of it: a row that starts and ends past the same edge of the window would only cost a layer.
    if (Math.max(was.top, top) + height < 0 || Math.min(was.top, top) > window.innerHeight) return;
    const arrived = was.element !== element;
    const dy = was.top - top;
    if (Math.abs(dy) >= 1) {
      const from = was.element === null ? { transform: `translateY(${dy}px)`, opacity: 0 } : { transform: `translateY(${dy}px)` };
      const slide = element.animate([from, { transform: "none", opacity: 1 }], { duration: move, easing: EASE });
      slide.id = MOTION_ID;
    }
    if (arrived && Math.abs(dy) >= 1) light(root, element);
    if (arrived && was.mark) carryPaint(element, was.mark);
  });
}

/**
 * A row that is new to the list, such as the agent just started on the phone: it comes in from above its place with the light an
 * arriving row has, the list's `scroller` back at its top, or no further down than shows the row.
 */
export function arrive(root: HTMLElement, element: HTMLElement, scroller: Element) {
  const still = !moves();
  const { top, height } = element.getBoundingClientRect();
  const under = scroller.scrollTop + top - scroller.getBoundingClientRect().top;
  const room = scroller.clientHeight;
  const go = () => scroller.scrollTo({ top: under + 2 * height > room ? under - (room - height) / 2 : 0, behavior: still ? "auto" : "smooth" });
  // Two frames on: WebKit drops a smooth scroll begun before it drew the place the list was just put back at (`useKeptTop`).
  requestAnimationFrame(() => requestAnimationFrame(go));
  if (still) return;
  element.animate([{ transform: "translateY(-50%)", opacity: 0 }, { transform: "none", opacity: 1 }], { duration: seconds(root, "--motion-list-move") * 1000, easing: EASE });
  light(root, element);
}

/** The light an arriving row lands with, which fades. */
function light(root: HTMLElement, element: HTMLElement) {
  const color = getComputedStyle(root).getPropertyValue("--accent");
  if (color) element.animate([{ backgroundColor: color, offset: 0 }], { duration: seconds(root, "--motion-row-arrive") * 1000, easing: "ease-out" });
}

/**
 * A row drawn again in another list starts with its old mark's paint, set
 * with no transition, and changes to the new one through the circle's own
 * transition, as a row that stayed would; the attributes React wrote are put
 * back as they were.
 */
function carryPaint(element: HTMLElement, was: Paint) {
  const circle = markCircle(element);
  const now = circle ? paintOf(element) : null;
  if (!circle || !now || (now.className === was.className && now.fillOpacity === was.fillOpacity)) return;
  circle.style.transition = "none";
  circle.setAttribute("class", was.className);
  circle.setAttribute("fill-opacity", was.fillOpacity);
  getComputedStyle(circle).getPropertyValue("fill");
  circle.style.transition = "";
  circle.setAttribute("class", now.className);
  circle.setAttribute("fill-opacity", now.fillOpacity);
}
