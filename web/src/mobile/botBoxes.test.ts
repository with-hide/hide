// What a bot's boxes on the phone hold, send and keep when an answer is lost or words are written meanwhile (contract B6, B22): the
// calls as they leave the phone, with no screen. `botsTab.test.tsx` holds what the boxes draw.
import { beforeEach, expect, it } from "vitest";
import { bindBotThreads, boxKey, clearStart, onBotThreadResult, refuseWaitingBotCalls, sendBot, stopBot, type BotBox } from "./botThreads";
import type { PhoneMessage } from "./protocol";
import { openThread, patch, setBotDraft, usePhone } from "./store";
import { addFile, BATCH_BYTES, bindUploads, FILE_BYTES, onAttachAck, removeFile, REPLY_BAR, reserveFile, resetUploads } from "./uploads";

const START = { kind: "start" as const, bot: "deploy", start: { conversation: 90, item: 5 } };
const TALK: BotBox = { kind: "talk", bot: "deploy" };
const start = boxKey(START);

type Sent = { request_id: string; call: { send: Record<string, unknown> } };
let computer = 0;
let calls: Sent[] = [];
let uploads: Extract<PhoneMessage, { type: "attach_begin" }>[] = [];

beforeEach(() => {
  calls = [];
  uploads = [];
  let next = 0;
  resetUploads();
  refuseWaitingBotCalls();
  // Another computer each time: a press left unanswered is kept by its computer.
  patch({ connected: true, room: `computer-${(computer += 1)}`, files: [], fileNotices: {}, botDrafts: {}, botRefusal: null, botStopping: null, botOpen: "deploy", startOpen: 5, threadOpen: null, backTrail: [] });
  bindBotThreads((message) => { calls.push(message as unknown as Sent); return true; }, () => `key-${(next += 1)}`);
  bindUploads((message) => { if (message.type === "attach_begin") uploads.push(message); return true; });
});

const draftOf = (box: string) => usePhone.getState().botDrafts[box];
const press = (box: BotBox) => sendBot(box, draftOf(boxKey(box))?.text ?? "", draftOf(boxKey(box)));
const answer = (result: { ok: true; value: unknown } | { ok: false; code: string }) => onBotThreadResult({ type: "bot_thread_result", request_id: calls.at(-1)!.request_id, ...result } as never);
const last = () => calls.at(-1)!.call.send;
/** A file picked in `box`, on the computer whole. */
function pick(box: string, name: string): void {
  addFile(reserveFile(box, name, "file")!, { name, bytes: new Uint8Array(3), kind: "file", thumb: null });
  onAttachAck({ stage: uploads.at(-1)!.stage, done: true });
}
const filesOf = (box: string) => usePhone.getState().files.filter((file) => file.box === box).map((file) => file.name);

it("sends a press whose answer was lost under the same keys, so the computer makes one thread", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  refuseWaitingBotCalls();
  press(START);
  expect(calls[1]).toEqual(calls[0]);
});

it("asks whether a new thread was made before it sends the edited words, which go on as a reply to the one that was", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  const first = last();
  refuseWaitingBotCalls();
  setBotDraft(start, { text: "Draft the notes, short" });
  press(START);
  expect(last()).toEqual({ bot: "deploy", start: START.start, text: "", intent: first.intent });
  answer({ ok: true, value: { thread: 14 } });
  expect(calls).toHaveLength(2);
  expect(draftOf(start)).toBeUndefined();
  expect(draftOf("thread:14")?.text).toBe("Draft the notes, short");
  expect(usePhone.getState()).toMatchObject({ threadOpen: 14, startOpen: null, botSending: null });
});

it("sends the edited words under a new key once the computer says the first press never came, and keeps them after any other answer", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  const first = last();
  refuseWaitingBotCalls();
  setBotDraft(start, { text: "Draft the notes, short" });
  press(START);
  answer({ ok: false, code: "busy" });
  expect(usePhone.getState().botRefusal).toEqual({ box: start, code: "busy" });
  press(START);
  expect(last()).toMatchObject({ text: "", intent: first.intent });
  answer({ ok: false, code: "message_size" });
  expect(last()).toMatchObject({ start: START.start, text: "Draft the notes, short" });
  expect(last().intent).not.toBe(first.intent);
  answer({ ok: true, value: { thread: 15 } });
  expect(usePhone.getState()).toMatchObject({ threadOpen: 15, botDrafts: {} });
});

it("sends only what the press held once the first is known not to have come, and keeps what was picked while it asked", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  refuseWaitingBotCalls();
  setBotDraft(start, { text: "Draft the notes, short" });
  pick(start, "pressed.txt");
  press(START);
  pick(start, "next.txt");
  setBotDraft(start, { text: "And the title" });
  answer({ ok: false, code: "message_size" });
  expect(last()).toMatchObject({ text: "Draft the notes, short", stages: [uploads[0]!.stage] });
  answer({ ok: true, value: { thread: 42 } });
  expect([filesOf("thread:42"), draftOf("thread:42")?.text]).toEqual([["next.txt"], "And the title"]);
});

it("sends no part of a press whose file left the box while it asked, even for another of the same name", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  refuseWaitingBotCalls();
  setBotDraft(start, { text: "Draft the notes, short" });
  pick(start, "pressed.txt");
  press(START);
  removeFile(usePhone.getState().files[0]!.id);
  pick(start, "pressed.txt");
  const asked = calls.length;
  answer({ ok: false, code: "message_size" });
  expect(calls).toHaveLength(asked);
  expect(usePhone.getState()).toMatchObject({ botSending: null, botRefusal: { box: start, code: "files_changed" } });
  expect([draftOf(start)?.text, filesOf(start)]).toEqual(["Draft the notes, short", ["pressed.txt"]]);
  // The next press is a whole one, with what the box holds now.
  press(START);
  expect(last()).toMatchObject({ text: "Draft the notes, short", stages: [uploads[1]!.stage] });
});

it("takes what was written and picked while a new thread was sent to its reply box", () => {
  setBotDraft(start, { text: "Draft the notes" });
  pick(start, "brief.md");
  press(START);
  setBotDraft(start, { text: "And the title" });
  pick(start, "title.md");
  const reading = reserveFile(start, "later.md", "file")!;
  // A press sent twice under one request is answered with no thread, so its intent is asked for it.
  answer({ ok: true, value: { thread: null } });
  expect(last()).toMatchObject({ text: "", start: START.start });
  answer({ ok: true, value: { thread: 16 } });
  expect(draftOf("thread:16")?.text).toBe("And the title");
  addFile(reading, { name: "later.md", bytes: new Uint8Array(3), kind: "file", thumb: null });
  expect([filesOf(start), filesOf("thread:16")]).toEqual([[], ["title.md", "later.md"]]);
  expect(usePhone.getState().threadOpen).toBe(16);
});

it("asks about a lost press of a new thread even after its draft was cleared", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  const first = last();
  refuseWaitingBotCalls();
  clearStart(START.start);
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  expect(last()).toMatchObject({ text: "", intent: first.intent });
  // An answer that names no thread settles nothing: the words and the key stay.
  answer({ ok: true, value: { thread: null } });
  expect(draftOf(start)?.text).toBe("Draft the notes");
  press(START);
  expect(last()).toMatchObject({ text: "", intent: first.intent });
  answer({ ok: true, value: { thread: 17 } });
  expect(usePhone.getState().threadOpen).toBe(17);
});

it("goes on with another agent only on a computer whose bots keep a conversation", () => {
  const thread: BotBox = { kind: "reply", thread: 12 };
  const bots = (bot: object) => patch({ bots: { agents: [], bots: [{ id: "deploy", ...bot }], rows: [], asks: [] } as never });
  bots({});
  expect(sendBot(thread, "Go on", undefined, "codex")).toBe(false);
  expect(calls).toHaveLength(0);
  bots({ conversation: null });
  expect(sendBot(thread, "Go on", undefined, "codex")).toBe(true);
  expect(last()).toMatchObject({ thread: 12, continue_with: "codex" });
});

it("keeps each box's files its own, and sends only those of the box pressed", () => {
  const talk = boxKey(TALK);
  pick(talk, "keep.txt");
  pick(start, "start.txt");
  pick(REPLY_BAR, "reply.txt");
  expect([filesOf(talk), filesOf(start), filesOf(REPLY_BAR)]).toEqual([["keep.txt"], ["start.txt"], ["reply.txt"]]);
  setBotDraft(start, { text: "With this" });
  press(START);
  expect(last().stages).toEqual([uploads[1]!.stage]);
  answer({ ok: true, value: { thread: 18 } });
  expect([filesOf(talk), filesOf(start), filesOf("thread:18"), filesOf(REPLY_BAR)]).toEqual([["keep.txt"], [], [], ["reply.txt"]]);
});

it("leaves out a file past what every box together may hold, and keeps each box's own", () => {
  for (let box = 0; box < 2; box += 1) for (let file = 0; file < BATCH_BYTES / FILE_BYTES; file += 1) addFile(reserveFile(`thread:${box}`, `${file}`, "file")!, { name: `${file}`, bytes: new Uint8Array(FILE_BYTES), kind: "file", thumb: null });
  addFile(reserveFile(start, "more.txt", "file")!, { name: "more.txt", bytes: new Uint8Array(1), kind: "file", thumb: null });
  expect([filesOf("thread:0").length, filesOf("thread:1").length, filesOf(start)]).toEqual([4, 4, []]);
  expect(usePhone.getState().fileNotices).toEqual({ [start]: { kind: "too_much" } });
});

it("sends a room message that names a bot picked with @ as a new thread that bot leads, while the words go on after the pick", () => {
  patch({ botTalks: true });
  const room = boxKey(TALK);
  setBotDraft(room, { text: "@마케팅 ", bots: [{ kind: "bot", id: "mk", name: "마케팅" }] });
  setBotDraft(room, { text: "@마케팅 소개 문구 줄여 줘" });
  press(TALK);
  expect(last()).toMatchObject({ bot: "deploy", start: "new", text: "@마케팅 소개 문구 줄여 줘", to: ["mk"] });
  answer({ ok: true, value: { thread: 20 } });
  // The pick left with the words it went with: the same name typed by hand is only words.
  setBotDraft(room, { text: "@마케팅 다시" });
  press(TALK);
  expect(calls).toHaveLength(2);
  expect(last()).toMatchObject({ source: "conversation" });
  expect(last().to).toBeUndefined();
  patch({ botTalks: false });
});

it("sends an answer written in the conversation's box to the thread that asked, and keeps the box's words when it is refused", () => {
  const quote = { item: 24, who: null, at_ms: 5, line: "이슈로 남길까요?", thread: 43, asks: "desk:43:24" };
  setBotDraft(boxKey(TALK), { text: "응", quote });
  press(TALK);
  expect(last()).toEqual({ thread: 43, text: "응", intent: expect.any(String) });
  answer({ ok: false, code: "busy" });
  expect(draftOf(boxKey(TALK))).toEqual({ text: "응", quote });
  press(TALK);
  answer({ ok: true, value: { thread: 43 } });
  expect(draftOf(boxKey(TALK))).toBeUndefined();
  expect(usePhone.getState().answeredHere.at(-1)).toMatchObject({ box: boxKey(TALK), thread: 43 });
});

// ■ (operator, 2026-12-22): what it gives back stands in this phone's box before the computer is told so, which until then keeps it
// in the conversation.
const row = (number: number, origin?: object) => ({ number, bot: "deploy", rev: 1, ...(origin ? { origin } : {}) });
/** The bot's conversation is 90, and thread 14 stands beside it. */
const held = (origin?: object) => patch({ bots: { agents: [], bots: [{ id: "deploy", conversation: { number: 90, rev: 1 } }], rows: [row(14, origin)], asks: [] } as never });
const back = (text: string, files: object[] = [], more: object = {}) => answer({ ok: true, value: { back: { text, files }, item: 7, ...more } });
const asked = () => calls.map((one) => one.call as Record<string, unknown>).filter((call) => !("send" in call));
/** A message of `box` with a file, taken by the computer; the name it keeps the file under. */
function sentWithFile(box: BotBox): { name: string; stored: string } {
  setBotDraft(boxKey(box), { text: "이거 봐 줘" });
  pick(boxKey(box), "a.txt");
  press(box);
  answer({ ok: true, value: { thread: 14 } });
  return { name: "a.txt", stored: `${uploads.at(-1)!.stage}-a.txt` };
}

it("puts what ■ gave back before the words and files written since, the file uploaded again, and then says the box holds it", () => {
  held();
  const file = sentWithFile(TALK);
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "그리고" });
  pick(talk, "b.txt");
  stopBot(90);
  stopBot(90);
  expect(asked()).toEqual([{ stop: { thread: 90 } }]);
  back("이거 봐 줘", [file]);
  expect([draftOf(talk)?.text, filesOf(talk)]).toEqual(["이거 봐 줘\n그리고", ["a.txt", "b.txt"]]);
  expect(asked()).toEqual([{ stop: { thread: 90 } }, { stop_taken: { thread: 90, item: 7 } }]);
  onAttachAck({ stage: uploads.at(-1)!.stage, done: true });
  press(TALK);
  expect(last().stages).toEqual([uploads.at(-1)!.stage, uploads.at(-2)!.stage]);
});

it.each([
  ["whose answer was lost", () => { stopBot(14); const lost = calls.at(-1)!.request_id; refuseWaitingBotCalls(); onBotThreadResult({ type: "bot_thread_result", request_id: lost, ok: true, value: { back: { text: "보낸 말", files: [] }, item: 7 } } as never); }],
  ["with a file this page did not send", () => { stopBot(14); back("보낸 말", [{ name: "a.png", stored: "00000001-0123-4123-8123-0123456789ab-a.png" }]); }],
  ["too long for a phone's message", () => { stopBot(14); back("가".repeat(8000)); }],
  ["of a turn that had done something", () => { stopBot(14); answer({ ok: true, value: { back: null } }); }],
])("leaves a message %s in the conversation and the box as it was", (_, stop) => {
  held();
  setBotDraft("thread:14", { text: "쓰던 말" });
  stop();
  expect(asked()).toEqual([{ stop: { thread: 14 } }]);
  expect(usePhone.getState()).toMatchObject({ botDrafts: { "thread:14": { text: "쓰던 말" } }, botStopping: null, files: [] });
});

// The same press sent again would be answered from its claim and never reach the bot, so the words would be gone from the box.
it("sends words ■ took back as a new message, one whose own send was never answered too, and holds them once", () => {
  held();
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "잘못 보냄" });
  press(TALK);
  const first = calls.at(-1)!;
  refuseWaitingBotCalls();
  stopBot(90);
  back("잘못 보냄");
  expect(draftOf(talk)?.text).toBe("잘못 보냄");
  press(TALK);
  expect(last().text).toBe("잘못 보냄");
  expect([calls.at(-1)!.request_id, last().intent]).not.toContain(first.request_id);
  expect(last().intent).not.toBe(first.call.send.intent);
});

// A new thread's lost press is asked about by its intent, which the computer would answer with the thread that just left.
it("sends a new thread's words ■ took back as a new thread, though their first send was never answered", () => {
  const origin = { conversation: 90, item: 5, opened_by: "operator", asked_in: "thread" };
  held(origin);
  setBotDraft(start, { text: "첫 글" });
  press(START);
  const first = last();
  refuseWaitingBotCalls();
  openThread("deploy", 14);
  stopBot(14);
  back("첫 글", [], { thread_leaves: true });
  expect(draftOf(start)?.text).toBe("첫 글");
  press(START);
  expect(last()).toMatchObject({ start: START.start, text: "첫 글" });
  expect(last().intent).not.toBe(first.intent);
});

it.each([
  ["the new thread's box under the message it started from", { conversation: 90, item: 5, opened_by: "operator", asked_in: "thread" }, start, { threadOpen: null, startOpen: 5 }],
  ["its bot's box when it was asked in the conversation", { conversation: 90, item: 5, opened_by: "operator", asked_in: "conversation" }, boxKey(TALK), { threadOpen: null, startOpen: null, botOpen: "deploy" }],
])("puts the words of a thread that leaves with its only message into %s, and opens that page", (_, origin, box, open) => {
  held(origin);
  patch({ startOpen: null });
  openThread("deploy", 14);
  setBotDraft("thread:14", { text: "이어 쓰던 말" });
  pick("thread:14", "b.txt");
  setBotDraft(box, { text: "먼저 있던 말" });
  stopBot(14);
  back("첫 글", [], { thread_leaves: true });
  expect(draftOf(box)?.text).toBe("첫 글\n이어 쓰던 말\n먼저 있던 말");
  expect([filesOf(box), draftOf("thread:14")]).toEqual([["b.txt"], undefined]);
  expect(asked().at(-1)).toEqual({ stop_taken: { thread: 14, item: 7 } });
  expect(usePhone.getState()).toMatchObject(open);
});
