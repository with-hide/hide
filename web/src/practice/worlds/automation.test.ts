import { describe, expect, it } from "vitest";
import { newestCards, replyCards } from "../../autoCard";
import { startedByItem, toldThreads } from "../../talkLines";
import { botTiles } from "../../deskBots";
import { noticesOf } from "../../notices";
import { withNotices } from "../../noticeStandIn";
import type { AutomationCall } from "../../automationCall";
import type { AutomationOrigin, DeskThreadPage } from "../../snapshot";
import "../chapters";
import type { CoreEvent } from "../world";
import { AUTOMATION_ID, AUTOMATION_WORLD, DEV, ITEM, nextNine, NIGHT, NIGHT_MS, RUN_MS, RUN_THREAD, TALK, type AutomationModel } from "./automation";

const world = AUTOMATION_WORLD;
const event = (kind: string, payload: Record<string, unknown> = {}): CoreEvent => ({ kind, payload });

/** The model after `event`, which must change it. */
function applied(model: AutomationModel, one: CoreEvent): AutomationModel {
  const next = world.apply(model, one);
  if (!next) throw new Error(`${one.kind} changed nothing`);
  return next;
}

/** Runs the world's own beats until it has none, as the practice window's clock would. */
function beats(model: AutomationModel): AutomationModel {
  for (let beat = world.later!(model); beat; beat = world.later!(model)) model = applied(model, beat.event);
  return model;
}

const read = (model: AutomationModel, thread: number) => (world.desk!(model, { read: { thread } }).answer as { ok: true; value: DeskThreadPage }).value;
const register = (card: AutomationOrigin = { thread: TALK, item: ITEM.card, draft: 0 }, runNow = false): Extract<AutomationCall, { call: "add" }> => ({ call: "add", name: "x", task: "x", schedule: { kind: "daily", time: "09:00" }, bot: { id: DEV }, notify: "found", run_now: runNow, card });

/** The learner's words sent, and the bot's answer with its card come. */
function answered(): AutomationModel {
  const sent = world.desk!(world.initial(), { send: { bot: DEV, text: "Check new issues every morning at 9", mentions: [] } }).model!;
  return beats(sent);
}

function made(runNow = false): AutomationModel {
  return world.call!(answered(), register(undefined, runNow)).model!;
}

const automations = (model: AutomationModel) => world.snapshot(model, Date.now()).automations!.items;

describe("the bot automation practice (UI_BEHAVIOR, Practice window, flow 6)", () => {
  it("answers the request with a draft card the conversation draws, which registering turns into the automation the 자동화 tab lists", () => {
    const model = answered();
    const reply = read(model, TALK).items.find((item) => item.id === ITEM.card)!;
    if (reply.kind !== "reply") throw new Error("the card's answer is not a reply");
    expect(replyCards(reply, automations(model), TALK, new Map())).toMatchObject([{ draft: 0, automation: null }]);
    expect(reply.automation_drafts![0]!.schedule).toEqual({ kind: "daily", time: "09:00" });

    const registered = made();
    const [automation] = automations(registered);
    expect(automation).toMatchObject({ id: AUTOMATION_ID, bot: { id: DEV }, running: false });
    expect(automation!.next_run_at_unix_ms).toBe(nextNine(Date.now()));
    expect(replyCards(reply, automations(registered), TALK, new Map())).toMatchObject([{ draft: 0, automation: { id: AUTOMATION_ID } }]);
  });

  it("refuses a card no reply holds, and keeps the morning until something is registered", () => {
    expect(world.call!(answered(), register({ thread: TALK, item: ITEM.earlierReply, draft: 0 })).answer).toEqual({ ok: false, code: "automation_card_unknown" });
    expect(world.apply(answered(), event(NIGHT))).toBeNull();
  });

  it("plays the morning: the run works in the automation's one thread, then the main conversation tells what it found under its answer", () => {
    const night = applied(made(), event(NIGHT));
    const startsAt = world.later!(night)!;
    expect(startsAt.at - night.run!.nightAt).toBe(NIGHT_MS);
    const running = applied(night, startsAt.event);
    const working = () => {
      const snapshot = world.snapshot(running, Date.now());
      return botTiles([{ id: DEV }], snapshot.hideBot!.threads, noticesOf(withNotices(snapshot.rest, snapshot.notices)))[0]!.working;
    };
    expect(working()).toBe(true);
    expect(read(running, RUN_THREAD).items.map((item) => item.kind)).toEqual(["user"]);
    expect(world.later!(running)!.at - running.run!.startedAt!).toBe(RUN_MS);

    const done = beats(running);
    const talk = read(done, TALK);
    const told = talk.items.at(-1)!;
    expect(told).toMatchObject({ id: ITEM.told, kind: "reply", automation_threads: [RUN_THREAD] });
    // The thread's line stands under the answer that tells it, as the conversation lays its lines.
    const rows = world.snapshot(done, Date.now()).hideBot!.threads.rows;
    expect(startedByItem(rows, toldThreads(talk.items), TALK).get(ITEM.told)?.map((row) => row.number)).toEqual([RUN_THREAD]);
    expect(read(done, RUN_THREAD).items).toMatchObject([{ kind: "user", author: { kind: "automation", id: AUTOMATION_ID, run: { number: 1, outcome: "found" } } }, { kind: "reply" }]);
    expect(automations(done)[0]).toMatchObject({ running: false, thread: { number: RUN_THREAD, state: "done" }, outcomes: { last: { outcome: "found" } } });
    expect(newestCards(talk.items, automations(done), TALK).get(AUTOMATION_ID)).toBe(ITEM.card);
  });

  it("starts the first run at once for 등록하고 지금 한 번 해보기, and the morning then adds no second one", () => {
    const tried = made(true);
    expect(tried.run).not.toBeNull();
    expect(world.apply(tried, event(NIGHT))).toBeNull();
    expect(world.apply(tried, event("automation_run", { id: AUTOMATION_ID }))).toBeNull();
    expect(beats(tried).run!.endedAt).not.toBeNull();
  });
});
