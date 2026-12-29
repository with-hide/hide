// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../components/ui/dropdown-menu";
import { Sheet, SheetContent, SheetTitle } from "../components/ui/sheet";
import { SHEET_PULLED } from "../components/ui/sheet-pull";
import { followAppBack, pressBack } from "./appBack";
import { followPulledSheets, tapFelt } from "./appBridge";
import { followEdge, type Dragged } from "./edge";

// What the system back and a finger from the edge press, and what the page tells the app: the same one step, menu, sheet, then page.

let root: Root;
let container: HTMLElement;
let calls: unknown[][];
const pressed = vi.fn();
const inApp = (methods: string[]) => {
  vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
  vi.stubGlobal("Capacitor", { PluginHeaders: [{ name: "HideApp", methods: methods.map((name) => ({ name })) }], nativePromise: (...call: unknown[]) => { calls.push(call); return Promise.resolve({}); } });
};
const draw = (ui: React.ReactNode) => act(async () => root.render(ui));
const Page = ({ sheet = false, inside = false, onSheet = () => undefined }: { sheet?: boolean; inside?: boolean; onSheet?: (open: boolean) => void }) => (
  <>
    <button data-phone-back="page" onClick={() => pressed("page")} />
    <div inert><button data-phone-back="left" onClick={() => pressed("left")} /></div>
    <Sheet open={sheet} onOpenChange={onSheet}><SheetContent side="bottom"><SheetTitle>s</SheetTitle>{inside ? <button data-phone-back="step" onClick={() => pressed("step")} /> : null}</SheetContent></Sheet>
  </>
);

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // jsdom lays nothing out: every element is taken as drawn, which leaves what is inert to the page.
  vi.spyOn(Element.prototype, "getClientRects").mockReturnValue([{}] as never);
  calls = [];
  pressed.mockClear();
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
});
afterEach(async () => { await act(async () => root.unmount()); container.remove(); vi.unstubAllGlobals(); vi.restoreAllMocks(); });

it("presses the page's back, never one on a screen that is leaving, and says when there is none", async () => {
  await draw(<Page />);
  expect(pressBack()).toBe(true);
  expect(pressed.mock.calls).toEqual([["page"]]);
  await draw(null);
  expect(pressBack()).toBe(false);
});

it("closes an open sheet before the page goes back, and steps back inside the sheet before it closes", async () => {
  const onSheet = vi.fn();
  await draw(<Page sheet inside onSheet={onSheet} />);
  await act(async () => { pressBack(); });
  expect(pressed.mock.calls).toEqual([["step"]]);
  await draw(<Page sheet onSheet={onSheet} />);
  await act(async () => { pressBack(); });
  expect(onSheet).toHaveBeenCalledWith(false);
  expect(pressed.mock.calls).toEqual([["step"]]);
});

it("closes an open menu before the sheet or page it stands on", async () => {
  await draw(<><Page /><DropdownMenu defaultOpen><DropdownMenuTrigger>m</DropdownMenuTrigger><DropdownMenuContent><DropdownMenuItem>one</DropdownMenuItem></DropdownMenuContent></DropdownMenu></>);
  expect(document.querySelector('[role="menu"]')).not.toBeNull();
  await act(async () => { expect(pressBack()).toBe(true); });
  expect(document.querySelector('[role="menu"][data-state="open"]')).toBeNull();
  expect(pressed).not.toHaveBeenCalled();
  await act(async () => { pressBack(); });
  expect(pressed.mock.calls).toEqual([["page"]]);
});

it("tells the app only when whether there is anything to go back from changed, a sheet over the first screen included", async () => {
  inApp(["back"]);
  let can = false;
  let changed = () => undefined as void;
  const stop = followAppBack(() => can, (tell) => { changed = tell; return () => undefined; });
  changed();
  can = true;
  changed();
  changed();
  can = false;
  changed();
  await draw(<Page sheet />);
  expect(calls.map((call) => (call[2] as { can: boolean }).can)).toEqual([false, true, false, true]);
  expect(typeof (window as { hidePhoneBack?: unknown }).hidePhoneBack).toBe("function");
  stop();
});

it("asks nothing of an app built before it, and nothing of a browser", () => {
  inApp(["info", "openWeb"]);
  followAppBack(() => true, () => () => undefined)();
  tapFelt();
  expect(calls).toEqual([]);
  vi.unstubAllGlobals();
  expect(() => tapFelt()).not.toThrow();
});

it("taps once in an app that has the tap", () => {
  inApp(["tapFelt"]);
  tapFelt();
  expect(calls).toEqual([["HideApp", "tapFelt"]]);
});

function finger(type: string, x: number, y: number, at: number): void {
  const event = new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0 });
  Object.defineProperties(event, { pointerId: { value: 1 }, isPrimary: { value: true }, timeStamp: { value: at } });
  document.body.dispatchEvent(event);
}

it.each([
  ["past the middle", [[10, 0], [300, 400], [600, 800]], ["page"], true],
  ["flung", [[10, 0], [60, 40], [130, 80]], ["page"], true],
  ["let go before the middle", [[10, 0], [200, 600], [205, 1200]], [], false],
  ["from inside the page", [[60, 0], [400, 100], [900, 200]], [], null],
  ["down the page", [[10, 0], [12, 40]], [], null],
  // A thumb's scroll starts a little to the side.
  ["up the page after a slip to the right", [[10, 0], [16, 40], [18, 200]], [], null],
] as const)("a finger from the left edge, %s", async (name, path, presses, went) => {
  document.documentElement.setPointerCapture = vi.fn();
  document.documentElement.hasPointerCapture = vi.fn(() => false);
  await draw(<Page />);
  const dragged = { move: vi.fn(), stands: () => true, end: vi.fn((goes: (() => boolean) | null) => void goes?.()) } satisfies Dragged;
  const stop = followEdge(() => dragged);
  const [first, ...rest] = path;
  const y = (index: number) => (name === "down the page" ? index * 50 : name.startsWith("up the page") ? [0, -3, -90][index]! : 0);
  finger("pointerdown", first![0], 0, first![1]);
  rest.forEach(([x, at], index) => finger("pointermove", x, y(index + 1), at));
  finger("pointerup", path.at(-1)![0], y(rest.length), path.at(-1)![1]);
  expect(pressed.mock.calls.map(([tag]) => tag)).toEqual(presses);
  if (went === null) expect(dragged.end).not.toHaveBeenCalled();
  else expect(dragged.end.mock.calls.map(([goes]) => goes !== null)).toEqual([went]);
  stop();
});

it("leaves a finger from the edge to the page where there is nothing to go back from", async () => {
  await draw(null);
  const take = vi.fn(() => null);
  const stop = followEdge(take);
  finger("pointerdown", 10, 0, 0);
  finger("pointermove", 80, 0, 100);
  const touch = new Event("touchmove", { bubbles: true, cancelable: true });
  document.body.dispatchEvent(touch);
  expect(touch.defaultPrevented).toBe(false);
  expect(take).not.toHaveBeenCalled();
  // With a page over it, the same finger is the swipe's and the browser scrolls nothing for it.
  finger("pointerup", 80, 0, 200);
  await draw(<Page />);
  finger("pointerdown", 10, 0, 1000);
  finger("pointermove", 80, 0, 1100);
  const swiped = new Event("touchmove", { bubbles: true, cancelable: true });
  document.body.dispatchEvent(swiped);
  expect(swiped.defaultPrevented).toBe(true);
  stop();
});

it("goes back from nothing once another screen took the held one's place under the finger", async () => {
  document.documentElement.setPointerCapture = vi.fn();
  document.documentElement.hasPointerCapture = vi.fn(() => true);
  await draw(<Page />);
  let stands = true;
  const end = vi.fn();
  const stop = followEdge(() => ({ move: () => undefined, stands: () => stands, end }));
  finger("pointerdown", 10, 0, 0);
  finger("pointermove", 700, 0, 100);
  finger("pointermove", 900, 0, 200);
  stands = false;
  finger("pointerup", 900, 0, 900);
  expect(pressed).not.toHaveBeenCalled();
  expect(end).toHaveBeenCalledExactlyOnceWith(null);
  stop();
});

it("taps as a sheet is pulled closed, on whichever page follows it", () => {
  inApp(["tapFelt"]);
  followPulledSheets();
  document.body.dispatchEvent(new CustomEvent(SHEET_PULLED, { bubbles: true }));
  expect(calls).toEqual([["HideApp", "tapFelt"]]);
  document.removeEventListener(SHEET_PULLED, tapFelt);
});

it("says so as a finger's pull closes a sheet, and not as it settles back", async () => {
  const { followPull } = await import("../components/ui/sheet-pull");
  const pulled = vi.fn();
  document.addEventListener(SHEET_PULLED, pulled);
  const sheet = container.appendChild(document.createElement("div"));
  Object.defineProperty(sheet, "offsetHeight", { value: 400 });
  sheet.setPointerCapture = vi.fn();
  sheet.hasPointerCapture = vi.fn(() => false);
  const stop = followPull(sheet, null, () => undefined);
  const pull = (by: number) => ["pointerdown", "pointermove", "pointerup"].forEach((type, index) => {
    const event = new MouseEvent(type, { bubbles: true, clientX: 0, clientY: index === 0 ? 0 : by, button: 0 });
    Object.defineProperties(event, { pointerId: { value: 1 }, isPrimary: { value: true }, timeStamp: { value: index * 1000 } });
    sheet.dispatchEvent(event);
  });
  pull(60);
  expect(pulled).not.toHaveBeenCalled();
  pull(300);
  expect(pulled).toHaveBeenCalledTimes(1);
  stop();
  document.removeEventListener(SHEET_PULLED, pulled);
});
