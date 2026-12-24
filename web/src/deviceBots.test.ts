import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";

import { headWords, mentionBots, mentionBotWords, messageTags } from "./botTalk";
import { checkWords } from "./checks";
import { deskSendRefusal } from "./deskBox";
import { cardWaitsFor, deviceBotFace, placedName, refusedWords, seatAway, waitsForAnswer, withDeviceBots, workUnheard } from "./deviceBots";
import { initializeInterfaceI18n } from "./i18n/instance";
import { askBotLine, deskAskLine } from "./ownAsks";
import type { DeskBot, DeskCheck, DeskDeviceBot, DeskItem, DeskThreadAsk, DeskThreadRow } from "./snapshot";
import { lineWords } from "./talkLines";

// A bot of another device (PRD bot-other-device 3, 5; Doop page `다른 기기 봇과 대화 (12-21)`), in the frames' words.

const t = initializeInterfaceI18n("ko").getFixedT(null, "translation") as TFunction<"translation">;

const own = (id: string, name: string, role?: string): DeskBot => ({ id, name, role, default: id === "hide", look: null, photo: null }) as DeskBot;
const HIDE = own("hide", "Hide");
const MK = own("mk", "마케팅", "영상, 공지, 블로그 글을 맡아요");
const at = (device_id: string, device: string, name: string, over: Partial<DeskDeviceBot> = {}): DeskDeviceBot => ({ id: `core:${device_id}:bot:b2`, device_id, device, name, look: { animal: "penguin", color: "teal" }, role: "밤마다 빌드하고 원인을 찾아요", ...over });
const BUILD = at("mini", "맥미니", "빌드");
const desk = (...device_bots: DeskDeviceBot[]) => ({ bots: [HIDE, MK], device_bots, bot_talk: true });
const room = { room: "hide" };
const list = (of: ReturnType<typeof mentionBots>) => of.map((one) => [one.bot.name, mentionBotWords(one, t, "ko")]);

const row = (over: Partial<DeskThreadRow> = {}): DeskThreadRow => ({ number: 152, bot: "hide", state: "working", mark: "going", mark_read: false, blocked: null, preview: { kind: "text", text: "시작했어요" }, summary: "시작했어요", lead: BUILD.id, participants: [{ bot: BUILD.id, role: "lead", state: "working" }], device_bots: [BUILD], rev: 1, ...over }) as DeskThreadRow;
const DROPPED = row({ device_bots: [{ ...BUILD, unreachable: "not_connected" }], reconnecting: { device_id: "mini", device: "맥미니" } });
const ask = (of: DeskThreadAsk["ask"], over: Partial<DeskThreadAsk> = {}): DeskThreadAsk => ({ id: "desk:152:9", thread: 152, bot: "hide", title: "1.6 빌드 다시 돌리기", since_unix_ms: 1, ask: of, asker: BUILD.id, device_bot: BUILD, menu: { replies: 0, unread: false, running: 0 }, ...over });
const say = (one: DeskThreadRow, asked: DeskThreadAsk | null = null) => lineWords(one, { ask: asked, resting: null, live: null, agent: "Claude Code", jobs: {}, talk: { names: (id) => (id === BUILD.id ? placedName(BUILD, t) : "Hide"), language: "ko" } }, t);

describe("another device's bots in the @ menu", () => {
  it("lists them in the one group with this computer's, the device before the role, found by name, role or device", () => {
    expect(list(mentionBots(desk(BUILD), room, ""))).toEqual([["마케팅", "영상, 공지, 블로그 글을 맡아요"], ["빌드", "맥미니 · 밤마다 빌드하고 원인을 찾아요"]]);
    for (const query of ["빌드", "원인을", "맥미니"]) expect(mentionBots(desk(BUILD), room, query).map((one) => one.bot.id), query).toEqual([BUILD.id]);
    // One bot of its own and one of another device are two bots to choose between.
    expect(mentionBots({ bots: [HIDE], device_bots: [BUILD], bot_talk: true }, room, "")).toHaveLength(1);
  });

  it("stands the bot called last first whichever computer it is on, and one that cannot be called dimmed and last with why", () => {
    const called = [{ ...row(), last_at_unix_ms: 9 }];
    expect(mentionBots(desk(BUILD), room, "", called).map((one) => one.bot.name)).toEqual(["빌드", "마케팅"]);
    const away = mentionBots(desk({ ...BUILD, unreachable: "not_connected" }), room, "", called);
    expect(list(away)).toEqual([["마케팅", "영상, 공지, 블로그 글을 맡아요"], ["빌드", "맥미니가 연결되면 부를 수 있어요"]]);
    expect(away.map((one) => one.dimmed)).toEqual([null, "not_connected"]);
    expect(list(mentionBots(desk({ ...BUILD, unreachable: "not_permitted" }), room, "맥미니"))).toEqual([["빌드", "맥미니를 여는 허락이 필요해요"]]);
    expect(list(mentionBots(desk({ ...BUILD, unreachable: "update_needed" }), room, "맥미니"))).toEqual([["빌드", "맥미니의 Hide를 업데이트하면 부를 수 있어요"]]);
    expect(mentionBots(desk({ ...BUILD, unreachable: "gone" }), room, "").map((one) => one.bot.name), "one its device keeps no more").toEqual(["마케팅"]);
  });

  // mission-175 d2: a message to a bot that takes part waits in the core for its device, so only one that does not is dimmed.
  it("keeps a bot that takes part to pick while its device is away, saying the message waits, and dims it where it may not be opened", () => {
    const guest = (over: Partial<DeskDeviceBot>) => ({ row: row({ lead: undefined, participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: BUILD.id, role: "guest", state: "done" }], device_bots: [{ ...BUILD, role: undefined, ...over }] }) });
    const away = { unreachable: "not_connected" as const };
    const studio = at("studio", "맥스튜디오", "배포", away);
    const found = mentionBots(desk({ ...BUILD, ...away }, studio), guest(away), "");
    expect(found.map((one) => [one.bot.name, one.dimmed])).toEqual([["Hide", null], ["빌드", null], ["마케팅", "full"], ["배포", "not_connected"]]);
    expect(mentionBotWords(found[1]!, t, "ko")).toBe("맥미니가 연결되면 전할게요");
    expect(mentionBots(desk({ ...BUILD, ...away }), { row: row() }, "빌").map((one) => one.dimmed), "its lead").toEqual([null]);
    const barred = { unreachable: "not_permitted" as const };
    // The core's list for the menu leaves out a device that may not be opened or runs too old a Hide (`desk_device_bots`); the thread's row alone says so.
    expect(list(mentionBots(desk(), guest(barred), "빌"))).toEqual([["빌드", "맥미니를 여는 허락이 필요해요"]]);
    expect(mentionBots(desk(), guest(barred), "").map((one) => [one.bot.name, one.dimmed])).toEqual([["Hide", null], ["마케팅", "full"], ["빌드", "not_permitted"]]);
    expect(list(mentionBots(desk(), guest({ unreachable: "update_needed" }), "빌"))).toEqual([["빌드", "맥미니의 Hide를 업데이트하면 부를 수 있어요"]]);
    expect(list(mentionBots(desk(BUILD), guest({}), "원인을")), "its role, which its thread's row does not carry").toEqual([["빌드", "맥미니 · 밤마다 빌드하고 원인을 찾아요"]]);
    const left = { row: { ...guest(barred).row, participants: undefined } };
    expect(mentionBots(desk(), left, "빌"), "one that left the thread").toEqual([]);
  });

  it("tells two bots of one name apart by their devices and their ids", () => {
    const other = at("studio", "맥스튜디오", "빌드");
    expect(mentionBots(desk(BUILD, other), room, "빌드").map((one) => [one.bot.id, one.bot.device])).toEqual([[BUILD.id, "맥미니"], [other.id, "맥스튜디오"]]);
  });

  it("lists this computer's bots alone from a core that names no other device's", () => {
    expect(mentionBots({ bots: [HIDE, MK], bot_talk: true }, room, "").map((one) => one.bot.name)).toEqual(["마케팅"]);
  });
});

describe("another device's bot in a thread", () => {
  it("wears its look, and Hide's icon for a default bot there, and is found by id after it left", () => {
    expect(deviceBotFace(BUILD)).toMatchObject({ name: "빌드", device: "맥미니", default: false });
    expect(deviceBotFace({ ...BUILD, look: undefined }).default).toBe(true);
    expect(withDeviceBots([{ ...HIDE }], undefined, [{ ...BUILD, unreachable: "gone" }]).map((bot) => bot.id)).toEqual(["hide", BUILD.id]);
  });

  it("is named with its device at the head and in a list, and its own answers carry no `@로 부름`", () => {
    const names = (id: string) => (id === BUILD.id ? placedName(BUILD, t) : "Hide");
    expect(headWords(row(), names, t, "ko")).toBe("맥미니의 빌드");
    const guest = row({ lead: undefined, participants: [{ bot: "hide", role: "lead", state: "done" }, { bot: BUILD.id, role: "guest", state: "done" }] });
    expect(headWords(guest, names, t, "ko")).toBe("맥미니의 빌드도 함께해요");
    expect(say(row({ state: "done", mark: "done" })).text).toBe("맥미니의 빌드 · 시작했어요");
    const reply = { kind: "reply", id: 2, bot: BUILD.id } as DeskItem;
    expect(messageTags([reply], row()).size, "the core names the lead on its own replies too").toBe(0);
    expect(messageTags([reply], guest).get(2)).toEqual({ kind: "called" });
  });

  it("says on its line what waits on me in the frames' words, and the reconnecting device before them", () => {
    const card = ask({ kind: "approval", card: "command" });
    expect(say(row({ state: "asking" }), card)).toEqual({ tone: "ask", text: "맥미니에서 할 일을 허락해 주세요", turn: null });
    expect(say(row({ state: "asking" }), ask({ kind: "bot", line: "core words" }, { lost: { at_unix_ms: 1 } }))).toEqual({ tone: "ask", text: "하던 일이 멈췄어요 · 다시 시킬까요?", turn: null });
    const lost = (over: object) => ({ kind: "ask", id: 9, question: "", choices: [], session: null, at_ms: 1, answer: null, lost: { at_unix_ms: 1 }, ...over }) as DeskItem;
    expect([lost({}), lost({ bot: "mk" }), lost({ bot: BUILD.id }), lost({ replaced: true })].map((item) => waitsForAnswer([item], row())), "a line here waits for its own bots' alone").toEqual([true, true, false, false]);
    const check = { id: "desk:4:9", thread: 4, title: "빌드", since_unix_ms: 1, what: { kind: "question", question: "core words", choices: ["Go on", "Stop"], item: 9, writes: false }, lost: { at_unix_ms: 1 } } as unknown as DeskCheck;
    expect(checkWords(check, t, "ko").line, "of this computer's own bot").toBe("하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?");
    expect(checkWords({ ...check, device_bot: BUILD }, t, "ko").line).toBe("빌드가 하던 일이 중간에 멈췄어요. 어디까지 했는지 보고 이어서 하라고 할까요?");
    expect(say(row({ state: "asking" }), ask({ kind: "bot", line: "지워도 돼요?" })).text).toBe("맥미니의 빌드가 @나: 지워도 돼요?");
    const waits = { tone: "quiet", text: "맥미니와 다시 연결하는 중", turn: null };
    expect(say(DROPPED)).toEqual(waits);
    expect(say({ ...DROPPED, state: "asking" }, card), "its card takes no answer meanwhile").toEqual(waits);
  });

  it("keeps what this computer's own bot asks while only its guest's device is away", () => {
    const guest = { ...DROPPED, state: "asking" as const, lead: undefined, participants: [{ bot: "hide", role: "lead" as const, state: "asking" as const }, { bot: BUILD.id, role: "guest" as const, state: "working" as const }] };
    const mine = ask({ kind: "question", line: "이대로 낼까요?" }, { asker: undefined, device_bot: undefined });
    expect(say(guest, mine)).toMatchObject({ tone: "ask", text: "Hide가 @나: 이대로 낼까요?" });
    expect(say({ ...guest, state: "done" }).text).toBe("맥미니와 다시 연결하는 중");
  });

  it("tells the seat and the cards of the device that is away from every other's", () => {
    const bots = withDeviceBots([{ ...HIDE }], DROPPED.device_bots, [at("studio", "맥스튜디오", "배포")]);
    expect([seatAway(DROPPED, BUILD.id), seatAway(DROPPED, "hide"), seatAway(row(), BUILD.id)]).toEqual(["맥미니", null, null]);
    expect([cardWaitsFor(BUILD.id, bots, DROPPED), cardWaitsFor("core:studio:bot:b2", bots, DROPPED), cardWaitsFor(undefined, bots, DROPPED), cardWaitsFor(BUILD.id, bots, row())]).toEqual(["맥미니", null, null, null]);
  });
});

it("drops the working line only while nothing but the away device works", () => {
  const joined = (state: "working" | "done") => ({ ...DROPPED, participants: [{ bot: BUILD.id, role: "lead" as const, state: "working" as const }, { bot: "hide", role: "guest" as const, state }] });
  expect([workUnheard(DROPPED), workUnheard(joined("done")), workUnheard(joined("working")), workUnheard(row())]).toEqual([true, true, false, false]);
  // A message left for a guest waits with its device; the bot that leads the thread, this computer's own, does nothing meanwhile.
  const led = (state: "done" | "waiting" | "thinking") => ({ ...DROPPED, lead: undefined, state: "waiting" as const, participants: [{ bot: "hide", role: "lead" as const, state }, { bot: BUILD.id, role: "guest" as const, state: "waiting" as const }] });
  expect([workUnheard(led("done")), workUnheard(led("waiting")), workUnheard(led("thinking"))]).toEqual([true, false, false]);
  expect(say(led("done"))).toEqual({ tone: "quiet", text: "맥미니와 다시 연결하는 중", turn: null });
  expect(say(led("thinking")).turn).not.toBeNull();
});

describe("why a bot of another device was not reached", () => {
  it("says each of the core's codes in plain words with the bot and its device, and an unknown one without a guess", () => {
    const words = (code: string | null) => refusedWords(code, BUILD, t, "ko");
    expect(["desk_bot_unknown", "desk_off", "agent_not_ready", "machine_not_permitted", "update_needed"].map(words)).toEqual([
      "맥미니에 빌드가 이제 없어 전하지 못했어요",
      "맥미니에서 Hide Bot이 꺼져 있어 빌드에게 전하지 못했어요",
      "맥미니에서 빌드의 에이전트가 준비되지 않아 전하지 못했어요",
      "맥미니를 여는 허락이 없어 빌드에게 전하지 못했어요",
      "맥미니의 Hide가 옛 버전이라 빌드에게 전하지 못했어요 · 업데이트하면 부를 수 있어요",
    ]);
    expect([words("a_later_code"), words("toString"), words(null)]).toEqual(Array(3).fill("맥미니의 빌드에게 전하지 못했어요"));
  });

  it("words a send the core refuses before it leaves", () => {
    expect(["machine_unavailable", "machine_not_permitted", "update_needed"].map((code) => deskSendRefusal(code, null, t))).toEqual(["그 봇의 기기가 연결되면 부를 수 있어요", "그 봇의 기기를 여는 허락이 필요해요", "그 기기의 Hide를 업데이트하면 부를 수 있어요"]);
  });
});

it("names the bot and its device once in a one-line list of what waits on me", () => {
  expect(askBotLine(ask({ kind: "approval", card: "command" }), null, t)).toBe("빌드 · 맥미니에서 할 일을 허락해 주세요");
  expect(askBotLine(ask({ kind: "bot", line: "지워도 돼요?" }), null, t)).toBe("맥미니의 빌드 · 지워도 돼요?");
  expect(deskAskLine({ ask: { kind: "approval", card: "command" } }, t), "this computer's own").toBe("명령 실행을 허락해 주세요");
});
