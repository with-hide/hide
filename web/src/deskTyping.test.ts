import { describe, expect, it } from "vitest";
import { TypingSignal } from "./deskTyping";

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
