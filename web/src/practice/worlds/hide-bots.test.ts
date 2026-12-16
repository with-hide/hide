import { describe, expect, it } from "vitest";
import { botTiles } from "../../deskBots";
import "../chapters";
import { noticesOf } from "../../notices";
import type { DeskThreadPage } from "../../snapshot";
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
  it("draws the working dot while 투자 thinks and while its thread's session works, from the notice list the player lays, and none before", () => {
    const working = (model: HideBotsModel) => {
      const { section, notices } = drawn(model);
      return botTiles([{ id: INVEST }], section, notices)[0]!.working;
    };
    expect(working(HIDE_BOTS_WORLD.initial())).toBe(false);
    expect(working(posted())).toBe(true);
    expect(working(HIDE_BOTS_WORLD.apply(posted(), replies)!)).toBe(true);
  });

  it("answers in the conversation and opens a thread from that answer, whose page quotes it", () => {
    const answered = HIDE_BOTS_WORLD.apply(posted(), replies)!;
    const read = (thread: number) => HIDE_BOTS_WORLD.desk!(answered, { read: { thread } }).answer as { ok: true; value: DeskThreadPage };
    const { section } = drawn(answered);
    const conversation = section.bots!.find((one) => one.bot === INVEST)!.conversation!.number;
    const [thread] = section.rows;
    expect(thread!.origin).toMatchObject({ conversation, opened_by: "bot" });
    expect(read(conversation).value.items.map((item) => item.id)).toContain(thread!.origin!.item);
    expect(read(thread!.number).value.start).toMatchObject({ item: thread!.origin!.item });
  });
});
