// When the computer's record stands for a message this phone drew (mission-186): the same words, by the order they were sent and
// where the record stood at the press.
import { expect, it } from "vitest";
import type { Conversation, PhoneThreadPage } from "./protocol";
import { agentPlace, botPlace, botShown, changed, isCommand, queueShown, sessionPlace, sessionShown, taken, withSent, type SentMessage } from "./sentWords";
import type { BotPage, Detail } from "./store";

const KEY = { device_id: "local", pane_id: "p1" };
const T0 = 1_000_000;

type Line = [id: number, who: "you" | "agent" | "letter", text: string, atS?: number];
const talk = (lines: readonly Line[], more: Partial<Conversation> = {}): Conversation => ({
  messages: [], parts: {}, sessions: {}, before: null, ...more,
  updates: lines.map(([id, who, text, at = id]) => ({ id, update: { sessionUpdate: who === "agent" ? "agent_message_chunk" : "user_message_chunk", messageId: `m${id}`, content: { type: "text", text }, _meta: { hide: { at_ms: T0 + at * 1000, ...(who === "letter" ? { origin: "letter", from: "worker" } : {}) } } } })) as Conversation["updates"],
});
const BEFORE: Line[] = [[1, "you", "좋아요"], [2, "agent", "두 가지예요."]];

let next = 0;
const pressed = (text: string, conversation: Conversation | null = talk(BEFORE), more: Partial<SentMessage> = {}): SentMessage => ({
  id: (next += 1), place: agentPlace(KEY), state: "going", line: false, shown: false, text, files: [], at: 0,
  after: sessionPlace({ conversation, queue: null } as Pick<Detail, "conversation" | "queue">, T0 + 2000), requestId: `r${next}`, stood: null, to: { kind: "agent", key: KEY, draft: { text } }, ...more,
});
const reads = (sent: readonly SentMessage[], lines: readonly Line[], how: { anew?: boolean; dropFrom?: number; more?: Partial<Conversation> } = {}) =>
  sessionShown(sent, KEY, talk(lines, how.more), { anew: how.anew ?? false, dropFrom: how.dropFrom ?? null });
const words = (sent: readonly SentMessage[]) => sent.filter((one) => !one.shown).map((one) => one.text);

it("gives a message to the first line after its press that says it, however the record kept its spaces, and never to one before", () => {
  const sent = [pressed("좋아요"), pressed("끝나면\n\n PR도 올려 줘 ")].map((one) => ({ ...one, state: "taken" as const }));
  expect(words(reads(sent, BEFORE))).toEqual(["좋아요", "끝나면\n\n PR도 올려 줘 "]);
  expect(words(reads(sent, [...BEFORE, [3, "you", "좋아요"]]))).toEqual(["끝나면\n\n PR도 올려 줘 "]);
  expect(reads(sent, [...BEFORE, [3, "you", "좋아요"], [4, "agent", "네"], [5, "you", "끝나면\n\nPR도 올려 줘"]])).toEqual([]);
});

it("takes the same words sent twice as two messages, one line each, whichever frames bring them", () => {
  const sent = [pressed("다시"), pressed("다시")].map((one) => ({ ...one, state: "taken" as const }));
  const once = reads(sent, [...BEFORE, [3, "you", "다시"]]);
  expect(once.map((one) => one.id)).toEqual([sent[1]!.id]);
  expect(words(reads([pressed("다시", undefined, { state: "waiting" })], [...BEFORE, [3, "you", "다시"]]))).toEqual(["다시"]);
  // The same page again brings no second line.
  expect(words(reads(once, [...BEFORE, [3, "you", "다시"], [4, "agent", "네"]]))).toEqual(["다시"]);
  expect(reads(once, [...BEFORE, [3, "you", "다시"], [4, "agent", "네"], [5, "you", "다시"]])).toEqual([]);
});

it("draws a message no more once a record that came before its answer shows it, and lets it go by the answer", () => {
  const one = pressed("좋아요");
  const shown = reads([one], [...BEFORE, [3, "you", "좋아요"]]);
  expect([words(shown), shown.length]).toEqual([[], 1]);
  expect(taken(shown, one.id, false)).toEqual([]);
});

it("reads a message's files off the paths before its words, and one of files alone by its files", () => {
  const files = [{ name: "shot.png", path: "s-shot.png" }];
  const sent = [pressed("이거 봐 줘", undefined, { files, state: "taken" }), pressed("", undefined, { files, state: "taken" })];
  expect(reads(sent, [...BEFORE, [3, "you", '"/tmp/hide/s-shot.png" 이거 봐 줘'], [4, "you", '"/tmp/hide/s-shot.png"']])).toEqual([]);
  expect(words(reads([sent[1]!], [...BEFORE, [3, "you", "다른 말"]]))).toEqual([""]);
});

it("keeps a taken message under a turn that ended late, and lets one the record never holds go once a later turn was answered", () => {
  const command = pressed("/model opus", undefined, { state: "taken" });
  expect(words(reads([pressed("이어서", undefined, { state: "taken" })], [...BEFORE, [3, "agent", "앞 답의 끝"]]))).toEqual(["이어서"]);
  expect(words(reads([command], [...BEFORE, [3, "letter", "worker: done"]]))).toEqual(["/model opus"]);
  expect(reads([command], [...BEFORE, [3, "letter", "worker: done"], [4, "agent", "확인했어요"]])).toEqual([]);
  // One the agent answered with no record of it, as some do a command.
  expect(reads([{ ...command, after: { ...command.after, at: T0 + 2000 } }], [...BEFORE, [3, "agent", "모델을 바꿨어요"]])).toEqual([]);
  // A later message of this phone's shown is past it too; one still on its way is not judged.
  const after = pressed("다음", undefined, { state: "taken" });
  expect(reads([command, after], [...BEFORE, [3, "you", "다음"]])).toEqual([]);
  expect(words(reads([{ ...command, state: "going" }], [...BEFORE, [3, "letter", "x"], [4, "agent", "y"]]))).toEqual(["/model opus"]);
});

it("knows the line in a record read anew or read again otherwise, whose numbers moved, by when it was written", () => {
  const sent = [pressed("좋아요", undefined, { state: "taken" })];
  const anew: Line[] = [[1000, "you", "좋아요", 1], [1001, "agent", "두 가지예요.", 2]];
  expect(words(reads(sent, anew, { anew: true }))).toEqual(["좋아요"]);
  expect(reads(sent, [...anew, [1002, "you", "좋아요", 9]], { anew: true })).toEqual([]);
  // The live page lost a piece, so the new line came under a number the press had seen.
  expect(reads([{ ...sent[0]!, after: { id: 5, line: 0, at: T0 + 2000 } }], [...BEFORE, [3, "you", "좋아요", 9]], { dropFrom: 3 })).toEqual([]);
  // Opened long after, the page begins past it.
  expect(reads(sent, [[2000, "agent", "아주 나중", 500]], { anew: true, more: { before: 2000 } })).toEqual([]);
});

it("takes only the newest line for one pressed before anything of the record was known", () => {
  const blind = (state: SentMessage["state"]) => pressed("좋아요", null, { state, after: { id: null, line: 0, at: null } });
  expect(words(reads([blind("going")], BEFORE))).toEqual(["좋아요"]);
  expect(words(reads([blind("taken")], [...BEFORE, [3, "you", "다른 말"]]))).toEqual(["좋아요"]);
  expect(words(reads([blind("going")], [...BEFORE, [3, "you", "좋아요"]]))).toEqual([]);
});

it("stands in the waiting line until the computer's line holds it, and in the conversation once that line let it go", () => {
  const queue = (...lines: [number, string][]) => ({ state: "waiting" as const, max: 8, full: false, lines: lines.map(([id, text]) => ({ id, text, files: [], sending: false })) });
  const one = pressed("테스트도", undefined, { state: "taken", line: true });
  expect(queueShown([one], KEY, queue([4, "테스트도"]))).toEqual([]);
  expect(queueShown([{ ...one, after: { ...one.after, line: 4 } }], KEY, queue([4, "테스트도"]))).toMatchObject([{ line: false }]);
  expect(queueShown([{ ...one, state: "going" }], KEY, null)).toMatchObject([{ line: true, shown: false }]);
  expect(queueShown([one], KEY, null)).toMatchObject([{ line: false, shown: false }]);
});

const page = (items: PhoneThreadPage["items"], more: Partial<PhoneThreadPage> = {}): BotPage => ({ thread: 14, state: "ok", stale: false, older: [], olderMore: null, olderReading: false, olderFailed: false, page: { row: {} as never, head: { item: 1, text: "첫 글", mentions: [], files: [], at_unix_ms: T0 }, items, more: false, queued: [], ...more } });
const mine = (id: number, text: string, more: object = {}) => ({ kind: "user" as const, id, text, at_ms: T0, mentions: [], files: [], ...more });
const reply = (id: number) => ({ kind: "reply" as const, id, agent: "claude" as const, text: "네", at_ms: T0, state: "done" as const, sessions: [], missions: [] });

it("finds a bot's message among its items, its first post and what waits, by its number, whole or cut", () => {
  const held = page([mine(2, "다시"), reply(3)]);
  const say = (text: string, after = botPlace(held, null)) => pressed(text, null, { place: "thread:14", state: "taken", after });
  expect(words(botShown([say("다시")], "thread:14", held))).toEqual(["다시"]);
  expect(botShown([say("다시")], "thread:14", page([mine(2, "다시"), reply(3), mine(4, "다시")]))).toEqual([]);
  expect(botShown([say("다시")], "thread:14", page([mine(2, "다시"), reply(3)], { queued: [{ id: 4, text: "다시" }] }))).toEqual([]);
  expect(botShown([say("긴 말의 처음과 끝")], "thread:14", page([mine(4, "긴 말의", { truncated: true })]))).toEqual([]);
  // Another waiting line was cut, not this one: it only starts the same.
  expect(words(botShown([say("그래 그렇게 해")], "thread:14", page([], { queued: [{ id: 6, text: "아주 긴 말…" }, { id: 7, text: "그래" }], queued_cut: 1 })))).toEqual(["그래 그렇게 해"]);
  expect(botShown([say("아주 긴 말의 끝")], "thread:14", page([], { queued: [{ id: 6, text: "아주 긴 말…" }], queued_cut: 1 }))).toEqual([]);
  // Another bot's or an automation's words are not mine.
  expect(words(botShown([say("다시")], "thread:14", page([mine(4, "다시", { author: { kind: "bot", id: "b", name: "b" } })])))).toEqual(["다시"]);
  // A new thread's first message heads it.
  expect(botShown([say("첫 글", { id: null, line: 0, at: null })], "thread:14", page([]))).toEqual([]);
});

it("keeps every message on its way, and only the newest of those taken and never shown", () => {
  let sent: SentMessage[] = [];
  for (let at = 0; at < 40; at += 1) sent = changed(withSent(sent, pressed(`${at}`)), next, { state: "taken" });
  const going = withSent(sent, pressed("간다"));
  expect(going.filter((one) => one.state === "taken")).toHaveLength(32);
  expect([going[0]!.text, going.at(-1)!.text]).toEqual(["8", "간다"]);
});

it("takes only a slash word for a command, not a path said first", () => {
  const words = ["/model opus", " /compact", "/mcp:tool x", "/Users/me/a.txt 봐 줘", "/tmp/x", "a /model"];
  expect(words.map((text) => isCommand(pressed(text)))).toEqual([true, true, true, false, false, false]);
});
