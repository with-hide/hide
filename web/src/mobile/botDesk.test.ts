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
