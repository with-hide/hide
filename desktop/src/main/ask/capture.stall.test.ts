import { afterEach, describe, expect, it, vi } from "vitest";

const getSources = vi.fn();
vi.mock("electron", () => ({ desktopCapturer: { getSources: (...args: unknown[]) => getSources(...args) } }));
const { captureWindowPictures } = await import("./capture");

const source = (id: string) => ({ id, thumbnail: { isEmpty: () => false } });
afterEach(() => {
  vi.useRealTimers();
  getSources.mockReset();
});

describe("a stalled capture", () => {
  it("holds no press past its deadline, starts no second capture while it hangs, gives its late picture to no one, and the next press captures again", async () => {
    vi.useFakeTimers();
    let release!: (sources: unknown[]) => void;
    getSources.mockReturnValueOnce(new Promise((resolve) => (release = resolve)));
    const first = captureWindowPictures();
    await vi.advanceTimersByTimeAsync(4_000);
    expect(await first).toBeNull();
    // A press while the first capture still hangs gets no picture and asks for none.
    expect(await captureWindowPictures()).toBeNull();
    expect(getSources).toHaveBeenCalledTimes(1);
    // The stalled capture ends; its picture went to no press.
    release([source("window:1:0")]);
    await vi.advanceTimersByTimeAsync(0);
    getSources.mockResolvedValueOnce([source("window:2:0")]);
    const next = await captureWindowPictures();
    expect([...(next ?? new Map()).keys()]).toEqual([2]);
    expect(getSources).toHaveBeenCalledTimes(2);
  });
});
