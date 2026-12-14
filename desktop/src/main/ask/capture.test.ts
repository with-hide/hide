import { describe, expect, it, vi } from "vitest";

vi.mock("electron", () => ({ desktopCapturer: {} }));
const { windowImage } = await import("./capture");

/** A stand-in for a NativeImage of `width` by `height`, which encodes to the bytes "jpeg". */
const picture = (width: number, height: number) => ({ getSize: () => ({ width, height }), resize: () => picture(width, height), toJPEG: () => Buffer.from("jpeg") });

describe("a window's picture", () => {
  it("is the press-time picture of that window alone, with its area and scale, or none", () => {
    const pictures = new Map([[35883, picture(1568, 1176)]]) as unknown as Parameters<typeof windowImage>[0];
    expect(windowImage(pictures, "w-35883", { x: 100, y: 50, width: 800, height: 600 }, 1_797_250_000_000)).toEqual({
      mime: "image/jpeg",
      data: Buffer.from("jpeg").toString("base64"),
      width: 1568,
      height: 1176,
      area: [100, 50, 800, 600],
      scale: 1.96,
      source: "window",
      takenAt: 1_797_250_000_000,
      complete: true,
    });
    // No picture of it at the press: nothing, never a cut of the screen with other windows in it.
    expect(windowImage(pictures, "w-41", { x: 0, y: 0, width: 10, height: 10 }, 0)).toBeNull();
    expect(windowImage(null, "w-35883", { x: 0, y: 0, width: 10, height: 10 }, 0)).toBeNull();
  });
});
