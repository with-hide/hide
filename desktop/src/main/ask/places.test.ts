import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { AskPlaces, displaysKey, onScreen } from "./places";

const LEFT = { bounds: { x: 0, y: 0, width: 1728, height: 1117 }, scaleFactor: 2 };
const RIGHT = { bounds: { x: 1728, y: 0, width: 1920, height: 1080 }, scaleFactor: 1 };
const folders: string[] = [];
const file = () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-places-"));
  folders.push(dir);
  return path.join(dir, "ask-window.json");
};
afterAll(() => {
  for (const dir of folders) fs.rmSync(dir, { recursive: true, force: true });
});
const quiet = { event: () => undefined };

describe("where the desk Hide was put", () => {
  it("answers a place only on the displays it was put on, whatever order they are listed in, and across launches", () => {
    const at = file();
    const places = new AskPlaces(at, quiet);
    places.keep({ x: 100.4, y: 200.6 }, [LEFT, RIGHT]);
    expect(places.of([RIGHT, LEFT])).toEqual({ x: 100, y: 201 });
    expect(new AskPlaces(at, quiet).of([LEFT, RIGHT])).toEqual({ x: 100, y: 201 });
    // One display less, or another scale, is other displays.
    expect(places.of([LEFT])).toBeNull();
    expect(places.of([LEFT, { ...RIGHT, scaleFactor: 1.5 }])).toBeNull();
    expect(displaysKey([LEFT, RIGHT])).toBe(displaysKey([RIGHT, LEFT]));
  });

  it("forgets every place when the displays change, and starts empty from a file it cannot read", () => {
    const at = file();
    const places = new AskPlaces(at, quiet);
    places.keep({ x: 1, y: 2 }, [LEFT]);
    places.forget();
    expect(places.of([LEFT])).toBeNull();
    fs.writeFileSync(at, "{not json");
    const logged: string[] = [];
    expect(new AskPlaces(at, { event: (name) => void logged.push(name) }).of([LEFT])).toBeNull();
    expect(logged).toEqual(["ask.places_unreadable"]);
  });

  it("keeps the edge Hide stands against, and whether it sits on the screen whatever the displays", () => {
    const at = file();
    const places = new AskPlaces(at, quiet);
    expect(places.deskShown()).toBe(true);
    places.keep({ x: 1700, y: 900 }, [LEFT], "right");
    places.setDeskShown(false);
    places.forget();
    const again = new AskPlaces(at, quiet);
    expect([again.of([LEFT]), again.deskShown()]).toEqual([null, false]);
    again.keep({ x: 1, y: 2 }, [LEFT], "left");
    expect([new AskPlaces(at, quiet).of([LEFT]), new AskPlaces(at, quiet).deskShown()]).toEqual([{ x: 1, y: 2, dock: "left" }, false]);
  });

  it("keeps the small window's size with Hide's place on the same displays, and forgets both when they change", () => {
    const at = file();
    const places = new AskPlaces(at, quiet);
    places.keepSize({ width: 500.4, height: 420 }, [LEFT]);
    places.keep({ x: 10, y: 20 }, [LEFT]);
    expect([places.sizeOf([LEFT]), new AskPlaces(at, quiet).sizeOf([LEFT]), places.sizeOf([LEFT, RIGHT])]).toEqual([{ width: 500, height: 420 }, { width: 500, height: 420 }, null]);
    places.forget();
    expect(places.sizeOf([LEFT])).toBeNull();
  });

  it("keeps a box whole on the work area it covers most, or the nearest one when it covers none", () => {
    const areas = [{ x: 0, y: 25, width: 1728, height: 1092 }, { x: 1728, y: 0, width: 1920, height: 1040 }];
    expect(onScreen({ x: 1500, y: 500, width: 382, height: 200 }, areas)).toEqual({ x: 1346, y: 500, width: 382, height: 200 });
    expect(onScreen({ x: 1700, y: 500, width: 382, height: 200 }, areas)).toEqual({ x: 1728, y: 500, width: 382, height: 200 });
    expect(onScreen({ x: -900, y: -900, width: 382, height: 200 }, areas)).toEqual({ x: 0, y: 25, width: 382, height: 200 });
    expect(onScreen({ x: 4000, y: 2000, width: 382, height: 200 }, areas)).toEqual({ x: 3266, y: 840, width: 382, height: 200 });
  });
});
