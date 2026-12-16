// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { describe, expect, it, onTestFinished } from "vitest";
import { TypingSignal, useDeskTyping, type DeskTypingBox } from "./deskTyping";

// Mission-132: the core opens a bot thread's agent while its box is written in, and closes it when the box is
// cleared or left; these are the moments the window tells it.
describe("TypingSignal", () => {
  it("tells true once at the edit that puts words in, and false once they are gone", () => {
    const signal = new TypingSignal();
    expect(signal.edited(" ")).toBeNull();
    expect(signal.edited("다")).toBe(true);
    expect(signal.edited("다음")).toBeNull();
    expect(signal.shows("다음")).toBeNull();
    expect(signal.shows("")).toBe(false);
    expect(signal.shows("")).toBeNull();
    expect(signal.edited("again")).toBe(true);
  });

  it("tells false when a told box is left, and nothing for one never told", () => {
    const told = new TypingSignal();
    told.edited("words");
    expect(told.left()).toBe(false);
    expect(told.left()).toBeNull();
    expect(new TypingSignal().left()).toBeNull();
  });

  it("tells nothing for words a box held when it came back until they are edited", () => {
    const signal = new TypingSignal();
    expect(signal.shows("a draft kept from before")).toBeNull();
    expect(signal.left()).toBeNull();
    expect(signal.edited("a draft kept from before!")).toBe(true);
  });
});

// Mission-132 (review round 1, O4): the hook a box uses tells the core at its first edit, when its words go, when it
// shows another thread or bot, and when it leaves the screen, each once.
describe("useDeskTyping", () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

  function mounted() {
    const told: [DeskTypingBox, boolean][] = [];
    const tell = (box: DeskTypingBox, typing: boolean) => told.push([box, typing]);
    let edit: (text: string) => void = () => undefined;
    function Box(props: { box: DeskTypingBox; text: string; open?: boolean }) {
      edit = useDeskTyping(props.box, props.text, tell, props.open);
      return null;
    }
    const host = document.createElement("div");
    const root = createRoot(host);
    onTestFinished(() => act(() => root.unmount()));
    const show = (box: DeskTypingBox, text: string, open = true) => act(() => root.render(createElement(Box, { box, text, open })));
    return { told, show, edit: (text: string) => act(() => edit(text)), unmount: () => act(() => root.unmount()) };
  }

  // Review round 2, O2 (R-103): a box folded behind the other lets its agent go, and written in again once it unfolds.
  it("tells false when its box folds behind the other and true again when it unfolds with words", () => {
    const box = mounted();
    box.show({ thread: 7 }, "");
    box.edit("실제 사례로");
    box.show({ thread: 7 }, "실제 사례로", false);
    box.show({ thread: 7 }, "실제 사례로", true);
    expect(box.told).toEqual([[{ thread: 7 }, true], [{ thread: 7 }, false], [{ thread: 7 }, true]]);
  });

  it("tells at the first edit and when the sent box empties", () => {
    const box = mounted();
    box.show({ thread: 4 }, "");
    box.edit("다");
    box.show({ thread: 4 }, "다");
    box.edit("다음");
    box.show({ thread: 4 }, "다음");
    box.show({ thread: 4 }, "");
    expect(box.told).toEqual([
      [{ thread: 4 }, true],
      [{ thread: 4 }, false],
    ]);
  });

  it("lets the old box go when the window shows another, and the box go when it leaves", () => {
    const box = mounted();
    box.show({ thread: 4 }, "");
    box.edit("draft");
    box.show({ thread: 4 }, "draft");
    box.show({ bot: "b1" }, "");
    box.edit("post");
    box.show({ bot: "b1" }, "post");
    box.unmount();
    expect(box.told).toEqual([
      [{ thread: 4 }, true],
      [{ thread: 4 }, false],
      [{ bot: "b1" }, true],
      [{ bot: "b1" }, false],
    ]);
  });

  it("tells nothing for a draft a box came back with", () => {
    const box = mounted();
    box.show({ thread: 4 }, "a draft kept from before");
    box.unmount();
    expect(box.told).toEqual([]);
  });
});
