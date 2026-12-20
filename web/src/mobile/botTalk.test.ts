import { describe, expect, it } from "vitest";

import { chatTalkOf } from "../components/desk/bot-talk";
import { deskItemsOf, deskRowOf, firstPostOf, newerRow } from "./botDesk";
import { pickedBots, sendCall } from "./botThreads";
import { botAsksOf } from "./gather";
import type { PhoneBot, PhoneBotAsk, PhoneItem, PhoneThreadPage, PhoneThreadRow } from "./protocol";

const ROW = { number: 147, bot: "hide", at_unix_ms: 1, last_at_unix_ms: 2, moved_at_unix_ms: 2, agent: "claude", title: "공지 문구 맞추기", files: 0, line: null, replies: 4, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 3 } as unknown as PhoneThreadRow;
const BOTS = [{ id: "hide", default: true, name: "Hide", look: null, photo: null }, { id: "mk", default: false, name: "마케팅", look: null, photo: null }];

describe("bots talking to bots on the phone (PRD bot-to-bot-talk 3)", () => {
  it("draws a thread from a Mac before it as today, with no talk, and one from a new Mac with its bots, calls and guest replies", () => {
    expect(chatTalkOf(deskRowOf(ROW), [], BOTS, "Hide", null)).toBeNull();
    const talked = { ...ROW, lead: "mk", participants: [{ bot: "mk", role: "lead", state: "done" }, { bot: "hide", role: "caller", state: "done" }], talk: { used: 3, total: 6, ended: 7 } } as PhoneThreadRow;
    const items = deskItemsOf([
      { kind: "user", id: 5, text: "@마케팅 한 줄로", at_ms: 5, mentions: [], files: [], author: { kind: "bot", id: "hide", name: "Hide" }, call: { to: "mk", n: 1 } },
      { kind: "reply", id: 7, agent: "claude", text: "확정했어요.", at_ms: 7, state: "done", sessions: [], missions: [], bot: "mk" },
    ] as PhoneItem[]).items;
    const talk = chatTalkOf(deskRowOf(talked), items, BOTS, "Hide", null);
    expect(talk?.seat).toBe("mk");
    expect(Object.fromEntries(talk!.tags)).toEqual({ 5: { kind: "woke", n: 1 }, 7: { kind: "end" } });
    expect(talk?.back).toEqual({ item: 7, to: "hide", used: 3, total: 6 });
  });

  it("sends by id only the bots whose @name the words still hold", () => {
    const picks = [{ kind: "bot" as const, id: "mk", name: "마케팅" }, { kind: "bot" as const, id: "dev", name: "개발" }];
    expect(pickedBots(picks, "@마케팅이 줄여 줘")).toEqual(["mk"]);
    expect(pickedBots(picks, "그냥 줄여 줘")).toEqual([]);
    expect(pickedBots(undefined, "@마케팅")).toEqual([]);
    // In the words' order, and a longer name is not read as a shorter one.
    expect(pickedBots([...picks, { kind: "bot", id: "h2", name: "Hide2" }, { kind: "bot", id: "hide", name: "Hide" }], "@개발 @Hide2 봐 줘")).toEqual(["dev", "h2"]);
  });
});

describe("a guest's coming and going on the phone", () => {
  it("draws it by the bot the computer names, and passes by one from a computer that names none", () => {
    const { items } = deskItemsOf([
      { kind: "notice", id: 5, notice: "guest_joined", agent: null, detail: "mk" },
      { kind: "notice", id: 6, notice: "guest_left", agent: null },
    ] as PhoneItem[]);
    expect(items).toEqual([{ kind: "notice", id: 5, notice: "guest_joined", agent: null, detail: "mk" }]);
  });
});


describe("a guest's question in the phone's 내 차례", () => {
  it("wears the guest's face and opens in the room its thread stands in", () => {
    const bots = [{ id: "hide", name: "Hide", default: true, look: null }, { id: "mk", name: "마케팅", default: false, look: null }] as unknown as PhoneBot[];
    const ask = { id: "desk:160:4", thread: 160, in_thread: 147, bot: "hide", asker: "mk", title: "공지", since_unix_ms: 1, ask: { kind: "bot", line: "?" } } as PhoneBotAsk;
    const [row] = botAsksOf(bots, [ask], [160]);
    expect(row).toMatchObject({ bot: { id: "mk" }, room: "hide" });
  });
});

describe("a send from the phone's box that called a bot", () => {
  it("opens a new thread from the room as the desktop does, and goes to the thread as is", () => {
    expect(sendCall({ kind: "talk", bot: "hide" }, "@마케팅 써 줘", "k1", [], null, false, ["mk"])).toEqual({ send: { bot: "hide", start: "new", text: "@마케팅 써 줘", intent: "k1", to: ["mk"] } });
    expect(sendCall({ kind: "talk", bot: "hide" }, "써 줘", "k1", [])).toEqual({ send: { bot: "hide", source: "conversation", text: "써 줘", intent: "k1" } });
    expect(sendCall({ kind: "reply", thread: 147 }, "@개발 봐 줘", null, [], null, false, ["dev"])).toEqual({ send: { thread: 147, text: "@개발 봐 줘", to: ["dev"] } });
  });
});


describe("which copy of a thread's row the phone draws", () => {
  it("takes the frame's, which follows the row live, unless the page's was read at a later revision", () => {
    const frame = { ...ROW, rev: 4 };
    const page = { ...ROW, rev: 5, talk: { used: 2, total: 2, out: true, more: true } } as PhoneThreadRow;
    expect(newerRow(frame, page)).toBe(page);
    expect(newerRow({ ...ROW, rev: 6 }, page)?.rev).toBe(6);
    const live = { ...ROW, rev: 5, state: "thinking" } as PhoneThreadRow;
    expect(newerRow(live, page)).toBe(live);
    expect(newerRow(null, page)).toBe(page);
  });

  it("heads a thread a bot's call opened with that call, and any other bot's opening stays in its quote", () => {
    const head = { item: 1, text: "@개발 점검해 줘", mentions: [], files: [], at_unix_ms: 1, author: { kind: "bot" as const, id: "hide", name: "Hide" } };
    const page = (row: PhoneThreadRow) => ({ row, head, items: [], more: false, queued: [] }) as unknown as PhoneThreadPage;
    expect(firstPostOf(page({ ...ROW, talk: { used: 1, total: 6 } } as PhoneThreadRow), false, false)?.author).toEqual(head.author);
    expect(firstPostOf(page(ROW), false, false)).toBeNull();
  });
});
