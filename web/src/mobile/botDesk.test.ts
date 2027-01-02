import { expect, it } from "vitest";
import { deskItemsOf, startFrom } from "./botDesk";
import type { PhoneBot } from "./protocol";

// docs/ui-behavior/voice-input.md, Talk mode: the phone's conversation draws the desktop's message, so a message the
// Mac says was spoken keeps its 🎤 there, and one an older Mac sends without the field reads as typed.
it("keeps a spoken message's mark from the Mac's page and reads one without it as typed", () => {
  const { items } = deskItemsOf([
    { kind: "user", id: 7, text: "말로 물었어", at_ms: 7, mentions: [], files: [], spoken: true },
    { kind: "user", id: 8, text: "쳐서 물었어", at_ms: 8, mentions: [], files: [] },
  ]);
  expect(items.map((item) => (item.kind === "user" ? item.spoken === true : null))).toEqual([true, false]);
});

// A page that moves (an older page read, an edge dropped) hands `DeskUserMessage` the same message for each item it
// still holds, so none of them is drawn again; an item the computer sends anew is a message of its own.
it("keeps each held message's shape across pages and makes one for an item sent anew", () => {
  const held = { kind: "user" as const, id: 7, text: "post 7", at_ms: 7, mentions: [], files: ["a.png"] };
  const before = deskItemsOf([held]).items[0];
  const after = deskItemsOf([{ ...held, id: 6, text: "post 6" }, held]).items;
  expect(after[1]).toBe(before);
  expect(deskItemsOf([{ ...held }]).items[0]).not.toBe(before);
  expect(deskItemsOf([{ ...held }]).items[0]).toEqual(before);
});

// A thread started from an answer a called bot left in the room, whose own thread is gone, quotes that bot (ADR 0071).
it("names the bot that wrote the reply a thread starts from", () => {
  const reply = { kind: "reply" as const, agent: "claude", at_ms: 1, state: "done" as const, mentions: [], missions: [] };
  const { items } = deskItemsOf([
    { ...reply, id: 1, text: "내 답" },
    { ...reply, id: 2, text: "부른 봇의 답", bot: "b1", automation_threads: [7] },
  ] as unknown as Parameters<typeof deskItemsOf>[0]);
  const names = (id: string) => (id === "b1" ? "마케팅" : "Hide");
  const author = (item: number) => startFrom(items, null, item, { id: "hide", name: "Hide" } as PhoneBot, names)?.author;
  expect(author(1)).toEqual({ kind: "bot", id: "hide", name: "Hide" });
  expect(author(2)).toEqual({ kind: "bot", id: "b1", name: "마케팅" });
});
