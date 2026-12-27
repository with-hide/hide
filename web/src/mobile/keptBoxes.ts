// The operator's own words this phone holds for the open computer, written to the phone (`keptStore.ts`) since its page is loaded again
// on its own:
// - Hide Bot boxes that hold words ■ took out of a conversation (`takeBack` in `botThreads.ts`), which stand nowhere else: written
//   before the computer lets the message go, with what is written in the box since, until they are sent or cleared.
// - Every message the computer has not taken (mission-186, `sentWords.ts`), from its press until the computer has it or it is back in
//   its box, seven days at most: one record each, with its request. A file it was sent with is kept by its name alone, and spoken words
//   are talk mode's.

import { keepList, readList, type KeptBy } from "./keptStore";
import { newSentId, type SentMessage } from "./sentWords";
import { joinedDraft, patch, setBotDraft, usePhone, type BotDraft } from "./store";

/** The records, beside the frames of the computer's last list (`keptList.ts`), which pass by any kind they do not know. */
type KeptBox = { type: "box"; box: string; draft: BotDraft };
type KeptSent = { type: "sent"; message: Omit<SentMessage, "id" | "shown"> };

let pairing: () => KeptBy | null = () => null;
let notKept: (requestId: string) => void = () => undefined;
const kept = new Set<string>();
/** The messages on the phone, by their request, each as it was written. */
const keptSent = new Map<string, string>();
/** Whether each was written as it stands now, while it is on the phone. */
const writes = new Map<string, Promise<boolean>>();

const write = (by: KeptBy, box: string, draft: BotDraft | null): Promise<boolean> =>
  keepList(by, [{ type: `box\n${box}`, text: draft && JSON.stringify({ type: "box", box, draft } satisfies KeptBox) }]);

/** The pairing words are kept under and who hears of a message this phone could not write, set once by the connection; from then on a kept box and the messages are followed. */
export function bindBoxes(by: () => KeptBy | null, unkept: (requestId: string) => void = () => undefined): void {
  pairing = by;
  notKept = unkept;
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
  const left = sent.filter((one) => one.state !== "taken" && !one.shown && !one.spoken);
  const still = new Set(left.map((one) => one.requestId));
  for (const requestId of keptSent.keys()) {
    if (still.has(requestId)) continue;
    keptSent.delete(requestId);
    writes.delete(requestId);
    void keepList(by, [{ type: `sent\n${requestId}`, text: null }]);
  }
  for (const message of left) {
    const text = JSON.stringify({ type: "sent", message: { ...message, id: undefined, shown: undefined } });
    if (keptSent.get(message.requestId) === text) continue;
    const { requestId } = message;
    keptSent.set(requestId, text);
    const write = keepList(by, [{ type: `sent\n${requestId}`, text }], message.at);
    writes.set(requestId, write);
    void write.then((done) => {
      if (done || writes.get(requestId) !== write) return;
      // Its next change writes it again.
      keptSent.delete(requestId);
      if (pairing()?.room === by.room) notKept(requestId);
    });
  }
}

/** Whether the phone holds the messages of `requests` as they stand now, once their writes are done. */
export const written = async (requests: readonly string[]): Promise<boolean> => (await Promise.all(requests.map((one) => writes.get(one) ?? true))).every(Boolean);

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
  for (const { requestId } of messages) keptSent.set(requestId, "");
  // A record read anew numbers its lines anew; a bot's keep theirs.
  patch({ sent: [...messages.map((one): SentMessage => ({ ...one, id: newSentId(), shown: false, state: one.state === "asks" ? "asks" : "later", after: one.to.kind === "agent" ? { ...one.after, id: null } : one.after })), ...sent] });
}

/** The page goes to another computer: what emptying it lets go of is neither sent nor cleared. */
export function leaveWords(): void {
  kept.clear();
  keptSent.clear();
  writes.clear();
}
