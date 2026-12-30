// What a bot's boxes on the phone hold, send and keep when an answer is lost or words are written meanwhile (contract B6, B22): the
// calls as they leave the phone, with no screen. `botsTab.test.tsx` holds what the boxes draw.
import "fake-indexeddb/auto";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { answerBot, bindBotThreads, boxKey, clearStart, onBotThreadResult, refuseWaitingBotCalls, resumeBotWords, sendBot, stopBot, talkBot, type BotBox } from "./botThreads";
import { bindBoxes, leaveWords, restoreWords } from "./keptBoxes";
import { readList } from "./keptStore";
import type { PhoneMessage } from "./protocol";
import { openBot, openBotThreads, openThread, patch, popBack, setBotDraft, usePhone } from "./store";
import { addFile, BATCH_BYTES, bindUploads, FILE_BYTES, onAttachAck, REPLY_BAR, reserveFile, resetUploads } from "./uploads";

const START = { kind: "start" as const, bot: "deploy", start: { conversation: 90, item: 5 } };
const TALK: BotBox = { kind: "talk", bot: "deploy" };
const start = boxKey(START);

type Sent = { request_id: string; call: { send: Record<string, unknown> } };
let computer = 0;
let calls: Sent[] = [];
let uploads: Extract<PhoneMessage, { type: "attach_begin" }>[] = [];

const pairing = () => ({ room: usePhone.getState().room!, credential: "credential" });
bindBoxes(pairing);
afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); });

beforeEach(() => {
  vi.stubGlobal("indexedDB", new IDBFactory());
  leaveWords();
  calls = [];
  uploads = [];
  let next = 0;
  resetUploads();
  refuseWaitingBotCalls();
  // Another computer each time: a press left unanswered is kept by its computer.
  patch({ connected: true, room: `computer-${(computer += 1)}`, files: [], fileNotices: {}, botDrafts: {}, botRefusal: null, sent: [], botStopping: null, botOpen: "deploy", startOpen: 5, threadOpen: null, backTrail: [] });
  bindBotThreads((message) => { calls.push(message as unknown as Sent); return true; }, () => `key-${(next += 1)}`);
  bindUploads((message) => { if (message.type === "attach_begin") uploads.push(message); return true; });
});

const draftOf = (box: string) => usePhone.getState().botDrafts[box];
const press = (box: BotBox) => sendBot(box, draftOf(boxKey(box))?.text ?? "", draftOf(boxKey(box)));
const answer = (result: { ok: true; value: unknown } | { ok: false; code: string }) => onBotThreadResult({ type: "bot_thread_result", request_id: calls.at(-1)!.request_id, ...result } as never);
/** The computer cannot say what became of the last send. */
const nobodyKnows = () => answer({ ok: false, code: "uncertain" });
const last = () => calls.at(-1)!.call.send;
/** A file picked in `box`, on the computer whole. */
function pick(box: string, name: string): void {
  addFile(reserveFile(box, name, "file")!, { name, bytes: new Uint8Array(3), kind: "file", thumb: null });
  onAttachAck({ stage: uploads.at(-1)!.stage, done: true });
}
const filesOf = (box: string) => usePhone.getState().files.filter((file) => file.box === box).map((file) => file.name);

it("sends a press nobody can tell of again under the same keys, so the computer makes one thread", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  nobodyKnows();
  press(START);
  expect(calls[1]).toEqual(calls[0]);
});

it("asks whether a new thread was made before it sends the edited words, which go on as a reply to the one that was", () => {
  setBotDraft(start, { text: "Draft the notes" });
  press(START);
  const first = last();
  nobodyKnows();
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
  nobodyKnows();
  setBotDraft(start, { text: "Draft the notes, short" });
  press(START);
  answer({ ok: false, code: "busy" });
  expect(draftOf(start)?.unsent).toBe("busy");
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
  nobodyKnows();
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

it("gives back a message not taken, its files with it, before what was written since, with those that waited behind it", () => {
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "첫째" });
  pick(talk, "first.txt");
  press(TALK);
  expect([draftOf(talk), filesOf(talk)]).toEqual([undefined, []]);
  setBotDraft(talk, { text: "둘째" });
  press(TALK);
  setBotDraft(talk, { text: "쓰던 말" });
  pick(talk, "next.txt");
  expect(calls).toHaveLength(1);
  answer({ ok: false, code: "busy" });
  expect(calls).toHaveLength(1);
  expect([draftOf(talk)?.text, filesOf(talk), usePhone.getState().sent]).toEqual(["첫째\n둘째\n쓰던 말", ["first.txt", "next.txt"], []]);
  expect(draftOf(talk)?.unsent).toBe("busy");
});

it("keeps why a message came back with its words, wherever the phone went meanwhile, until they change", () => {
  held();
  const thread: BotBox = { kind: "reply", thread: 14 };
  setBotDraft(boxKey(thread), { text: "봐 줘" });
  press(thread);
  openBot("deploy");
  answer({ ok: false, code: "busy" });
  openThread("deploy", 14);
  expect(draftOf("thread:14")).toEqual({ text: "봐 줘", unsent: "busy" });
  setBotDraft("thread:14", { next: "codex" });
  expect(draftOf("thread:14")?.unsent).toBe("busy");
  setBotDraft("thread:14", { text: "봐 주세요", next: undefined });
  expect(draftOf("thread:14")).toEqual({ text: "봐 주세요" });
});

it("keeps why files sent with no words came back, with the files, and forgets it once they are sent", () => {
  const talk = boxKey(TALK);
  pick(talk, "a.txt");
  press(TALK);
  answer({ ok: false, code: "busy" });
  expect([draftOf(talk), filesOf(talk)]).toEqual([{ text: "", unsent: "busy" }, ["a.txt"]]);
  press(TALK);
  expect([draftOf(talk), filesOf(talk)]).toEqual([undefined, []]);
});

it("tells talk mode its turn was refused, though typed words waited behind it", async () => {
  held();
  const turn = talkBot(TALK)("말로 한 것");
  setBotDraft(boxKey(TALK), { text: "친 것" });
  press(TALK);
  answer({ ok: false, code: "busy" });
  expect(await turn).toBe("refused");
  expect(draftOf(boxKey(TALK))?.text).toBe("친 것");
});

it("lets the files of a message the page shows go when its answer never comes", () => {
  held();
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "이거" });
  pick(talk, "a.txt");
  press(TALK);
  patch({ sent: usePhone.getState().sent.map((one) => ({ ...one, shown: true })) });
  refuseWaitingBotCalls();
  expect([usePhone.getState().files, usePhone.getState().sent, draftOf(talk), usePhone.getState().botRefusal]).toEqual([[], [], undefined, null]);
});

it("sends what was pressed meanwhile once the one before was taken, in the order pressed, over every box", () => {
  setBotDraft(boxKey(TALK), { text: "첫째" });
  press(TALK);
  const thread: BotBox = { kind: "reply", thread: 14 };
  setBotDraft(boxKey(thread), { text: "둘째" });
  press(thread);
  setBotDraft(boxKey(TALK), { text: "셋째" });
  press(TALK);
  for (const text of ["첫째", "둘째", "셋째"]) {
    expect(last().text).toBe(text);
    answer({ ok: true, value: { thread: 90 } });
  }
  expect(calls).toHaveLength(3);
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
  nobodyKnows();
  clearStart(START.start);
  setBotDraft(start, { text: "Draft the title" });
  press(START);
  expect(last()).toMatchObject({ text: "", intent: first.intent });
  // An answer that names no thread settles nothing: the words and the key stay.
  answer({ ok: true, value: { thread: null } });
  expect(draftOf(start)?.text).toBe("Draft the title");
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
  expect(usePhone.getState().fileNotices).toEqual({ [start]: { kind: "too_much", limit: 2 * BATCH_BYTES } });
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
  expect(draftOf(boxKey(TALK))).toEqual({ text: "응", quote, unsent: "busy" });
  press(TALK);
  answer({ ok: true, value: { thread: 43 } });
  expect(draftOf(boxKey(TALK))).toBeUndefined();
  expect(usePhone.getState().answeredHere.at(-1)).toMatchObject({ box: boxKey(TALK), thread: 43 });
});

// Where the operator answers decides who is told what comes of it (2026-12-28); an older computer refuses a send field it does not know.
it("says whether a thread's question was answered in the main conversation, only to a computer that takes the word", () => {
  const quote = { item: 24, who: null, at_ms: 5, line: "이슈로 남길까요?", asks: "desk:43:24", card: 24 };
  const inMain = () => {
    setBotDraft(boxKey(TALK), { text: "응", quote: { ...quote, thread: 43 } });
    press(TALK);
    answer({ ok: true, value: { thread: 43 } });
    const written = last();
    void answerBot(43, 24, "남기기", "choice", true);
    answer({ ok: true, value: { thread: 43 } });
    return [written.from_conversation, last().from_conversation];
  };
  expect(inMain()).toEqual([undefined, undefined]);
  patch({ answersFromConversation: true });
  expect(inMain()).toEqual([true, true]);
  void answerBot(43, 24, "남기기", "choice");
  answer({ ok: true, value: { thread: 43 } });
  expect(last(), "its card in the thread").toEqual({ thread: 43, text: "남기기", ask: 24, way: "choice", from_conversation: false });
  patch({ answersFromConversation: false });
});

// ■ (operator, 2026-12-22): what it gives back is on this phone and in its box before the computer is told so, which until then keeps
// it in the conversation.
const row = (number: number, origin?: object) => ({ number, bot: "deploy", rev: 1, ...(origin ? { origin } : {}) });
/** The bot's conversation is 90, and thread 14 stands beside it. */
const held = (origin?: object) => patch({ bots: { agents: [], bots: [{ id: "deploy", conversation: { number: 90, rev: 1 } }], rows: [row(14, origin)], asks: [] } as never });
/** The phone's own writes so far are done, and what waited on them went on. */
const settle = async () => { await readList(pairing()); await Promise.resolve(); };
const back = async (text: string, more: object = {}) => { answer({ ok: true, value: { back: text, item: 7, ...more } }); await settle(); };
const asked = () => calls.map((one) => one.call as Record<string, unknown>).filter((call) => !("send" in call));
/** The page loaded again on the same computer: its memory gone, what the phone keeps still there. */
async function reload(): Promise<void> {
  await settle();
  leaveWords();
  patch({ botDrafts: {} });
  await restoreWords();
}

it("puts what ■ gave back before the words written since, on the phone too, and then says the box holds it", async () => {
  held();
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "그리고" });
  stopBot(90);
  stopBot(90);
  expect(asked()).toEqual([{ stop: { thread: 90 } }]);
  answer({ ok: true, value: { back: "이거 봐 줘", item: 7 } });
  expect([draftOf(talk)?.text, asked().length], "nothing before it is on the phone").toEqual(["그리고", 1]);
  await settle();
  expect(asked()).toEqual([{ stop: { thread: 90 } }, { stop_taken: { thread: 90, item: 7 } }]);
  expect(draftOf(talk)?.text).toBe("이거 봐 줘\n그리고");
  await reload();
  expect(draftOf(talk)?.text).toBe("이거 봐 줘\n그리고");
});

it("holds the words ■ gave back through a page loaded again, as edited since, until they are sent or cleared", async () => {
  held();
  const talk = boxKey(TALK);
  for (const gone of [() => { press(TALK); answer({ ok: true, value: { thread: 90 } }); }, () => setBotDraft(talk, { text: "" })]) {
    stopBot(90);
    await back("잘못 보냄");
    setBotDraft(talk, { text: "고친 말" });
    await reload();
    expect(draftOf(talk)?.text).toBe("고친 말");
    gone();
    await reload();
    expect(draftOf(talk)).toBeUndefined();
  }
});

it.each([
  ["whose answer was lost", async () => { const lost = calls.at(-1)!.request_id; refuseWaitingBotCalls(); onBotThreadResult({ type: "bot_thread_result", request_id: lost, ok: true, value: { back: "보낸 말", item: 7 } } as never); await settle(); }],
  ["too long for a phone's message", () => back("가".repeat(8000))],
  ["the computer gives none of", async () => { answer({ ok: true, value: { back: null } }); await settle(); }],
  ["this phone could not write", async () => { vi.spyOn(console, "warn").mockImplementation(() => undefined); const broken = vi.spyOn(IDBObjectStore.prototype, "put").mockImplementation(() => { throw new DOMException("full", "QuotaExceededError"); }); await back("보낸 말"); broken.mockRestore(); }],
  ["a page moved to another computer was given", async () => { answer({ ok: true, value: { back: "보낸 말", item: 7 } }); patch({ room: "elsewhere" }); await settle(); }],
])("leaves a message %s in the conversation and the box as it was", async (_, stopped) => {
  held();
  setBotDraft("thread:14", { text: "쓰던 말" });
  stopBot(14);
  await stopped();
  expect(asked()).toEqual([{ stop: { thread: 14 } }]);
  expect(usePhone.getState()).toMatchObject({ botDrafts: { "thread:14": { text: "쓰던 말" } }, botStopping: null });
});

// The same press sent again would be answered from its claim and never reach the bot, so the words would be gone from the box. The
// computer keeps a message without the space a phone's keyboard leaves at its end.
it("sends words ■ took back as a new message, one whose own send was never answered too, and holds them once", async () => {
  held();
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "잘못 보냄 " });
  press(TALK);
  const first = calls.at(-1)!;
  refuseWaitingBotCalls();
  stopBot(90);
  await back("잘못 보냄");
  expect(draftOf(talk)?.text).toBe("잘못 보냄");
  press(TALK);
  expect(last().text).toBe("잘못 보냄");
  expect(last().intent).not.toBe(first.call.send.intent);
});

// Issue 4185: a turn given words while it ran gives several back at once, on lines of their own, and the lost send may be one of them.
it.each([
  ["one of them", "둘째 ", "첫째\n둘째"],
  ["only the start of one", "둘", "첫째\n둘째\n둘"],
])("puts several messages ■ gave back into the box in their order, each once, when the send never answered is %s", async (_, lost, boxed) => {
  held();
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: lost });
  press(TALK);
  nobodyKnows();
  stopBot(90);
  await back("첫째\n둘째");
  expect(draftOf(talk)?.text).toBe(boxed);
  expect(asked().filter((call) => "stop_taken" in call)).toEqual([{ stop_taken: { thread: 90, item: 7 } }]);
  press(TALK);
  expect(last().text).toBe(boxed);
});

it("lets go of a message the page never showed once ■ gave its words back", async () => {
  held();
  const talk = boxKey(TALK);
  setBotDraft(talk, { text: "잘못 보냄" });
  press(TALK);
  answer({ ok: true, value: { thread: 90 } });
  expect(usePhone.getState().sent).toMatchObject([{ place: talk, state: "taken" }]);
  stopBot(90);
  await back("잘못 보냄");
  expect([usePhone.getState().sent, draftOf(talk)?.text]).toEqual([[], "잘못 보냄"]);
});

it("takes a new thread's first message, and what was pressed behind it as a reply, to the thread it made", () => {
  setBotDraft(start, { text: "첫 글" });
  press(START);
  setBotDraft(start, { text: "둘째" });
  press(START);
  answer({ ok: true, value: { thread: 21 } });
  expect(usePhone.getState().sent.map((one) => [one.place, one.text, one.state])).toEqual([["thread:21", "첫 글", "taken"], ["thread:21", "둘째", "going"]]);
  expect(last()).toEqual({ thread: 21, text: "둘째", intent: expect.any(String) });
});

const STARTED = { conversation: 90, item: 5, opened_by: "operator", asked_in: "thread" };

// A new thread's lost press is asked about by its intent, which the computer would answer with the thread that just left.
it("sends a new thread's words ■ took back as a new thread, though their first send was never answered", async () => {
  held(STARTED);
  setBotDraft(start, { text: "첫 글" });
  press(START);
  const first = last();
  nobodyKnows();
  openThread("deploy", 14);
  stopBot(14);
  await back("첫 글", { thread_leaves: true });
  expect(draftOf(start)?.text).toBe("첫 글");
  press(START);
  expect(last()).toMatchObject({ start: START.start, text: "첫 글" });
  expect(last().intent).not.toBe(first.intent);
});

it.each([
  ["the new thread's box under the message it started from", STARTED, start, { threadOpen: null, startOpen: 5 }],
  ["its bot's box when it was asked in the conversation", { ...STARTED, asked_in: "conversation" }, boxKey(TALK), { threadOpen: null, startOpen: null, botOpen: "deploy" }],
])("puts the words of a thread that leaves with its only message into %s, and opens that page once the computer let it go", async (_, origin, box, open) => {
  held(origin);
  patch({ startOpen: null });
  openThread("deploy", 14);
  setBotDraft("thread:14", { text: "이어 쓰던 말" });
  pick("thread:14", "b.txt");
  setBotDraft(box, { text: "먼저 있던 말" });
  stopBot(14);
  await back("첫 글", { thread_leaves: true });
  expect(draftOf(box)?.text).toBe("첫 글\n이어 쓰던 말\n먼저 있던 말");
  expect([filesOf(box), draftOf("thread:14")]).toEqual([["b.txt"], undefined]);
  expect(asked().at(-1)).toEqual({ stop_taken: { thread: 14, item: 7 } });
  expect(usePhone.getState().threadOpen).toBe(14);
  answer({ ok: true, value: { thread: 14 } });
  expect(usePhone.getState()).toMatchObject(open);
});

it("leaves the screen a person went to alone when the thread they stopped leaves, and back from its bot's conversation goes on", async () => {
  held({ ...STARTED, asked_in: "conversation" });
  patch({ startOpen: null, botOpen: null, tab: "agents" });
  openBot("deploy");
  openBotThreads("deploy");
  openThread("deploy", 14);
  const stopped = async () => { stopBot(14); await back("첫 글", { thread_leaves: true }); };
  await stopped();
  openThread("deploy", 15);
  answer({ ok: true, value: { thread: 14 } });
  expect(usePhone.getState().threadOpen).toBe(15);
  popBack();
  await stopped();
  answer({ ok: true, value: { thread: 14 } });
  expect(usePhone.getState()).toMatchObject({ botOpen: "deploy", threadOpen: null, threadsOpen: false });
  expect(popBack()).toEqual({ kind: "list", tab: "agents" });
});

it("sends a pick past one message to a bot from one press, and the same again when nobody can tell of the first", () => {
  const box: BotBox = { kind: "reply", thread: 14 };
  const names = Array.from({ length: 20 }, (_, at) => `${at}.txt`);
  for (const name of names) pick("thread:14", name);
  const stages = uploads.map((upload) => upload.stage);
  setBotDraft("thread:14", { text: "순서대로 봐 줘" });
  press(box);
  nobodyKnows();
  expect(filesOf("thread:14")).toEqual(names);
  press(box);
  expect(calls).toHaveLength(2);
  expect(calls[1]).toEqual(calls[0]);
  answer({ ok: true, value: { thread: 14 } });
  // The bot is at work on the first: the rest wait on the phone, and go by themselves once its thread shows that one.
  expect(calls).toHaveLength(2);
  patch({ sent: usePhone.getState().sent.filter((one) => one.state !== "taken") });
  resumeBotWords();
  expect(last()).toMatchObject({ thread: 14, text: "", stages: stages.slice(8, 16) });
  expect(calls[0]!.call.send).toMatchObject({ text: "순서대로 봐 줘", stages: stages.slice(0, 8) });
});
