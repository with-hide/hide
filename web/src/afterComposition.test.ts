import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { afterComposition } from "./afterComposition";

describe("input behind a composition", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("waits one task behind it, in order, and is sent even if its terminal went meanwhile", () => {
    const composing = { commitPending: true, keysWaiting: 0 };
    const sent: string[] = [];
    afterComposition(composing, () => sent.push("first"));
    composing.commitPending = false;
    afterComposition(composing, () => sent.push("second"));
    expect(sent).toEqual([]);
    vi.runAllTimers();
    expect(sent).toEqual(["first", "second"]);
    expect(composing.keysWaiting).toBe(0);
  });

  it("goes at once when nothing is composed or waiting", () => {
    const sent: string[] = [];
    afterComposition({ commitPending: false, keysWaiting: 0 }, () => sent.push("now"));
    expect(sent).toEqual(["now"]);
  });
});
