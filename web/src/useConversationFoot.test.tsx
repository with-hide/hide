// @vitest-environment jsdom
import { act, useRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { CONVERSATION_RESIZED, forgetScrolls, keepScroll, scrollToItem } from "./conversationScroll";
import { useConversationFoot } from "./useConversationFoot";

// jsdom has no layout or ResizeObserver. Model the browser boundary, including clamping after a height change (a read
// past the end comes back at the end, as layout clamps it) unless `elastic` models iOS's bounce past the end;
// MutationObserver and the production hook are real. Expectations come from docs/ui-behavior/desk.md.
let height: number, client: number, top: number, elastic: boolean;
let root: Root, host: HTMLDivElement, box: HTMLDivElement;
let resize: (...targets: Element[]) => void;
let held: { current: boolean };
function Conversation({ queue = false, lines = ["one"], drawn = true, phone = false }: { queue?: boolean; lines?: string[]; drawn?: boolean; phone?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  held = useConversationFoot(ref, "test:conversation", drawn, phone);
  if (!drawn) return null;
  return <div ref={(node) => {
    ref.current = node;
    if (!node) return;
    box = node;
    Object.defineProperties(node, {
      scrollHeight: { configurable: true, get: () => height },
      clientHeight: { configurable: true, get: () => client },
      scrollTop: { configurable: true, get: () => (elastic ? top : (top = Math.max(0, Math.min(top, height - client)))), set: (value: number) => { top = Math.max(0, Math.min(value, height - client)); } },
    });
  }} tabIndex={0}><ol data-testid="messages">{lines.map((line) => <li key={line} data-scroll-anchor={line}>답변</li>)}</ol>{queue && <ol data-testid="queue"><li>다음 요청</li></ol>}</div>;
}
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  height = 1000; client = 200; top = 0; elastic = false;
  host = document.createElement("div"); document.body.append(host); root = createRoot(host);
  const observers = new Set<{ callback: ResizeObserverCallback; targets: Set<Element> }>();
  vi.stubGlobal("ResizeObserver", class {
    entry: { callback: ResizeObserverCallback; targets: Set<Element> };
    constructor(callback: ResizeObserverCallback) { this.entry = { callback, targets: new Set() }; observers.add(this.entry); }
    observe(target: Element) { this.entry.targets.add(target); }
    unobserve(target: Element) { this.entry.targets.delete(target); }
    disconnect() { observers.delete(this.entry); }
  });
  resize = (...targets) => {
    for (const { callback, targets: watched } of observers) {
      const changes = targets.filter((target) => watched.has(target)).map((target) => ({ target }) as ResizeObserverEntry);
      if (changes.length) callback(changes, {} as ResizeObserver);
    }
  };
});
afterEach(async () => { await act(async () => root.unmount()); host.remove(); vi.unstubAllGlobals(); forgetScrolls(); });
const draw = (queue = false, lines?: string[]) => act(async () => root.render(<Conversation queue={queue} lines={lines} />));
const scroll = () => box.dispatchEvent(new Event("scroll"));

it("follows a newly inserted waiting list and its later growth without a resize of the original list", async () => {
  await draw(); expect(top).toBe(800);
  height += 80; await draw(true); expect(top).toBe(880);
  height += 53; resize(box.lastElementChild!); expect(top).toBe(933);
  height += 52; resize(box.lastElementChild!); expect(top).toBe(985);
  height -= 185; await draw(false); expect(top).toBe(800);
});

// Desk's room draws nothing until its data comes, and a phone thread's box goes while its Views cover it.
it("starts on a box drawn after the conversation, and on the box drawn again after it went", async () => {
  await act(async () => root.render(<Conversation drawn={false} />));
  await draw(); expect(top).toBe(800);
  await act(async () => root.render(<Conversation drawn={false} />));
  top = 0; await draw(); expect(top).toBe(800);
  height += 100; resize(box.firstElementChild!); expect(top).toBe(900);
});

it("keeps following after an automatic shrink and restoration without operator input", async () => {
  await draw();
  height = 200; box.scrollTop = top; // Browser clamps while content is briefly short.
  height = 1000; scroll(); resize(box.firstElementChild!);
  expect(held.current).toBe(true); expect(top).toBe(800);
});

it("stays where the operator left the end by a little when a message above grows and the list holds what they read", async () => {
  await draw();
  box.dispatchEvent(new WheelEvent("wheel", { deltaY: -30, bubbles: true })); box.scrollTop = 770; scroll();
  height += 40; box.scrollTop = 810; scroll(); resize(box.firstElementChild!);
  expect(held.current).toBe(false); expect(top).toBe(810);
  box.scrollTop = 840; scroll(); expect(held.current).toBe(true);
});

it("keeps the end in the same frame its list says it laid out taller", async () => {
  await draw();
  height += 210; box.dispatchEvent(new Event(CONVERSATION_RESIZED)); expect(top).toBe(1010);
});

it.each(["wheel", "key", "drag", "touch"])("lets the operator leave with %s and follows again at the end", async (way) => {
  await draw();
  if (way === "wheel") box.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, bubbles: true }));
  if (way === "key") box.dispatchEvent(new KeyboardEvent("keydown", { key: "PageUp", bubbles: true }));
  if (way === "drag") box.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  if (way === "touch") {
    box.dispatchEvent(new TouchEvent("touchstart", { touches: [{ clientY: 100 } as Touch], bubbles: true }));
    box.dispatchEvent(new TouchEvent("touchmove", { touches: [{ clientY: 200 } as Touch], bubbles: true }));
  }
  box.scrollTop = 500; scroll();
  window.dispatchEvent(new Event("pointerup"));
  height += 100; resize(box.firstElementChild!);
  expect(top).toBe(500);
  box.scrollTop = height; scroll(); height += 100; resize(box.firstElementChild!);
  expect(top).toBe(1000);
});

// Operator report 2026-12-11: the phone read a thread's page again as its row moved, mid-flick, and the conversation took
// that for leaving and coming back; the place it kept then pulled each step of the finger's coast, which no touch marks, back.
it("follows a touch's coast through lines drawn again while the conversation stays open", async () => {
  await draw();
  box.getBoundingClientRect = () => ({ top: 0, bottom: 200 } as DOMRect);
  box.dispatchEvent(new TouchEvent("touchstart", { touches: [{ clientY: 100 } as Touch], bubbles: true }));
  box.dispatchEvent(new TouchEvent("touchmove", { touches: [{ clientY: 200 } as Touch], bubbles: true }));
  box.scrollTop = 600; scroll();
  box.dispatchEvent(new TouchEvent("touchend", { touches: [], bubbles: true }));
  const place = () => { for (const item of box.querySelectorAll<HTMLElement>("li")) item.getBoundingClientRect = () => ({ top: 300 - top, bottom: 400 - top } as DOMRect); };
  place();
  await draw(false, ["one", "two"]); place();
  for (const coast of [560, 520, 490]) { box.scrollTop = coast; scroll(); expect(top).toBe(coast); }
  height += 100; resize(box.firstElementChild!); expect(top).toBe(490);
});

// iOS reports a scrollTop past the end while a finger pulls a box at its end and while it springs back (measured in the
// simulator, operator report 2026-12-11); writing the end back on each of those scroll events cut the bounce short.
it("leaves an elastic pull past the end to the platform while following the end", async () => {
  await draw(); expect(top).toBe(800);
  elastic = true;
  box.dispatchEvent(new TouchEvent("touchstart", { touches: [{ clientY: 300 } as Touch], bubbles: true }));
  for (const past of [817, 834, 851]) {
    box.dispatchEvent(new TouchEvent("touchmove", { touches: [{ clientY: 300 - (past - 800) } as Touch], bubbles: true }));
    top = past; scroll(); expect(top).toBe(past);
  }
  box.dispatchEvent(new TouchEvent("touchend", { touches: [], bubbles: true }));
  for (const back of [830, 805, 800]) { top = back; scroll(); expect(top).toBe(back); }
  height += 100; resize(box.firstElementChild!); expect(top).toBe(900);
});

it("holds a remembered item through automatic movement until the operator scrolls", async () => {
  keepScroll("test:conversation", { anchor: "one", offset: 0 });
  await draw();
  const item = box.querySelector<HTMLElement>("li")!;
  item.getBoundingClientRect = () => ({ top: 500 - top, bottom: 600 - top } as DOMRect);
  resize(box.firstElementChild!); expect(top).toBe(500);
  box.scrollTop = 300; scroll(); resize(box.firstElementChild!); expect(top).toBe(500);
  box.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, bubbles: true }));
  box.scrollTop = 300; scroll(); resize(box.firstElementChild!); expect(top).toBe(300);
});

// A bot's room on the phone left a little above its end under the keyboard and opened again with all the room (mission-186). In the short
// one the words fit the box until the keyboard comes, so how far it scrolls changes with the box and says nothing of new words.
it.each([["long", true, 1000, 200], ["short", true, 200, 200], ["long", false, 1000, 200]])("a place come back to that shows the end of a %s conversation as well goes to the end as the box alone gets shorter, on the phone %s", async (_, phone, words, room) => {
  const all = words - room;
  [height, client] = [words, room];
  keepScroll("test:conversation", { anchor: "one", offset: 0 });
  await act(async () => root.render(<Conversation phone={phone} />));
  box.querySelector<HTMLElement>("li")!.getBoundingClientRect = () => ({ top: all - 20 - top, bottom: words - top } as DOMRect);
  resize(box.firstElementChild!);
  const held = top;
  // Words that join in the layout that takes the room are not what was seen there: the place is held.
  height += 200; client -= 60; resize(box, box.firstElementChild!); expect(top).toBe(Math.max(0, all - 20));
  height -= 200; client += 60; resize(box, box.firstElementChild!); expect(top).toBe(held);
  client -= 60; resize(box); expect(top).toBe(phone ? words - client : held);
});

it("holds a place further up on the phone as the box alone gets shorter", async () => {
  keepScroll("test:conversation", { anchor: "one", offset: 0 });
  await act(async () => root.render(<Conversation phone />));
  box.querySelector<HTMLElement>("li")!.getBoundingClientRect = () => ({ top: 500 - top, bottom: 600 - top } as DOMRect);
  resize(box.firstElementChild!); expect(top).toBe(500);
  client = 100; resize(box); expect(top).toBe(500);
});

it("does not take editing or composition keys as conversation scrolling", async () => {
  await draw();
  const input = document.createElement("textarea"); box.firstElementChild!.append(input);
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
  box.dispatchEvent(new KeyboardEvent("keydown", { key: "PageUp", isComposing: true, bubbles: true }));
  height += 100; resize(box.firstElementChild!); expect(top).toBe(900);
});

it("lets several small upward wheel steps leave the end without snapping back", async () => {
  await draw();
  for (let step = 1; step <= 8; step += 1) {
    box.dispatchEvent(new WheelEvent("wheel", { deltaY: -10, bubbles: true }));
    box.scrollTop -= 10; scroll(); expect(top).toBe(800 - step * 10);
  }
  height += 100; resize(box.firstElementChild!); expect(top).toBe(720);
  box.dispatchEvent(new WheelEvent("wheel", { deltaY: 100, bubbles: true }));
  box.scrollTop = 880; scroll(); expect(top).toBe(900);
});

// Chromium scrolls before it tells a passive listener: in a short conversation one quick wheel is at the top already when
// its event comes (measured on a 400 px conversation, 2026-12-16).
it("stays at the top one quick wheel reached before its event came", async () => {
  height = 600;
  await draw(); expect(top).toBe(400);
  top = 0;
  box.dispatchEvent(new WheelEvent("wheel", { deltaY: -400, bubbles: true }));
  scroll(); expect(top).toBe(0);
  height += 100; resize(box.firstElementChild!); expect(top).toBe(0);
});

// Nothing stands above, so there is nothing to leave for: the first line past the fold is followed.
it("keeps following when a wheel turns up over a conversation that fits", async () => {
  height = 200;
  await draw(); expect(top).toBe(0);
  box.dispatchEvent(new WheelEvent("wheel", { deltaY: -400, bubbles: true }));
  height = 500; resize(box.firstElementChild!); expect(top).toBe(300);
});

it("releases a remembered item when the operator drags downward", async () => {
  keepScroll("test:conversation", { anchor: "one", offset: 0 });
  await draw();
  const item = box.querySelector<HTMLElement>("li")!;
  item.getBoundingClientRect = () => ({ top: 400 - top, bottom: 500 - top } as DOMRect);
  resize(box.firstElementChild!); expect(top).toBe(400);
  box.dispatchEvent(new MouseEvent("pointerdown", { button: 0, bubbles: true }));
  box.scrollTop = 500; scroll(); window.dispatchEvent(new Event("pointerup"));
  height += 100; resize(box.firstElementChild!); expect(top).toBe(500);
});

it.each([false, true])("allows an explicit find/quote/question jump when a remembered position is %s", async (remembered) => {
  if (remembered) keepScroll("test:conversation", { anchor: "one", offset: 0 });
  await draw();
  const item = box.querySelector<HTMLElement>("li")!;
  item.getBoundingClientRect = () => ({ top: 400 - top, bottom: 500 - top } as DOMRect);
  resize(box.firstElementChild!);
  item.scrollIntoView = () => { box.scrollTop = 250; scroll(); };
  scrollToItem(item, { block: "center" });
  height += 100; resize(box.firstElementChild!); expect(top).toBe(250);
});

it("does not release following for a stationary press or right click on content", async () => {
  await draw();
  const item = box.querySelector<HTMLElement>("li")!;
  for (const button of [0, 2]) {
    item.dispatchEvent(new MouseEvent("pointerdown", { button, bubbles: true }));
    height = 200; box.scrollTop = top; height = 1000; scroll();
    window.dispatchEvent(new Event("pointerup"));
    expect(top).toBe(800);
  }
});

it("lets a nested code block take its own wheel input without releasing the conversation", async () => {
  await draw();
  const code = document.createElement("pre"); box.firstElementChild!.append(code);
  code.style.overflowY = "auto";
  Object.defineProperties(code, { scrollHeight: { value: 500 }, clientHeight: { value: 100 } });
  code.scrollTop = 100;
  code.dispatchEvent(new WheelEvent("wheel", { deltaY: -10, bubbles: true }));
  height += 100; resize(box.firstElementChild!); expect(top).toBe(900);
});

it.each([false, true])("allows focus navigation to an offscreen control when a remembered position is %s", async (remembered) => {
  if (remembered) keepScroll("test:conversation", { anchor: "one", offset: 0 });
  await draw();
  box.getBoundingClientRect = () => ({ top: 0, bottom: 200 } as DOMRect);
  const item = box.querySelector<HTMLElement>("li")!;
  item.getBoundingClientRect = () => ({ top: 400 - top, bottom: 500 - top } as DOMRect);
  resize(box.firstElementChild!);
  const button = document.createElement("button"); item.append(button);
  // Focus reveals its control before focusin, then queues the scroll event (real Chromium order).
  box.scrollTop = 100;
  button.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
  scroll();
  height += 100; resize(box.firstElementChild!); expect(top).toBe(100);
});

it("keeps following when focus moves between already visible controls", async () => {
  await draw();
  const button = document.createElement("button"); box.firstElementChild!.append(button);
  button.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
  height += 100; resize(box.firstElementChild!); expect(top).toBe(900);
});
