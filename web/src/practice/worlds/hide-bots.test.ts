import { describe, expect, it } from "vitest";
import { botTiles } from "../../deskBots";
import "../chapters";
import { noticesOf } from "../../notices";
import type { CoreEvent } from "../world";
import { withNotices } from "../../noticeStandIn";
import { HIDE_BOTS_WORLD, INVEST, type HideBotsModel } from "./hide-bots";

const drawn = (model: HideBotsModel) => {
  const snapshot = HIDE_BOTS_WORLD.snapshot(model, Date.now());
  return { section: snapshot.hideBot!.threads, notices: noticesOf(withNotices(snapshot.rest, snapshot.notices)) };
};
const posted = (): HideBotsModel => {
  const model = HIDE_BOTS_WORLD.initial();
  return { ...model, post: { text: "watchlist", at: Date.now() } };
};
const replies: CoreEvent = { kind: "practice_hide_bot_replies", payload: {} };

describe("the Hide Bot practice's 투자 tile (mission-135)", () => {
  it("draws the working dot while a thread of 투자 thinks, from the notice list the player lays, and none once it replied", () => {
    const working = (model: HideBotsModel) => {
      const { section, notices } = drawn(model);
      return botTiles([{ id: INVEST }], section, notices)[0]!.working;
    };
    expect(working(posted())).toBe(true);
    expect(working(HIDE_BOTS_WORLD.apply(posted(), replies)!)).toBe(false);
  });
});
