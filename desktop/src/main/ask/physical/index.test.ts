import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { screenLine, type ScreenAction } from "./index";

const t = ((key: string, values: Record<string, string>) => `${key} ${values.app} ${values.label}`) as unknown as TFunction<"translation">;
const click = { kind: "click", app: "Slack", windowId: "w-1", windowTitle: "DM", label: "Emoji", point: { x: 1, y: 2, unit: "point" } } as ScreenAction;

describe("the line a screen request shows", () => {
  it("tells the operator a press may already have happened, so they look before they allow one more", () => {
    expect(screenLine(click, t)).toBe("native.ask.screen.click Slack Emoji");
    expect(screenLine({ ...click, mayHaveRun: true } as ScreenAction, t)).toBe("native.ask.screen.clickAgain Slack Emoji");
  });
});
