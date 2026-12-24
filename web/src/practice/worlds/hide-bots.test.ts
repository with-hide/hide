import { describe, expect, it } from "vitest";
import { botTiles } from "../../deskBots";
import "../chapters";
import { noticesOf } from "../../notices";
import type { DeskThreadPage } from "../../snapshot";
import type { CoreEvent } from "../world";
import { withNotices } from "../../noticeStandIn";
import { HIDE_BOTS_WORLD, ROOM, SWITCH_TO, TALK, type HideBotsModel } from "./hide-bots";

const drawn = (model: HideBotsModel) => {
  const snapshot = HIDE_BOTS_WORLD.snapshot(model, Date.now());
  return { section: snapshot.hideBot!.threads, notices: noticesOf(withNotices(snapshot.rest, snapshot.notices)) };
};
const send = (model: HideBotsModel) => HIDE_BOTS_WORLD.desk!(model, { send: { bot: ROOM, text: "rain", mentions: [] } }).model!;
const replies: CoreEvent = { kind: "practice_hide_bot_replies", payload: {} };
const pick = (agent: string): CoreEvent => ({ kind: "desk_select", payload: { thread: TALK, agent, model: null, effort: null } });
const read = (model: HideBotsModel) => (HIDE_BOTS_WORLD.desk!(model, { read: { thread: TALK } }).answer as { ok: true; value: DeskThreadPage }).value;
const rev = (model: HideBotsModel) => drawn(model).section.bots!.find((one) => one.bot === ROOM)!.conversation!.rev;

describe("the bot basics practice's room", () => {
  it("draws Hide's working dot while its conversation thinks, from the notice list the player lays, and none before or after", () => {
    const working = (model: HideBotsModel) => {
      const { section, notices } = drawn(model);
      return botTiles([{ id: ROOM }], section, notices)[0]!.working;
    };
    const posted = send(HIDE_BOTS_WORLD.initial());
    expect(working(HIDE_BOTS_WORLD.initial())).toBe(false);
    expect(working(posted)).toBe(true);
    expect(working(HIDE_BOTS_WORLD.apply(posted, replies)!)).toBe(false);
  });

  it("holds Codex for the next message, then says it took over and answers on it, the conversation read again at each move (mission-163)", () => {
    const start = HIDE_BOTS_WORLD.initial();
    const picked = HIDE_BOTS_WORLD.apply(start, pick(SWITCH_TO))!;
    expect(read(picked)).toMatchObject({ agent: "claude", switch: { agent: SWITCH_TO } });
    expect(rev(picked)).toBeGreaterThan(rev(start));
    // Its own agent picked again drops the wait.
    expect(read(HIDE_BOTS_WORLD.apply(picked, pick("claude"))!).switch).toBeUndefined();

    const posted = send(picked);
    expect(read(posted).items.map((item) => item.kind)).toEqual(["reply", "user"]);
    const answered = HIDE_BOTS_WORLD.apply(posted, replies)!;
    const page = read(answered);
    expect(page).toMatchObject({ agent: SWITCH_TO });
    expect(page.switch).toBeUndefined();
    expect(page.items.slice(-2)).toMatchObject([{ kind: "profile", agent: SWITCH_TO }, { kind: "reply", agent: SWITCH_TO }]);
    expect(rev(answered)).toBeGreaterThan(rev(posted));
  });

  it("answers on Claude Code with no line when the learner never switched", () => {
    const answered = HIDE_BOTS_WORLD.apply(send(HIDE_BOTS_WORLD.initial()), replies)!;
    expect(read(answered).items.slice(-1)).toMatchObject([{ kind: "reply", agent: "claude" }]);
    expect(read(answered).items.some((item) => item.kind === "profile")).toBe(false);
  });
});
