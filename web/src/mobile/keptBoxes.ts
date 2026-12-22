// The open computer's Hide Bot boxes that hold words ■ took out of a conversation (`takeBack` in `botThreads.ts`): they stand nowhere
// else, and a phone loads its page again on its own, so they are written to the phone (`keptStore.ts`) before the computer lets the
// message go, with what is written in the box since, and leave it once they are sent or cleared.

import { keepBox, readBoxes, type KeptBy } from "./keptStore";
import { joinedDraft, setBotDraft, usePhone, type BotDraft } from "./store";

let pairing: () => KeptBy | null = () => null;
const kept = new Set<string>();

/** The pairing words are kept under, set once by the connection; from then on a kept box is followed. */
export function bindBoxes(by: () => KeptBy | null): void {
  pairing = by;
  usePhone.subscribe(({ botDrafts }, before) => {
    if (botDrafts === before.botDrafts) return;
    for (const box of kept) {
      const draft = botDrafts[box];
      const by = pairing();
      if (!by || draft === before.botDrafts[box]) continue;
      if (!draft?.text) kept.delete(box);
      void keepBox(by, box, draft?.text ? draft : null);
    }
  });
}

/** Keeps `draft` as what `box` holds; false when this phone could not, or its page went to another computer meanwhile. */
export async function keepWords(box: string, draft: BotDraft): Promise<boolean> {
  const by = pairing();
  if (!by || !(await keepBox(by, box, draft)) || pairing()?.room !== by.room) return false;
  kept.add(box);
  return true;
}

/** Puts the words kept of the computer just opened back in their boxes, before what was written there meanwhile. */
export async function restoreWords(): Promise<void> {
  const by = pairing();
  if (!by) return;
  const boxes = await readBoxes(by);
  if (pairing()?.room !== by.room) return;
  for (const { box, draft } of boxes) {
    if (kept.has(box)) continue;
    kept.add(box);
    setBotDraft(box, joinedDraft(draft, usePhone.getState().botDrafts[box]));
  }
}

/** The page goes to another computer: the boxes emptied by that are neither sent nor cleared. */
export function leaveWords(): void {
  kept.clear();
}
