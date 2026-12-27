// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useUiStore } from "../ui";
import { followAppKeyboard } from "./appKeyboard";

// What the apps' page has ready before the keyboard comes or goes: a sheet laid out over it, and what the app is told goes with it.
// jsdom lays nothing out, so each element says where it stands.

const WHOLE = 874;
const KEYBOARD = 335;
let told: unknown[];
let stop: () => void;
let view: EventTarget & { innerHeight: number };
const root = document.documentElement;
const at = <T extends Element>(element: T, top: number): T => Object.assign(element, { getBoundingClientRect: () => ({ top }) as DOMRect });
const make = (html: string): HTMLElement => {
  document.body.innerHTML = html;
  return document.body;
};
/** The web view as tall as the keyboard leaves it. */
const keyboard = (height: number) => {
  view.innerHeight = WHOLE - height;
  view.dispatchEvent(new Event("resize"));
};
const press = (target: Element, end: "pointerup" | "pointercancel" | null = "pointerup") => {
  target.dispatchEvent(new Event("pointerdown", { bubbles: true }));
  vi.advanceTimersByTime(20);
  if (end) target.dispatchEvent(new Event(end, { bubbles: true }));
};
const start = () => {
  stop?.();
  stop = followAppKeyboard(view as unknown as Window);
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "performance"] });
  localStorage.clear();
  told = [];
  vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
  vi.stubGlobal("Capacitor", { PluginHeaders: [{ name: "HideApp", methods: [{ name: "ride" }] }], nativePromise: (_plugin: string, _method: string, said: unknown) => { told.push(said); return Promise.resolve({}); } });
  vi.stubGlobal("DOMMatrixReadOnly", class { m42: number; constructor(transform: string) { this.m42 = Number(/translateY\((\d+)px\)/.exec(transform)?.[1]); } });
  view = Object.assign(new EventTarget(), { innerHeight: WHOLE });
  start();
});
afterEach(() => {
  stop();
  document.body.replaceChildren();
  useUiStore.setState({ escapeLayers: [] });
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("a sheet opened on a field", () => {
  const open = (moved: number) => {
    make(`<div id="root"></div><div data-slot="sheet-content" data-side="bottom" data-state="open" style="transform: translateY(${moved}px)"><textarea></textarea></div>`);
    document.querySelector("textarea")!.focus();
  };
  const leave = () => {
    document.querySelector("textarea")!.blur();
    keyboard(0);
  };
  /** What the sheet and the page under it are laid out by (mobile.css). */
  const laid = () => ({ comes: root.dataset.phoneKeyboardComes !== undefined, keyboard: root.style.getPropertyValue("--phone-keyboard-height"), page: root.style.getPropertyValue("--phone-page-height") });
  const FREE = { comes: false, keyboard: "", page: "" };

  it("stands over the keyboard it last had from the first, in the app opened again too, and the page under it stands as it was", () => {
    open(280);
    // The very first is taken for a small one, and followed as it comes taller.
    expect(laid()).toEqual({ comes: true, keyboard: "297px", page: "874px" });
    keyboard(KEYBOARD);
    expect(laid()).toEqual({ comes: false, keyboard: "", page: "874px" });
    leave();
    expect(laid()).toEqual(FREE);
    start();
    open(280);
    expect(laid()).toEqual({ comes: true, keyboard: "335px", page: "874px" });
    keyboard(200);
    expect(laid().comes).toBe(true);
    keyboard(KEYBOARD);
    expect(laid()).toEqual({ comes: false, keyboard: "", page: "874px" });
    leave();
    expect(laid()).toEqual(FREE);
  });

  it("goes down to the foot of the screen when no keyboard comes, as with one of its own connected, and expects none the next time", () => {
    localStorage.setItem("hide.phone.keyboard-height", "335");
    open(280);
    expect(laid().comes).toBe(true);
    vi.advanceTimersByTime(1000);
    expect(laid().comes).toBe(false);
    leave();
    open(280);
    expect(laid().comes).toBe(false);
  });

  it("still knows its keyboard after one closed before that came", () => {
    localStorage.setItem("hide.phone.keyboard-height", "335");
    open(280);
    leave();
    open(280);
    expect(laid().keyboard).toBe("335px");
  });

  it("does not jump when it stands already and its field is pressed", () => {
    localStorage.setItem("hide.phone.keyboard-height", "335");
    open(0);
    expect(laid().comes).toBe(false);
  });
});

describe("what the app is told goes with the keyboard", () => {
  /** A conversation from 110 down, its words `left` from their end, and its box from 711. */
  const talk = (left: number, over = "") => {
    const page = make(`<div data-phone-page="top"><main><div data-phone-talk><div data-desk-thread-conversation><p>words</p></div></div><div data-phone-over-box>${over}</div><footer data-phone-box><textarea></textarea><button>send</button></footer></main></div>`);
    Object.defineProperties(at(page.querySelector("[data-desk-thread-conversation]")!, 110), { scrollHeight: { value: 2000 }, clientHeight: { value: 600 }, scrollTop: { value: 1400 - left } });
    at(page.querySelector("[data-phone-talk]")!, 110);
    at(page.querySelector("[data-phone-over-box]")!, 711);
    at(page.querySelector("[data-phone-box]")!, 760);
    return { box: page.querySelector("textarea")!, words: page.querySelector("p")!, send: page.querySelector("button")! };
  };

  it("is the box with the words at their end, up and down again", () => {
    const { box, words } = talk(0);
    press(box);
    keyboard(KEYBOARD);
    press(words);
    expect(told).toEqual([{ under: 110, from: 110 }, { under: 110, from: 110 }]);
  });

  it("is the box alone, with what stands over it, while older words are read", () => {
    press(talk(300).box);
    press(talk(300, "<p>3 to look at</p>").box);
    expect(told).toEqual([{ under: 110, from: 760 }, { under: 110, from: 711 }]);
  });

  it("is nothing where the press turns the page to something else, scrolls or holds, or a menu is open over it", () => {
    const { box, words, send } = talk(0);
    keyboard(KEYBOARD);
    press(send);
    expect(told).toEqual([{}]);
    press(words, "pointercancel");
    expect(told.at(-1)).toEqual({});
    press(words, null);
    expect(told.at(-1)).toEqual({ under: 110, from: 110 });
    vi.advanceTimersByTime(500);
    expect(told.at(-1)).toEqual({});
    useUiStore.setState({ escapeLayers: [() => undefined] } as never);
    press(box);
    expect(told.at(-1)).toEqual({});
  });

  it("is the sheet that is open: carried up by a press on its field, and on the web view's foot as it goes", () => {
    make('<div data-slot="sheet-content" data-side="bottom" data-state="open"><textarea></textarea><p>words</p></div>');
    const sheet = at(document.querySelector("[data-slot]")!, 560);
    press(sheet.querySelector("textarea")!);
    keyboard(KEYBOARD);
    press(document.body);
    expect(told).toEqual([{ under: 0, from: 560 }, { sheet: true }]);
  });
});
