import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import type { AdWindow } from "../agentDesktop";
import { ARROW_PAGE, inSight, PressArrow } from "./arrow";

const win = (id: string, x: number, more: Partial<AdWindow> = {}): AdWindow => ({ id, title: id, app_name: id, pid: 1, bounds: { x, y: 0, width: 400, height: 400 }, is_focused: false, ...more });
const display = [{ x: 0, y: 0, width: 1600, height: 900 }];
const at = (x: number, y: number) => ({ x, y, unit: "point" as const });

describe("where the press arrow is drawn", () => {
  it("draws only over a target that is the first window on the screen at the point", () => {
    const target = win("t", 0);
    expect(inSight([target, win("o", 500)], true, target, at(100, 100), display)).toBe(true);
    // Another window stands over the point, or one whose place is not known: nothing is drawn over it.
    expect(inSight([win("o", 50), target], true, target, at(100, 100), display)).toBe(false);
    expect(inSight([{ ...win("o", 0), bounds: undefined }, target], true, target, at(100, 100), display)).toBe(false);
    // A window in front that is minimized or not shown is no cover.
    expect(inSight([win("o", 50, { minimized: true }), target], true, target, at(100, 100), display)).toBe(true);
    // The order not known, the point outside the target or off every display, or the target hidden: nothing.
    expect(inSight([target], false, target, at(100, 100), display)).toBe(false);
    expect(inSight([target], true, target, at(450, 100), display)).toBe(false);
    expect(inSight([win("t", -500)], true, target, at(-100, 100), display)).toBe(false);
    expect(inSight([win("t", 0, { visible: false })], true, target, at(100, 100), display)).toBe(false);
  });

  it("shows at the point and hides on its own, keeps its switch in the profile, and draws nothing once off", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "arrow-"));
    const file = path.join(dir, "ask-act.json");
    const calls: string[] = [];
    const window = { setPosition: (x: number, y: number) => calls.push(`at ${x},${y}`), showInactive: () => calls.push("show"), hide: () => calls.push("hide"), destroy: () => calls.push("destroy"), isDestroyed: () => false };
    const arrow = new PressArrow(file, () => window, (point) => ({ x: point.x / 2, y: point.y / 2 }));
    expect(arrow.on).toBe(true);
    arrow.show(at(200, 100));
    arrow.hide();
    expect(calls).toEqual(["at 98,48", "show", "hide"]);
    // Waiting hidden, it is no window that keeps the app open.
    expect([arrow.owns(window), arrow.owns({})]).toEqual([true, false]);
    arrow.set(false);
    arrow.show(at(200, 100));
    expect(calls.filter((call) => call === "show")).toHaveLength(1);
    expect(new PressArrow(file, () => window, (point) => point).on).toBe(false);
    arrow.stop();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  it("keeps still when the system asks for less motion, and runs no script", () => {
    expect(ARROW_PAGE).toContain("@media (prefers-reduced-motion: reduce){svg{animation:none}}");
    expect(ARROW_PAGE).toContain("default-src 'none'");
    expect(ARROW_PAGE).not.toContain("<script");
  });
});
