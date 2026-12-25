// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import type { BoxFold } from "../components/desk/thread-asks";
import { usePhone, type PhoneTab } from "./store";
import { foldOverBox, followVisualViewport, useOverBoxFold, VIEWPORT_HEIGHT } from "./viewport";

// A browser keeps its page as tall when the keyboard shows and shrinks only the visual viewport; the page takes its height.
// The visual viewport also shrinks and grows while a list scrolls, as the browser folds its toolbar away and brings it back.
// The page's place is what the reader sees: `scrolled` is how far it is scrolled, by the reader, by the browser, or back by the app.

function fakeViewport(height: number) {
  const target = new EventTarget() as EventTarget & { height: number };
  target.height = height;
  return target as unknown as VisualViewport & { height: number };
}

function fakeView(viewport: VisualViewport | null) {
  const view = new EventTarget() as EventTarget & { visualViewport: VisualViewport | null; scrolled: number; scrollTo: (x: number, y: number) => void };
  view.visualViewport = viewport;
  view.scrolled = 0;
  view.scrollTo = (_x, y) => {
    view.scrolled = y;
  };
  return view as unknown as Window & { scrolled: number };
}

function resize(viewport: VisualViewport & { height: number }, height: number) {
  viewport.height = height;
  viewport.dispatchEvent(new Event("resize"));
}

// Safari brings a field up by panning its visual viewport, which scrolls no element; Chrome scrolls the page itself.
function safariPans(view: Window & { scrolled: number }, to: number) {
  view.scrolled = to;
  view.visualViewport?.dispatchEvent(new Event("scroll"));
}
function pageScrolls(view: Window & { scrolled: number }, to: number) {
  view.scrolled = to;
  view.dispatchEvent(new Event("scroll"));
}

const app = vi.hoisted(() => ({ on: null as "ios" | "android" | null }));
vi.mock("./appHost", () => ({ appPlatform: () => app.on }));

afterEach(() => {
  app.on = null;
  document.body.replaceChildren();
});

describe("the phone page's height", () => {
  it("follows the visual viewport while the keyboard comes and goes, and lets go when stopped", () => {
    const viewport = fakeViewport(844);
    const root = document.createElement("html");
    const stop = followVisualViewport(fakeView(viewport), root);
    expect(root.style.getPropertyValue(VIEWPORT_HEIGHT)).toBe("844px");
    resize(viewport, 508);
    expect(root.style.getPropertyValue(VIEWPORT_HEIGHT)).toBe("508px");
    stop();
    expect(root.style.getPropertyValue(VIEWPORT_HEIGHT)).toBe("");
    resize(viewport, 300);
    expect(root.style.getPropertyValue(VIEWPORT_HEIGHT)).toBe("");
  });

  it("is the web view's own in the Android app, though the visual viewport loses the keyboard twice for a moment", () => {
    app.on = "android";
    const viewport = fakeViewport(844);
    const view = Object.assign(fakeView(viewport), { innerHeight: 844 });
    const root = document.createElement("html");
    const stop = followVisualViewport(view, root);
    const heights: string[] = [];
    const now = () => heights.push(root.style.getPropertyValue(VIEWPORT_HEIGHT));
    view.innerHeight = 508;
    view.dispatchEvent(new Event("resize"));
    now();
    resize(viewport, 172);
    now();
    resize(viewport, 508);
    now();
    stop();
    expect(heights).toEqual(["508px", "508px", "508px"]);
  });

  it("keeps the page at its top when the browser moved it before the keyboard's resize", () => {
    const viewport = fakeViewport(844);
    const view = fakeView(viewport);
    const reply = document.body.appendChild(document.createElement("textarea"));
    followVisualViewport(view, document.createElement("html"));
    reply.focus();
    view.scrolled = 337;
    resize(viewport, 508);
    expect(view.scrolled).toBe(0);
  });

  it("keeps the page at its top when Safari pans after the keyboard's resize, every time the keyboard comes up", () => {
    const viewport = fakeViewport(714);
    const view = fakeView(viewport);
    const reply = document.body.appendChild(document.createElement("textarea"));
    followVisualViewport(view, document.createElement("html"));
    for (let round = 0; round < 3; round += 1) {
      reply.focus();
      resize(viewport, 377);
      safariPans(view, 337);
      expect(view.scrolled).toBe(0);
      reply.blur();
      resize(viewport, 714);
      expect(view.scrolled).toBe(0);
    }
  });

  it("keeps the page at its top when Chrome scrolls it to bring the field up", () => {
    const viewport = fakeViewport(806);
    const view = fakeView(viewport);
    const reply = document.body.appendChild(document.createElement("input"));
    followVisualViewport(view, document.createElement("html"));
    reply.focus();
    resize(viewport, 450);
    pageScrolls(view, 290);
    expect(view.scrolled).toBe(0);
  });

  it("leaves a list where the reader scrolled it while the toolbar folds away and comes back", () => {
    const viewport = fakeViewport(745);
    const view = fakeView(viewport);
    // A pressed row or tab keeps the focus on a phone; it raises no keyboard.
    const row = document.body.appendChild(document.createElement("button"));
    row.focus();
    followVisualViewport(view, document.createElement("html"));
    pageScrolls(view, 180);
    resize(viewport, 812);
    safariPans(view, 186);
    resize(viewport, 745);
    expect(view.scrolled).toBe(186);
  });

  it("stops holding the page once stopped", () => {
    const viewport = fakeViewport(714);
    const view = fakeView(viewport);
    const reply = document.body.appendChild(document.createElement("textarea"));
    followVisualViewport(view, document.createElement("html"))();
    reply.focus();
    safariPans(view, 337);
    pageScrolls(view, 337);
    expect(view.scrolled).toBe(337);
  });

  it("leaves the page alone where the browser has no visual viewport", () => {
    const root = document.createElement("html");
    followVisualViewport(fakeView(null), root)();
    expect(root.style.getPropertyValue(VIEWPORT_HEIGHT)).toBe("");
  });
});

// What stands over a conversation's box stands folded on the phone, with or without the keyboard, and opens at a press on the screen it
// was pressed on, until the person goes back to the words.
describe("what stands over a conversation's box", () => {
  async function phone() {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    const viewport = fakeViewport(800);
    const stop = followVisualViewport(fakeView(viewport), document.createElement("html"));
    const box = document.body.appendChild(document.createElement("footer"));
    box.setAttribute("data-phone-box", "");
    const reply = box.appendChild(document.createElement("textarea"));
    const find = document.body.appendChild(document.createElement("input"));
    let fold!: BoxFold;
    const root = createRoot(document.createElement("div"));
    await act(async () => root.render(createElement(function Probe() { fold = useOverBoxFold(); return null; })));
    return {
      reply, find,
      folded: () => fold.folded,
      open: () => act(async () => fold.onUnfold()),
      again: () => act(async () => foldOverBox()),
      show: (height: number) => act(async () => resize(viewport, height)),
      enter: (field: HTMLElement) => act(async () => field.focus()),
      leave: (field: HTMLElement) => act(async () => field.blur()),
      tab: (tab: PhoneTab) => act(async () => usePhone.setState({ tab })),
      end: async () => { await act(async () => root.unmount()); stop(); usePhone.setState({ tab: "agents" }); },
    };
  }

  it("stands folded at rest, as the box is entered, as the keyboard changes height and as it goes", async () => {
    const { reply, folded, show, enter, leave, end } = await phone();
    expect(folded()).toBe(true);
    await enter(reply);
    // The browser's own bar comes back before the keyboard does, then Korean and the taller emoji keyboard, then Android's back key.
    for (const height of [760, 464, 430, 464, 800]) {
      await show(height);
      expect(folded()).toBe(true);
    }
    await leave(reply);
    expect(folded()).toBe(true);
    await end();
  });

  it("opens at a press, with or without the keyboard, until the person goes back to the words", async () => {
    const { reply, folded, open, again, show, enter, leave, end } = await phone();
    await open();
    expect(folded()).toBe(false);
    await again();
    expect(folded()).toBe(true);
    await enter(reply);
    await show(470);
    await open();
    expect(folded()).toBe(false);
    // The keyboard going leaves it as the person left it.
    await show(800);
    await leave(reply);
    expect(folded()).toBe(false);
    await enter(reply);
    expect(folded()).toBe(true);
    await end();
  });

  it("opens on the screen it was pressed on alone, which stands so when gone back to", async () => {
    const { folded, open, tab, end } = await phone();
    await open();
    await tab("missions");
    expect(folded()).toBe(true);
    await tab("agents");
    expect(folded()).toBe(false);
    await end();
  });

  it("stands as it is under the keyboard of another field, such as the find's", async () => {
    const { reply, find, folded, open, show, enter, end } = await phone();
    await enter(find);
    await show(470);
    expect(folded()).toBe(true);
    await open();
    await enter(find);
    expect(folded()).toBe(false);
    await enter(reply);
    expect(folded()).toBe(true);
    await end();
  });
});
