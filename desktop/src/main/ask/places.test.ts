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

describe("where the small window and its pill were put", () => {
  it("answers a place only on the displays it was put on, whatever order they are listed in, and across launches", () => {
    const at = file();
    const places = new AskPlaces(at, quiet);
    places.keep("card", { x: 100.4, y: 200.6 }, [LEFT, RIGHT]);
    expect(places.of("card", [RIGHT, LEFT])).toEqual({ x: 100, y: 201 });
    expect(new AskPlaces(at, quiet).of("card", [LEFT, RIGHT])).toEqual({ x: 100, y: 201 });
    expect(places.of("pill", [LEFT, RIGHT])).toBeNull();
    // One display less, or another scale, is other displays.
    expect(places.of("card", [LEFT])).toBeNull();
    expect(places.of("card", [LEFT, { ...RIGHT, scaleFactor: 1.5 }])).toBeNull();
    expect(displaysKey([LEFT, RIGHT])).toBe(displaysKey([RIGHT, LEFT]));
  });

  it("forgets every place when the displays change, and starts empty from a file it cannot read", () => {
    const at = file();
    const places = new AskPlaces(at, quiet);
    places.keep("card", { x: 1, y: 2 }, [LEFT]);
    places.keep("pill", { x: 3, y: 4 }, [LEFT]);
    places.forget();
    expect([places.of("card", [LEFT]), places.of("pill", [LEFT])]).toEqual([null, null]);
    fs.writeFileSync(at, "{not json");
    const logged: string[] = [];
    expect(new AskPlaces(at, { event: (name) => void logged.push(name) }).of("card", [LEFT])).toBeNull();
    expect(logged).toEqual(["ask.places_unreadable"]);
  });

  it("keeps a box whole on the work area it covers most, or the nearest one when it covers none", () => {
    const areas = [{ x: 0, y: 25, width: 1728, height: 1092 }, { x: 1728, y: 0, width: 1920, height: 1040 }];
    expect(onScreen({ x: 1500, y: 500, width: 382, height: 200 }, areas)).toEqual({ x: 1346, y: 500, width: 382, height: 200 });
    expect(onScreen({ x: 1700, y: 500, width: 382, height: 200 }, areas)).toEqual({ x: 1728, y: 500, width: 382, height: 200 });
    expect(onScreen({ x: -900, y: -900, width: 382, height: 200 }, areas)).toEqual({ x: 0, y: 25, width: 382, height: 200 });
    expect(onScreen({ x: 4000, y: 2000, width: 382, height: 200 }, areas)).toEqual({ x: 3266, y: 840, width: 382, height: 200 });
  });
});
