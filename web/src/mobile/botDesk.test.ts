import { expect, it } from "vitest";
import { deskItemsOf } from "./botDesk";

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
