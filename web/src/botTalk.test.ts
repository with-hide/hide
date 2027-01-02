import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";

import { askBot, cardBot, asksIn, askThread, boxWords, headFaceBot, headWords, lineFaceBot, mentionBots, messageTags, takesWords, talkLineWords, talkStarter, type TalkRow } from "./botTalk";
import { deskSendRefusal } from "./deskBox";
import { outgoing, pickMention } from "./deskComposer";
import { initializeInterfaceI18n } from "./i18n/instance";
import { botRefusalText } from "./mobile/BotBox";
import type { DeskBot, DeskItem, DeskThreadRow } from "./snapshot";

const t = initializeInterfaceI18n("ko").getFixedT(null, "translation") as TFunction<"translation">;

const bot = (id: string, name: string, role?: string): DeskBot => ({ id, name, role, default: id === "hide", look: null, look_picked: false, photo: null, agent: "claude", model: null, effort: null, selection: { agent: "claude", model: null, effort: null }, project: null, words: role ?? "", memory: true, threads: 0, running: 0 }) as DeskBot;
const BOTS = [bot("hide", "Hide"), bot("mk", "마케팅", "영상, 공지, 블로그 글을 맡아요."), bot("dev", "개발", "코드, PR, 출시 점검을 맡아요."), bot("ops", "운영")];
const DESK = { bots: BOTS, bot_talk: true, thread_bots: 5 };
/** A core from before more than two bots in a thread, which does not say how many it takes. */
const OLDER = { bots: BOTS, bot_talk: true };
const NAMES = (id: string) => BOTS.find((one) => one.id === id)?.name ?? "Hide";

const row = (part: Partial<DeskThreadRow>): TalkRow & Pick<DeskThreadRow, "state"> => ({ bot: "hide", state: "done", ...part }) as TalkRow & Pick<DeskThreadRow, "state">;
const ALONE = row({});
const LED = row({ lead: "mk", participants: [{ bot: "mk", role: "lead", state: "done" }] });
const CALLED = row({ lead: "mk", participants: [{ bot: "mk", role: "lead", state: "done" }, { bot: "hide", role: "caller", state: "done" }], talk: { used: 3, total: 6, expect: "공지 문구 한 줄", ended: 30, starter: "hide" } });
const GUEST = row({ participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: "mk", role: "guest", state: "working" }] });

/** Hide answers for 마케팅 and 개발, as picture 3 of mission-194 has it. */
const SHARED = row({ in_room: {}, participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: "mk", role: "guest", state: "done" }, { bot: "dev", role: "guest", state: "working" }], talk: { used: 2, total: 6, starter: "hide" } });

describe("the @ menu's bots (PRD bot-to-bot-talk 3)", () => {
  it("offers every other bot in a room, by name or role, and none from a core that takes no bot's @", () => {
    expect(mentionBots(DESK, { room: "hide" }, "").map((one) => one.bot.name)).toEqual(["마케팅", "개발", "운영"]);
    expect(mentionBots(DESK, { room: "hide" }, "PR").map((one) => one.bot.name)).toEqual(["개발"]);
    expect(mentionBots({ bots: BOTS }, { room: "hide" }, "")).toEqual([]);
  });

  it("in a thread offers the bot taking its messages first and dims one more once it holds all it takes", () => {
    expect(mentionBots(DESK, { row: ALONE }, "").map((one) => [one.bot.id, one.dimmed])).toEqual([["hide", null], ["mk", null], ["dev", null], ["ops", null]]);
    expect(mentionBots(DESK, { row: LED }, "").map((one) => [one.bot.id, one.dimmed])).toEqual([["mk", null], ["hide", null], ["dev", null], ["ops", null]]);
    expect(mentionBots(DESK, { row: GUEST }, "").map((one) => [one.bot.id, one.dimmed])).toEqual([["hide", null], ["mk", null], ["dev", null], ["ops", null]]);
    expect(mentionBots(OLDER, { row: GUEST }, "").map((one) => [one.bot.id, one.dimmed]), "a core that takes two").toEqual([["hide", null], ["mk", null], ["dev", "full"], ["ops", "full"]]);
    expect(mentionBots(DESK, { row: LED }, "마케").map((one) => one.bot.id)).toEqual(["mk"]);
  });

  it("counts the bots the message names already, in a thread and in a room, where the room's own bot leads them", () => {
    const more = { ...DESK, bots: [...BOTS, bot("pr", "홍보"), bot("qa", "검수")] };
    const dimmed = (place: Parameters<typeof mentionBots>[1], named: string[], desk: Parameters<typeof mentionBots>[0] = more) => mentionBots(desk, place, "", [], named).filter((one) => one.dimmed).map((one) => [one.bot.id, one.dimmed]);
    expect(dimmed({ room: "hide" }, ["mk", "dev", "ops"])).toEqual([]);
    expect(dimmed({ room: "hide" }, ["mk", "dev", "ops", "pr"])).toEqual([["qa", "most"]]);
    expect(dimmed({ row: GUEST }, ["dev", "ops", "pr"])).toEqual([["qa", "full"]]);
    expect(takesWords(OLDER, { row: GUEST }, ["dev"], NAMES, t, "ko"), "a third bot from a core that takes two").toBe("이 스레드엔 봇이 이미 둘이에요 · 방에서 부르면 새 스레드로 열려요");
    expect(dimmed({ room: "hide" }, ["mk"], OLDER), "a core that takes one in a room").toEqual([["dev", "most"], ["ops", "most"]]);
  });

  it("stands the bot called last first, one never called after them, and the bots taking part before both", () => {
    const at = (last_at_unix_ms: number, part: Partial<DeskThreadRow>) => ({ ...row(part), last_at_unix_ms });
    const rows = [
      at(10, { lead: "dev", participants: [{ bot: "dev", role: "lead", state: "done" }, { bot: "hide", role: "caller", state: "done" }] }),
      at(20, { participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: "ops", role: "guest", state: "done" }] }),
      // A thread of the bot's own room is no call of it.
      at(30, { bot: "mk" }),
    ];
    const ids = (place: Parameters<typeof mentionBots>[1]) => mentionBots(DESK, place, "", rows).map((one) => one.bot.id);
    expect(ids({ room: "hide" })).toEqual(["ops", "dev", "mk"]);
    expect(ids({ row: GUEST }), "the guest, though others were called later").toEqual(["hide", "mk", "ops", "dev"]);
  });

  it("offers no bot while Hide has one bot alone, in a room or a thread", () => {
    const alone = { bots: [bot("hide", "Hide")], bot_talk: true };
    expect(mentionBots(alone, { room: "hide" }, "")).toEqual([]);
    expect(mentionBots(alone, { row: ALONE }, "")).toEqual([]);
  });

  it("sends `@lead @guest` written in a thread to both, each once", () => {
    const [lead, guest] = mentionBots(DESK, { row: LED }, "");
    const first = pickMention({ text: "@", mentions: [] }, { start: 0, query: "" }, { kind: "bot", id: lead!.bot.id, name: lead!.bot.name });
    const second = pickMention({ ...first.draft, text: `${first.draft.text}@` }, { start: first.draft.text.length, query: "" }, { kind: "bot", id: guest!.bot.id, name: guest!.bot.name });
    const sent = outgoing({ ...second.draft, text: `${second.draft.text}둘 다 한 줄씩 줘` });
    expect(sent).toEqual({ text: "@마케팅 @Hide 둘 다 한 줄씩 줘", mentions: [], to: ["mk", "hide"] });
  });

  it("sends a picked bot by id in `to`, its @name staying in the words, and a deleted chip sends none", () => {
    const picked = pickMention({ text: "@마", mentions: [] }, { start: 0, query: "마" }, { kind: "bot", id: "mk", name: "마케팅" });
    expect(picked.draft.text).toBe("@마케팅 ");
    const sent = outgoing({ ...picked.draft, text: `${picked.draft.text}이걸로 공지 써 줘` });
    expect(sent).toEqual({ text: "@마케팅 이걸로 공지 써 줘", mentions: [], to: ["mk"] });
    expect(outgoing({ ...picked.draft, text: "공지 써 줘" }).to).toEqual([]);
  });
});

describe("a thread's bots as it is drawn", () => {
  it("wears its lead's face where listed, and the bot taking its messages at its head while more than its room bot takes part", () => {
    expect([lineFaceBot(ALONE), lineFaceBot(LED), lineFaceBot(GUEST)]).toEqual([null, "mk", null]);
    expect(lineFaceBot(SHARED), "the room's own bot, answering for those called").toBe("hide");
    expect([headFaceBot(ALONE), headFaceBot(LED), headFaceBot(GUEST)]).toEqual([null, "mk", "hide"]);
  });

  it("says in its box who a message with no @ goes to, and at its head who answers, called or joined", () => {
    expect(boxWords(ALONE, NAMES, t)).toBeNull();
    expect(boxWords(LED, NAMES, t)).toBe("마케팅에게 이어서 말하기");
    expect(boxWords(GUEST, NAMES, t)).toBe("Hide에게 말하기 · @로 마케팅에게");
    expect(boxWords(CALLED, NAMES, t)).toBe("끼어들기 · 마케팅에게 말하기");
    expect(boxWords({ ...CALLED, talk: { used: 6, total: 6, out: true, more: true } }, NAMES, t)).toBe("직접 답하기 · 두 봇이 함께 읽어요");
    expect([headWords(LED, NAMES, t, "ko"), headWords(CALLED, NAMES, t, "ko"), headWords(GUEST, NAMES, t, "ko")]).toEqual(["마케팅이 답해요", "Hide가 불렀어요", "마케팅도 함께해요"]);
    const rested = { ...SHARED, talk: undefined };
    expect([boxWords(rested, NAMES, t), headWords(SHARED, NAMES, t, "ko")]).toEqual(["Hide에게 말하기 · @로 마케팅, 개발에게", "마케팅, 개발도 함께해요"]);
    expect(boxWords({ ...SHARED, talk: { used: 6, total: 6, out: true, more: true } }, NAMES, t)).toBe("직접 답하기 · 봇들이 함께 읽어요");
  });

  it("says who takes a message before it goes: the one bot it names, or the lead that hands it out (mission-194, M7)", () => {
    const says = (place: Parameters<typeof takesWords>[1], named: string[], desk: Parameters<typeof takesWords>[0] = DESK) => takesWords(desk, place, named, NAMES, t, "ko");
    const room = { room: "hide" };
    expect(says(room, [])).toBeNull();
    expect(says(room, ["ops"])).toBe("운영이 받아요");
    expect(says(room, ["mk", "dev"])).toBe("Hide가 받아서 둘에게 나눠 줘요");
    expect(says(room, ["mk", "dev", "ops"])).toBe("Hide가 받아서 셋에게 나눠 줘요");
    expect(says({ row: LED }, ["dev", "ops"])).toBe("마케팅이 받아서 둘에게 나눠 줘요");
    expect(says({ row: GUEST }, ["hide", "mk"]), "the lead named with one other").toBe("Hide가 받아서 마케팅에게 나눠 줘요");
    expect(says(room, ["mk", "dev", "ops", "pr", "qa"]), "what the core would refuse").toBe("한 스레드에 들어갈 수 있는 봇보다 많아요");
  });

  it("tags a bot's call with its place, the conclusion, the message whose call the count held and a guest's answer", () => {
    const call = (id: number, by: string, to: string, n: number): DeskItem => ({ kind: "user", id, text: `@${NAMES(to)} 봐 줘`, at_ms: id, mentions: [], author: { kind: "bot", id: by, name: NAMES(by) }, call: { to, n } });
    const reply = (id: number, by?: string): DeskItem => ({ kind: "reply", id, agent: "claude", text: "네", at_ms: id, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...(by ? { bot: by } : {}) });
    const tags = messageTags([call(10, "hide", "mk", 1), reply(11), call(12, "mk", "hide", 2), reply(30)], CALLED);
    expect(Object.fromEntries(tags)).toEqual({ 10: { kind: "woke", n: 1 }, 12: { kind: "woke", n: 2 }, 30: { kind: "end" } });
    const out = row({ ...CALLED, talk: { used: 6, total: 6, out: true, more: true, held: 42 } });
    const held: DeskItem = { kind: "user", id: 42, text: "오늘 되는지는 제가 알 수 없어요.", at_ms: 42, mentions: [], author: { kind: "bot", id: "dev", name: "개발" } };
    expect(Object.fromEntries(messageTags([call(40, "hide", "dev", 6), reply(41), held], out))).toEqual({ 40: { kind: "woke", n: 6 }, 42: { kind: "out" } });
    const mine: DeskItem = { kind: "user", id: 50, text: "릴리스 노트에도 넣어 줘", at_ms: 50, mentions: [] };
    // Which bots my message named is not read from its words: the lead's reply to it carries no tag.
    expect(Object.fromEntries(messageTags([reply(49, "mk"), mine, reply(51)], GUEST))).toEqual({ 49: { kind: "called" } });
    expect(messageTags([reply(1)], ALONE).size).toBe(0);
  });

  it("names the core's starter on a used-up talk's question, the lead from a core before it", () => {
    expect(talkStarter(CALLED)).toBe("hide");
    expect(talkStarter({ ...CALLED, talk: { used: 6, total: 6 } })).toBe("mk");
    expect([cardBot({}, "hide"), cardBot({ bot: "mk" }, "hide"), cardBot({}, undefined)], "the bot the card names asks, whoever started the talk").toEqual(["hide", "mk", undefined]);
  });

  it("says on its line how the talk ended, that the count ran out, and leads other words with its lead bot", () => {
    const quiet = { tone: "quiet" as const, text: "초안 두 가지가 왔어요", turn: null };
    expect(talkLineWords(ALONE, quiet, NAMES, t, "ko")).toBe(quiet);
    expect(talkLineWords(LED, quiet, NAMES, t, "ko").text).toBe("마케팅 · 초안 두 가지가 왔어요");
    expect(talkLineWords(CALLED, quiet, NAMES, t, "ko").text).toBe("Hide ↔ 마케팅 · 3번 주고받고 결론");
    expect(talkLineWords({ ...CALLED, talk: { used: 6, total: 6, out: true } }, quiet, NAMES, t, "ko")).toEqual({ tone: "ask", text: "6번 주고받고 결론이 안 났어요 · 정해 주세요", turn: null });
    expect(talkLineWords(GUEST, quiet, NAMES, t, "ko").text).toBe("Hide · 마케팅이 함께하는 중");
    expect(talkLineWords(SHARED, quiet, NAMES, t, "ko").text, "those still at work").toBe("Hide · 개발이 함께하는 중");
    expect(talkLineWords(SHARED, quiet, NAMES, t, "ko", null, true).text, "in Hide's own message").toBe("개발이 함께하는 중");
    expect(talkLineWords({ ...SHARED, talk: { used: 2, total: 6, ended: 30 } }, quiet, NAMES, t, "ko").text).toBe("마케팅, 개발과 함께함");
    const turn = { tone: "quiet" as const, text: null, turn: { phase: "thinking", since: 1 } as never };
    expect(talkLineWords(SHARED, turn, NAMES, t, "ko").text, "a turn that is theirs").toBe("Hide · 개발이 함께하는 중");
    const own = { ...SHARED, participants: [{ bot: "hide", role: "lead" as const, state: "thinking" as const }, ...SHARED.participants!.slice(1)] };
    expect(talkLineWords(own, turn, NAMES, t, "ko"), "the lead's own turn").toBe(turn);
    expect(talkLineWords(LED, { tone: "ask", text: "윈도우 서명 인증서를 갱신할까요?", turn: null }, NAMES, t, "ko").text).toBe("마케팅이 @나: 윈도우 서명 인증서를 갱신할까요?");
  });
});

describe("a question another bot asks in 내 차례 (PRD bot-to-bot-talk 5)", () => {
  it("stands in the thread its guest takes part in and wears its asker's face, else as before", () => {
    const guest = { thread: 160, in_thread: 147, bot: "hide", asker: "mk" };
    expect([askThread(guest), asksIn(guest, 147), asksIn(guest, 160), askBot(guest)]).toEqual([147, true, false, "mk"]);
    const own = { thread: 147, bot: "hide" };
    expect([askThread(own), asksIn(own, 147), askBot(own)]).toEqual([147, true, "hide"]);
  });
});


describe("what a refused call says", () => {
  it("names why a bot was not called, not a failed send", () => {
    expect(deskSendRefusal("desk_thread_bots_full", null, t)).toBe("한 스레드에 들어갈 수 있는 봇보다 많아요");
    expect(deskSendRefusal("desk_thread_two_bots", null, t), "from a core that takes two").toBe("이 스레드엔 봇이 이미 둘이에요 · 방에서 부르면 새 스레드로 열려요");
    expect(deskSendRefusal("desk_talk_not_out", null, t)).toBe("이 대화는 아직 주고받을 횟수가 남았어요");
  });

  // An answer pressed right after a restart was said to be a refused attachment. The phone's box words it here too.
  it.each([deskSendRefusal, botRefusalText])("says a refusal that is no file's as itself, never as an attachment's", (words) => {
    expect(words("agent_not_ready", null, t)).toBe("에이전트가 아직 준비되지 않아 보내지 못했어요");
    expect(words("a_code_a_later_core_sends", null, t)).toBe("보내지 못했어요 · 다시 보내 주세요");
    expect(words("desk_full", null, t)).toBe(t("panes.attachment.deskFull"));
    expect(words("attachments", null, t)).toBe("첨부가 거절됐어요.");
  });

  it("says on the phone that files the computer lost go up again", () => {
    expect(botRefusalText("attachment_lost", null, t)).toBe("파일을 다시 올리는 중이에요. 다 올라가면 다시 보내세요.");
  });
});
