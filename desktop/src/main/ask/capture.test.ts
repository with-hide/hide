import { describe, expect, it, vi } from "vitest";

vi.mock("electron", () => ({ desktopCapturer: {} }));
const { readerArea, windowImage } = await import("./capture");

type Stand = { cuts: string[]; getSize(): { width: number; height: number }; crop(rect: { x: number; y: number; width: number; height: number }): Stand; resize(size: { width: number; height: number }): Stand; toJPEG(): Buffer };
/** A stand-in for a NativeImage of `width` by `height` that records what was cut from it and encodes to the bytes "jpeg". */
const picture = (width: number, height: number, cuts: string[] = []): Stand => ({
  cuts,
  getSize: () => ({ width, height }),
  crop: (rect) => (cuts.push(`crop ${rect.x},${rect.y} ${rect.width}x${rect.height}`), picture(rect.width, rect.height, cuts)),
  resize: (size) => (cuts.push(`resize ${size.width}x${size.height}`), picture(size.width, size.height, cuts)),
  toJPEG: () => Buffer.from("jpeg"),
});
const pictures = (entries: [number, Stand][]) => new Map(entries) as unknown as Parameters<typeof windowImage>[0];

describe("a window's picture", () => {
  it("is the press-time picture of that window alone, with its area and scale, or none", () => {
    // macOS: the listed bounds are the frame, in points; a 2x display holds more pixels than the bundle's long edge.
    const macPicture = picture(1568, 1176);
    const mac = pictures([[35883, macPicture]]);
    expect(windowImage(mac, { id: "w-35883", bounds: { x: 100, y: 50, width: 800, height: 600 } }, { x: 100, y: 50, width: 800, height: 600 }, 2, 1_797_250_000_000)).toEqual({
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
    expect(macPicture.cuts).toEqual([]);
    // No picture of it at the press: nothing, never a cut of the screen with other windows in it.
    expect(windowImage(mac, { id: "w-41" }, { x: 0, y: 0, width: 10, height: 10 }, 1, 0)).toBeNull();
    expect(windowImage(null, { id: "w-35883" }, { x: 0, y: 0, width: 10, height: 10 }, 1, 0)).toBeNull();
  });

  it("on Windows is cut to the visible frame, without the invisible resize border, at the window's own pixels", () => {
    // The verifier's window at 150%: GetWindowRect [100,150 800x600], DWM's frame [109,150 782x591]; the system's picture
    // of the whole rect came enlarged to the capture's 1568 box.
    const stand = picture(1568, 1176);
    const image = windowImage(pictures([[657970, stand]]), { id: "w-657970", bounds: { x: 100, y: 150, width: 800, height: 600 } }, { x: 109, y: 150, width: 782, height: 591 }, 1, 0);
    expect(image).toMatchObject({ width: 782, height: 591, area: [109, 150, 782, 591], scale: 1 });
    // 9 px of border at 1.96 picture pixels each left of the frame, none above it.
    expect(stand.cuts).toEqual(["crop 18,0 1533x1158", "resize 782x591"]);
  });

  it("crops a picked element from its window's press-time picture without enlarging past its own pixels", () => {
    // Windows 150% DPI: listed [100, 150, 800, 600], visible frame [109, 150, 782, 591], picked button [200, 250, 100, 40].
    const stand = picture(1568, 1176);
    const image = windowImage(
      pictures([[657970, stand]]),
      { id: "w-657970", bounds: { x: 100, y: 150, width: 800, height: 600 } },
      { x: 109, y: 150, width: 782, height: 591 },
      1,
      1_797_250_000_000,
      { x: 200, y: 250, width: 100, height: 40 },
    );
    expect(image).toMatchObject({ width: 100, height: 40, area: [200, 250, 100, 40], scale: 1, source: "window", complete: true });
    expect(stand.cuts).toEqual(["crop 196,196 196x78", "resize 100x40"]);

    // Element partly outside the visible frame is clamped and marked complete: false.
    const clippedStand = picture(1600, 1200);
    const clipped = windowImage(
      pictures([[1, clippedStand]]),
      { id: "w-1", bounds: { x: 100, y: 50, width: 800, height: 600 } },
      { x: 100, y: 50, width: 800, height: 600 },
      2,
      0,
      { x: 850, y: 50, width: 100, height: 40 },
    );
    expect(clipped).toMatchObject({ area: [850, 50, 50, 40], complete: false });
  });
});

describe("where the reader's picture of a window stands", () => {
  it("is the frame at the display's pixels on macOS, and the frame less its invisible border on Windows, else none", () => {
    expect(readerArea({ width: 1400, height: 960 }, { x: 10, y: 20, width: 700, height: 480 }, 2, "darwin")).toEqual({ x: 10, y: 20, width: 700, height: 480 });
    expect(readerArea({ width: 1380, height: 960 }, { x: 10, y: 20, width: 700, height: 480 }, 2, "darwin")).toBeNull();
    // Windows 11 at 150%: 9 px left, right and below.
    expect(readerArea({ width: 1032, height: 711 }, { x: 180, y: 210, width: 1050, height: 720 }, 1, "win32")).toEqual({ x: 189, y: 210, width: 1032, height: 711 });
    expect(readerArea({ width: 1050, height: 720 }, { x: 180, y: 210, width: 1050, height: 720 }, 1, "win32")).toEqual({ x: 180, y: 210, width: 1050, height: 720 });
    expect(readerArea({ width: 1032, height: 700 }, { x: 180, y: 210, width: 1050, height: 720 }, 1, "win32")).toBeNull();
  });
});
