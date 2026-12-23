import { describe, expect, it } from "vitest";
import { autoGroups, newestCards, replyCards } from "../../autoCard";
import { clientI18n } from "../../i18n/translator";
import type { MessageKey } from "../../i18n/catalogs";
import { startedByItem, toldThreads } from "../../talkLines";
import type { AutomationCall } from "../../automationCall";
import type { AutomationOrigin, DeskItem, DeskThreadPage } from "../../snapshot";
import "../chapters";
import type { CoreEvent } from "../world";
import { AUTOMATION, AUTOMATION_WORLD, CALL_ITEM, BOT, checks, ITEM, MORNING, nextAt, TALK, THREAD, type AutomationModel } from "./automation";

const world = AUTOMATION_WORLD;
const event = (kind: string, payload: Record<string, unknown> = {}): CoreEvent => ({ kind, payload });
const words = (key: string) => clientI18n.t(`practice.automation.world.${key}` as MessageKey) as string;

/** Runs the world's own beats until it has none, as the practice window's clock would. */
function beats(model: AutomationModel): AutomationModel {
  for (let beat = world.later!(model); beat; beat = world.later!(model)) model = world.apply(model, beat.event)!;
  return model;
}

/** Words sent to Hide in its conversation, and the bot's answer come. */
const say = (model: AutomationModel, text: string) => beats(world.desk!(model, { send: { bot: BOT, text, mentions: [] } }).model!);
const answer = (model: AutomationModel, thread: number, ask: number, text: string) => world.desk!(model, { send: { thread, text, mentions: [], ask, way: "choice" } });
const read = (model: AutomationModel, thread: number) => (world.desk!(model, { read: { thread } }).answer as { ok: true; value: DeskThreadPage }).value;
const register = (card: AutomationOrigin = { thread: TALK, item: ITEM.dailyCard, draft: 0 }): Extract<AutomationCall, { call: "add" }> => ({ call: "add", name: "x", task: "x", schedule: { kind: "daily", time: "09:00" }, bot: { id: BOT }, notify: "found", run_now: false, card });
const automations = (model: AutomationModel) => world.snapshot(model, Date.now()).automations!.items;
const reply = (model: AutomationModel, id: number) => {
  const item = read(model, TALK).items.find((one) => one.id === id);
  if (item?.kind !== "reply") throw new Error(`item ${id} is not a reply`);
  return item;
};

/** The day played up to the daily card registered. */
function registered(): AutomationModel {
  return world.call!(say(world.initial(), words("dailyAsk")), register()).model!;
}

/** The day played up to the call made, after the question was answered and the fare wait made. */
function callMade(): AutomationModel {
  const picked = answer(registered(), TALK, ITEM.question, words("questionDraft")).model!;
  return say(say(picked, words("waitAsk")), words("callAsk"));
}

describe("the bot automation practice (UI_BEHAVIOR, Practice window, flow 6)", () => {
  it("opens on the bot telling both runs, whose threads head that answer and have no line under it", () => {
    const model = world.initial();
    const talk = read(model, TALK);
    const rows = world.snapshot(model, Date.now()).hideBot!.threads.rows;
    expect([...toldThreads(talk.items)]).toEqual([THREAD.fare, THREAD.board]);
    expect([...startedByItem(rows, TALK)].map(([item, started]) => [item, started.map((row) => row.number)])).toEqual([[ITEM.fareMade, [THREAD.fare]]]);
    expect(read(model, THREAD.board).items).toMatchObject([{ author: { kind: "automation", id: AUTOMATION.board, run: { outcome: "found" } } }, { kind: "reply" }]);
  });

  it("answers the daily job with a draft the conversation draws, which registering turns into the automation, and then asks one question", () => {
    const asked = say(world.initial(), words("dailyAsk"));
    expect(replyCards(reply(asked, ITEM.dailyCard), automations(asked), TALK, new Map())).toMatchObject([{ draft: 0, automation: null }]);
    expect(world.call!(asked, register({ thread: TALK, item: ITEM.told, draft: 0 })).answer).toEqual({ ok: false, code: "automation_card_unknown" });

    const made = registered();
    expect(replyCards(reply(made, ITEM.dailyCard), automations(made), TALK, new Map())).toMatchObject([{ draft: 0, automation: { id: AUTOMATION.daily, next_run_at_unix_ms: nextAt(9, Date.now()) } }]);
    const question = read(made, TALK).items.find((item): item is Extract<DeskItem, { kind: "ask" }> => item.kind === "ask")!;
    expect(question).toMatchObject({ id: ITEM.question, answer: null, choices: [words("questionList"), words("questionDraft")] });
    const picked = answer(made, TALK, ITEM.question, words("questionDraft")).model!;
    expect(read(picked, TALK).items.find((item) => item.id === ITEM.question)).toMatchObject({ answer: { choice: 1, message: ITEM.answer } });
  });

  it("makes the fare wait and the call outright under their answers, and takes them only in the day's order", () => {
    expect(world.desk!(world.initial(), { send: { bot: BOT, text: words("waitAsk"), mentions: [] } }).model!.said).toEqual({ daily: expect.anything() });
    const model = callMade();
    const items = read(model, TALK).items;
    for (const [id, automation] of [[ITEM.waitMade, AUTOMATION.wait], [ITEM.callMade, AUTOMATION.call]] as const) {
      expect(replyCards(reply(model, id), automations(model), TALK, newestCards(items, automations(model), TALK))).toMatchObject([{ draft: null, automation: { id: automation } }]);
    }
    expect(automations(model).find((one) => one.id === AUTOMATION.wait)).toMatchObject({ schedule: { kind: "every_hours", hours: 1 }, until: { done: words("waitUntil") }, notify: "found" });
    expect(automations(model).find((one) => one.id === AUTOMATION.call)).toMatchObject({ notify: "call", schedule: { kind: "once", time: "09:00" } });
  });

  it("rings the call over the box when the morning comes, and 했어 ends it", () => {
    expect(world.apply(registered(), event(MORNING))).toBeNull();
    const rang = world.apply(callMade(), event(MORNING))!;
    const own = { thread: TALK, what: { kind: "question", item: ITEM.question, writes: true } };
    expect(checks(registered()), "the bot's own question").toMatchObject([own]);
    const call = { thread: THREAD.call, automation: true, what: { kind: "question", item: CALL_ITEM, choices: [words("callDone"), words("callAgain")], writes: false } };
    expect(checks(rang)).toMatchObject([call]);
    expect(answer(rang, THREAD.call, CALL_ITEM, words("callAgain")).model).toBeNull();
    const done = answer(rang, THREAD.call, CALL_ITEM, words("callDone")).model!;
    expect(checks(done)).toEqual([]);
    const groups = autoGroups(automations(done));
    expect(groups.ended.map((one) => one.id).sort()).toEqual([AUTOMATION.board, AUTOMATION.call].sort());
    expect([...groups.say, ...groups.on, ...groups.off].map((one) => one.id).sort()).toEqual([AUTOMATION.daily, AUTOMATION.fare, AUTOMATION.wait].sort());
  });
});
