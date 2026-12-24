import { describe, expect, it } from "vitest";
import "../chapters";
import type { DeskThreadCall } from "../../deskThreadCall";
import type { DeskThreadPage } from "../../snapshot";
import { BOT, BOT_THREADS_WORLD, ITEM, TALK, type BotThreadsModel } from "./bot-threads";

const send = (model: BotThreadsModel, call: Extract<DeskThreadCall, { send: unknown }>["send"]) => BOT_THREADS_WORLD.desk!(model, { send: call });
const fromAnswer = { bot: BOT, start: { conversation: TALK, item: ITEM.opens }, text: "lodging", mentions: [], intent: "k1" };

describe("the bot thread practice's new threads (room.md, Opening a thread from a message)", () => {
  it("opens one thread per key, its line under the answer it started from, and refuses an empty message under an unused key", () => {
    const first = send(BOT_THREADS_WORLD.initial(), fromAnswer);
    const model = first.model!;
    expect(first.answer).toEqual({ ok: true, value: { thread: 3 } });
    // The window's receipt ask after a lost answer: the same key returns the same thread and sends nothing again.
    expect(send(model, { ...fromAnswer, text: "" })).toEqual({ model: null, answer: { ok: true, value: { thread: 3 } } });
    expect(send(model, { ...fromAnswer, text: "", intent: "k2" }).answer).toEqual({ ok: false, code: "message_size" });
    const rows = BOT_THREADS_WORLD.snapshot(model, Date.now()).hideBot!.threads.rows;
    expect(rows.find((row) => row.number === 3)?.origin).toMatchObject({ conversation: TALK, item: ITEM.opens, opened_by: "operator" });
  });

  it("places words sent with ⌘↵ in the conversation, as the start of a thread of their own", () => {
    const { model } = send(BOT_THREADS_WORLD.initial(), { bot: BOT, start: "new", text: "flights", mentions: [] });
    const read = (thread: number) => (BOT_THREADS_WORLD.desk!(model!, { read: { thread } }).answer as { ok: true; value: DeskThreadPage }).value;
    const placed = read(TALK).items.find((item) => item.kind === "user" && item.text === "flights")!;
    expect(read(3).head).toMatchObject({ item: placed.id, text: "flights", is_start: true });
  });
});
