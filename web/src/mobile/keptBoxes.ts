// The operator's own words this phone holds for the open computer, written to the phone (`keptStore.ts`) since its page is loaded again
// on its own:
// - Hide Bot boxes that hold words ■ took out of a conversation (`takeBack` in `botThreads.ts`), which stand nowhere else: written
//   before the computer lets the message go, with what is written in the box since, until they are sent or cleared.
// - Every message the computer has not taken (mission-186, `sentWords.ts`), from its press until the computer has it or it is back in
//   its box, seven days at most: one record each, with its request. Files are not kept, so neither is a message with them, nor spoken words.

import { keepList, readList, type KeptBy } from "./keptStore";
import { newSentId, type SentMessage } from "./sentWords";
import { joinedDraft, patch, setBotDraft, usePhone, type BotDraft } from "./store";

/** The records, beside the frames of the computer's last list (`keptList.ts`), which pass by any kind they do not know. */
type KeptBox = { type: "box"; box: string; draft: BotDraft };
type KeptSent = { type: "sent"; message: Omit<SentMessage, "id" | "shown"> };

let pairing: () => KeptBy | null = () => null;
const kept = new Set<string>();
/** The messages on the phone, by their request, each as it was written. */
const keptSent = new Map<string, string>();

const write = (by: KeptBy, box: string, draft: BotDraft | null): Promise<boolean> =>
  keepList(by, [{ type: `box\n${box}`, text: draft && JSON.stringify({ type: "box", box, draft } satisfies KeptBox) }]);

/** The pairing words are kept under, set once by the connection; from then on a kept box and the messages are followed. */
export function bindBoxes(by: () => KeptBy | null): void {
  pairing = by;
  usePhone.subscribe(({ botDrafts, sent }, before) => {
    if (sent !== before.sent) followSent(sent);
    if (botDrafts === before.botDrafts) return;
    for (const box of kept) {
      const draft = botDrafts[box];
      const by = pairing();
      if (!by || draft === before.botDrafts[box]) continue;
      if (!draft?.text) kept.delete(box);
      void write(by, box, draft?.text ? draft : null);
    }
  });
}

function followSent(sent: readonly SentMessage[]): void {
  const by = pairing();
  if (!by) return;
  const left = sent.filter((one) => one.state !== "taken" && !one.shown && !one.spoken && one.files.length === 0);
  const still = new Set(left.map((one) => one.requestId));
  for (const requestId of keptSent.keys()) {
    if (still.has(requestId)) continue;
    keptSent.delete(requestId);
    void keepList(by, [{ type: `sent\n${requestId}`, text: null }]);
  }
  for (const { id: _, shown: __, ...message } of left) {
    const text = JSON.stringify({ type: "sent", message } satisfies KeptSent);
    if (keptSent.get(message.requestId) === text) continue;
    keptSent.set(message.requestId, text);
    void keepList(by, [{ type: `sent\n${message.requestId}`, text }], message.at);
  }
}

/** Keeps `draft` as what `box` holds; false when this phone could not, or its page went to another computer meanwhile. */
export async function keepWords(box: string, draft: BotDraft): Promise<boolean> {
  const by = pairing();
  if (!by || !(await write(by, box, draft)) || pairing()?.room !== by.room) return false;
  kept.add(box);
  return true;
}

/** Puts the words kept of the computer just opened back where they stood: a box's before what was written there meanwhile, a message in its conversation, where it waits for the link as any said with none. */
export async function restoreWords(): Promise<void> {
  const by = pairing();
  if (!by) return;
  const records = (await readList(by)).map((text) => JSON.parse(text) as KeptBox | KeptSent | { type: string });
  if (pairing()?.room !== by.room) return;
  for (const { box, draft } of records.filter((one): one is KeptBox => one.type === "box")) {
    if (kept.has(box)) continue;
    kept.add(box);
    setBotDraft(box, joinedDraft(draft, usePhone.getState().botDrafts[box]));
  }
  const { sent } = usePhone.getState();
  const messages = records.flatMap((one) => ("message" in one && !sent.some((held) => held.requestId === one.message.requestId) ? [one.message] : [])).sort((a, b) => a.at - b.at);
  if (messages.length === 0) return;
  for (const message of messages) keptSent.set(message.requestId, JSON.stringify({ type: "sent", message } satisfies KeptSent));
  // A record read anew numbers its lines anew; a bot's keep theirs.
  patch({ sent: [...messages.map((one): SentMessage => ({ ...one, id: newSentId(), shown: false, state: one.state === "asks" ? "asks" : "later", after: one.to.kind === "agent" ? { ...one.after, id: null } : one.after })), ...sent] });
}

/** The page goes to another computer: what emptying it lets go of is neither sent nor cleared. */
export function leaveWords(): void {
  kept.clear();
  keptSent.clear();
}
