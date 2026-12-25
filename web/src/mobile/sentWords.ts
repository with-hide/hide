// The words the operator sent from this phone, from the press until the computer shows them itself (mission-186). A press puts them
// at the end of their conversation, or in its waiting line, with a ring until the computer took them; the computer's own record or
// line then takes their place. Here is what one message is and when it has been shown; `connection.ts` sends an agent's and
// `botThreads.ts` a bot's, each in the order pressed.
//
// The record names no message of the phone's, so one is known by its words, its order and where the record stood at the press: the
// first line after that place that says the same. No clock hides one.
//
// A message with no link waits as `later`, on the phone too (`keptBoxes.ts`), and goes by itself once the link is back and its
// conversation still stands where it stood at the press; else, or where that cannot be told, it `asks` the person (`later.ts`).

import { sentWords } from "../deskComposer";
import type { DeskItem, ThreadLine } from "../desk";
import type { DeskAgentId, InputQueue } from "../snapshot";
import { UNSENT_BYTES } from "./botDesk";
import type { ThreadStart } from "../deskBoxes";
import type { BotBox } from "./botThreads";
import { phoneLines } from "./messages";
import { keyTag, type AgentKey, type Conversation, type PhoneThreadPage } from "./protocol";
import type { SentChoice } from "../components/conversation/sending-ring";
import type { PhoneAgent, PhoneThreadRow } from "./protocol";
import type { BotDraft, BotPage, Detail, ReplyDraft } from "./store";

export type SentMessage = {
  id: number;
  /** The conversation it stands in: an agent's (`agentPlace`) or a bot's box (`boxKey`). */
  place: string;
  /** The request it goes under however often it is sent, by which the computer takes it once; a bot's retry key too. */
  requestId: string;
  /**
   * It waits for the link (`later`), for the one before it, or is on its way; the person decides whether it goes (`asks`); or it was
   * taken and is not shown by the computer yet.
   */
  state: "later" | "waiting" | "going" | "asks" | "taken";
  /** Where its conversation stood on the screen it was written under (`agentStands`, `threadStands`); null where that is not known. */
  stood: string | null;
  /** The computer's memory of requests it may have been written to (`inputs` in the hello), null for a computer that names none; absent while it never left this phone. */
  wrote?: string | null;
  /** It stands in the waiting line over the box, not in the conversation: the computer holds words back while the agent works. */
  line: boolean;
  /** The computer shows it already, though its answer has not come: drawn no more, and nothing of it goes back to the box. */
  shown: boolean;
  /** The words as they go, a question's or a View's name before them. */
  text: string;
  files: readonly { name: string; path: string }[];
  /** This phone's clock at the press (`pressedAt`). */
  at: number;
  spoken?: true;
  /** Where the record and the waiting line stood at the press; `id` null while the record's numbers of then say nothing. */
  after: { id: number | null; line: number; at: number | null };
  /** Who it goes to, and what its box held. */
  to:
    | { kind: "agent"; key: AgentKey; draft: ReplyDraft }
    | { kind: "bot"; box: BotBox; draft: BotDraft | undefined; agent: DeskAgentId | null; /** The conversation begins with it: there was none at the press. */ begins: boolean; /** The message its thread was started from, once it made one: quoted over it until the thread's page is read. */ start?: ThreadStart; /** It answers another thread's question: its record is that thread's. */ elsewhere: boolean };
};

/** The most messages of one conversation the computer has not taken; past it send is off until one is. */
export const SENT_MAX = 8;
/** The most of every conversation together: what waits for a link that is long gone stays a few pages of words. */
export const SENT_MAX_ALL = 32;
/** The most messages kept that were taken and not shown, over every conversation; past it the oldest goes. */
const TAKEN_MAX = 32;

export const agentPlace = (key: AgentKey): string => `agent:${keyTag(key)}`;

/** Where a sent message's files are held, out of the box they were picked in (`moveFiles`). */
export const sentBox = (id: number): string => `sent:${id}`;

let lastId = 0;
export const newSentId = (): number => (lastId += 1);

let lastAt = 0;
/** This phone's clock at a press, no two the same: a page loaded again puts what waits back in the order it was said. */
export const pressedAt = (): number => (lastAt = Math.max(Date.now(), lastAt + 1));

const untaken = (message: SentMessage): boolean => message.state !== "taken";

/** Whether `place`, or all of them together, has as many messages the computer has not taken as may be. */
export const sentFull = (sent: readonly SentMessage[], place: string): boolean => {
  const left = sent.filter(untaken);
  return left.length >= SENT_MAX_ALL || left.filter((one) => one.place === place).length >= SENT_MAX;
};

/** Whether a message is a command to its agent, which often opens no turn and may leave no record; a path said first is none. */
export const isCommand = ({ text }: SentMessage): boolean => /^\s*\/[\w:-]+(\s|$)/u.test(text);

/** Where an agent's conversation stands, as its row says: which one it is, when the agent last changed and since when it asks. Null where the row does not tell. */
export const agentStands = (row: PhoneAgent | null): string | null =>
  row?.session === undefined || row.changed_at_unix_ms === null ? null : JSON.stringify([row.session, row.changed_at_unix_ms, row.request_since_unix_ms ?? null]);

/** The same of a bot's conversation or thread: which one it is and when something was last said in it. */
export const threadStands = (row: PhoneThreadRow | null): string | null => (row ? JSON.stringify([row.at_unix_ms, row.last_at_unix_ms]) : null);

/** Whether nobody can say if the computer has a message that asks: it may have been written, to a memory that is gone. */
export const isUnsure = ({ state, wrote }: SentMessage): boolean => state === "asks" && wrote !== undefined;

/** `sent` with `message` last. */
export function withSent(sent: readonly SentMessage[], message: SentMessage): SentMessage[] {
  const kept = sent.filter((one) => !untaken(one));
  const dropped = new Set(kept.slice(0, Math.max(0, kept.length - TAKEN_MAX)));
  return [...sent.filter((one) => !dropped.has(one)), message];
}

/** `sent` with message `id` changed. */
export const changed = (sent: readonly SentMessage[], id: number, change: Partial<SentMessage>): SentMessage[] => sent.map((one) => (one.id === id ? { ...one, ...change } : one));

/** `sent` once the computer took message `id`: one it shows already is let go. */
export const taken = (sent: readonly SentMessage[], id: number, line: boolean): SentMessage[] =>
  sent.flatMap((one) => (one.id !== id ? [one] : one.shown ? [] : [{ ...one, state: "taken", line }]));

/** The messages drawn in the conversation of `place`, or in its waiting line. */
export const drawnSent = (sent: readonly SentMessage[], place: string | null, line: boolean): SentMessage[] => sent.filter((one) => one.place === place && !one.shown && one.line === line);

/** A message as a session's conversation draws the record's own, its files by their names as it names a photo's (`lineFiles`), with its `sending` (`sendingOf`). */
export function sentLine({ id, text, files, at }: SentMessage, sending: boolean | SentChoice): ThreadLine {
  const images = files.map((file) => ({ type: "image" as const, data: "", mimeType: "", uri: file.path }));
  return { kind: "user", id: `sent:${id}`, message: null, text, images, origin: "operator", peer: null, letterKind: null, summary: null, end: null, atMs: at, sending };
}

/** What stands by a message: the ring until the computer took it, or what the person can do with one that asks. */
export const sendingOf = (message: SentMessage, choice: (message: SentMessage) => SentChoice): boolean | SentChoice => (message.state === "asks" ? choice(message) : message.state !== "taken");

/** The same as a bot's conversation draws its page's own; its number is below every item's. */
export function sentItem({ id, text, files, at, spoken }: SentMessage): Extract<DeskItem, { kind: "user" }> {
  return { kind: "user", id: -id, text, at_ms: at, mentions: [], attachments: files.map((file) => ({ ...file, bytes: UNSENT_BYTES })), ...(spoken ? { spoken } : {}) };
}

/** A message as the computer shows it: `text` null for one that is not the operator's but begins a turn, `cut` when only its start was sent, `answered` once the agent wrote under it. */
export type Said = { id: number; at: number | null; text: string | null; cut?: boolean; files: boolean; answered: boolean };

const plain = (text: string): string => text.replace(/\s+/gu, " ").trim();

/** Whether what the computer shows is `message`: the same words, however their spaces were kept, or the start of them it sent. */
function says(message: SentMessage, said: Said): boolean {
  if (said.text === null) return false;
  const shown = plain(said.text);
  // A path the operator typed first is read as a file of the message, as one Hide typed there is.
  const words = [plain(message.text), plain(sentWords(message.text).words)];
  if (!shown) return said.files && words.includes("");
  return words.includes(shown) || (said.cut === true && words[0]!.startsWith(shown.replace(/…$/u, "").trimEnd()));
}

/** Whether the computer wrote `said` after the press; some records keep whole seconds alone. */
const later = (said: Said, after: SentMessage["after"]): boolean =>
  (after.id === null || said.id > after.id) && (after.at === null || said.at === null || said.at >= after.at - (after.at % 1000));

/** Whether nothing was known of the record at the press. */
const blind = ({ after }: SentMessage): boolean => after.id === null && after.at === null;

/**
 * `sent` once the computer showed `said` of the conversation `place`, in its order, and `line` of what waits: each message goes to the
 * first line after its press that says the same, one line for one message, so the same words sent twice are two. A message taken
 * whose words the record holds otherwise, or never (a command), goes once the record went on past it: a later message of this phone's
 * is shown, a turn after the press was answered, or the whole of what is read came later (`past`).
 */
export function settled(sent: readonly SentMessage[], place: string, { said = [], line = [], past = () => false }: { said?: readonly Said[]; line?: readonly Said[]; past?: (message: SentMessage) => boolean }): readonly SentMessage[] {
  if (!sent.some((one) => one.place === place)) return sent;
  const own = sent.filter((one) => one.place === place).map((one) => ({ ...one, after: { ...one.after } }));
  const claimed = new Set<number>();
  own.forEach((message, at) => {
    // One that never left this phone is no line of the computer's, though another screen said the same; one written as its link was
    // lost is asked about by its request first (`later.ts`).
    if (message.shown || message.state === "waiting" || message.state === "later" || (message.state === "asks" && !isUnsure(message))) return;
    // With nothing known of where the record stood, only its newest line can be this one, and before the answer only an unanswered one.
    const recorded = (blind(message) ? said.slice(-1).filter((one) => message.state !== "going" || !one.answered) : said).find((one) => later(one, message.after) && says(message, one));
    if (recorded) {
      message.shown = true;
      claimed.add(recorded.id);
      for (const next of own.slice(at + 1)) next.after.id = Math.max(next.after.id ?? recorded.id, recorded.id);
      for (const before of own.slice(0, at)) if (before.state === "taken" && !before.line) before.shown = true;
      return;
    }
    const waits = line.find((one) => one.id > message.after.line && says(message, one));
    if (!waits) return;
    message.shown = true;
    for (const next of own.slice(at + 1)) next.after.line = Math.max(next.after.line, waits.id);
  });
  for (const message of own) {
    if (message.shown || message.state !== "taken" || message.line || blind(message)) continue;
    message.shown = past(message) || said.some((one) => one.answered && !claimed.has(one.id) && later(one, message.after));
  }
  const now = new Map(own.map((one) => [one.id, one]));
  return sent.flatMap((one) => {
    const next = now.get(one.id);
    if (!next) return [one];
    return next.shown && (next.state === "taken" || next.state === "asks") ? [] : [next];
  });
}

const lineAt = (line: ThreadLine): number | null => (line.kind === "user" || line.kind === "agent" ? line.atMs : null);

/** The messages of an agent's conversation as `settled` reads them, from the lines the phone draws of it. */
function sessionSaid(lines: readonly ThreadLine[]): Said[] {
  const said: Said[] = [];
  const lastWords = lines.findLastIndex((line) => line.kind === "agent");
  lines.forEach((line, at) => {
    if (line.kind !== "user") return;
    const { files, words } = sentWords(line.text);
    // A line is named by its first update (`lineIdOf`).
    said.push({ id: Number(line.id.slice(1)), at: line.atMs, text: line.origin === "operator" ? words : null, files: files.length + line.images.length > 0, answered: at < lastWords });
  });
  return said;
}

/**
 * `sent` once agent `key`'s conversation reads `conversation`. `anew`: its updates are numbered from a new start, which the places
 * kept at the press do not know; `dropFrom`: those from it on were read again otherwise.
 */
export function sessionShown(sent: readonly SentMessage[], key: AgentKey, conversation: Conversation, { anew, dropFrom }: { anew: boolean; dropFrom: number | null }): readonly SentMessage[] {
  const place = agentPlace(key);
  if (!sent.some((one) => one.place === place)) return sent;
  const placed = sent.map((one) => {
    if (one.place !== place || (!anew && (dropFrom === null || one.after.id === null || one.after.id < dropFrom))) return one;
    return { ...one, after: { ...one.after, id: anew ? null : dropFrom! - 1 } };
  });
  // The page around a find's hit is not where words are said.
  if (conversation.apart) return placed;
  const { lines } = phoneLines(conversation, []);
  const from = conversation.before === null ? null : (lines.map(lineAt).find((at) => at !== null) ?? null);
  // A command some agents never record is past once its agent wrote after it.
  const wrote = lines.flatMap((line): Said[] => (line.kind === "agent" ? [{ id: Number(line.id.slice(1)), at: line.atMs, text: null, files: false, answered: false }] : []));
  return settled(placed, place, { said: sessionSaid(lines), past: (message) => (from !== null && message.after.at !== null && from > message.after.at) || (isCommand(message) && wrote.some((one) => later(one, message.after))) });
}

/** `sent` once agent `key`'s waiting line reads `queue`. One taken into the line that no longer holds it went on to the agent. */
export function queueShown(sent: readonly SentMessage[], key: AgentKey, queue: InputQueue | null): readonly SentMessage[] {
  const place = agentPlace(key);
  const line = (queue?.lines ?? []).map((one): Said => ({ id: one.id, at: null, text: one.text, files: one.files.length > 0, answered: false }));
  return settled(sent, place, { line }).map((one) => (one.place === place && one.line && one.state === "taken" ? { ...one, line: false } : one));
}

/** The later of two times, where either may be unknown. */
const latest = (a: number | null, b: number | null): number | null => (a === null || b === null ? (a ?? b) : Math.max(a, b));

/** Where an agent's conversation and waiting line stand, for a message pressed now; `changedAt` is when the agent last changed, for one not read yet. */
export function sessionPlace({ conversation, queue, awaits }: Pick<Detail, "conversation" | "queue" | "awaits">, changedAt: number | null): SentMessage["after"] {
  const line = Math.max(0, ...(queue?.lines ?? []).map((one) => one.id));
  if (!conversation || conversation === "none" || conversation.apart) return { id: null, line, at: changedAt };
  const last = phoneLines(conversation, []).lines.map(lineAt).findLast((one) => one !== null) ?? null;
  // What stands from before the computer's answer, a kept copy or what the page held, ends before what was said since: a message is
  // past both the lines held, which keep their numbers as the answer joins them, and the agent's last change.
  const at = awaits ? latest(last, changedAt) : (last ?? changedAt);
  return { id: conversation.updates.at(-1)?.id ?? conversation.messages.at(-1)?.id ?? null, line, at };
}

/** A bot's conversation as `settled` reads it: its first post, its messages and what waits. */
function botSaid(page: PhoneThreadPage, older: BotPage["older"]): { said: Said[]; line: Said[] } {
  const items = [...older, ...page.items];
  const lastWords = items.findLastIndex((item) => item.kind === "reply");
  const mine = (one: { author?: { kind: string } }) => !one.author || one.author.kind === "operator";
  const { head } = page;
  return {
    said: [
      { id: head.item, at: head.at_unix_ms, text: mine(head) ? head.text : null, cut: head.truncated === true, files: head.files.length > 0, answered: lastWords >= 0 },
      ...items.flatMap((item, at): Said[] => (item.kind === "user" ? [{ id: item.id, at: item.at_ms, text: mine(item) ? item.text : null, cut: item.truncated === true, files: item.files.length > 0, answered: at < lastWords }] : [])),
    ],
    line: page.queued.map((one) => ({ id: one.id, at: null, text: one.text, cut: (page.queued_cut ?? 0) > 0 && one.text.endsWith("…"), files: true, answered: false })),
  };
}

/** `sent` once the page of the conversation written in `place` reads `held`. */
export function botShown(sent: readonly SentMessage[], place: string, held: BotPage): readonly SentMessage[] {
  if (!held.page) return sent;
  const first = held.older[0]?.id ?? held.page.items[0]?.id;
  return settled(sent, place, { ...botSaid(held.page, held.older), past: ({ after }) => (held.olderMore ?? held.page!.more) && first !== undefined && after.id !== null && first > after.id });
}

/** Where a bot's conversation stands, for a message pressed now; `lastAt` is when its row last moved, for one not read yet. */
export function botPlace(held: BotPage | null, lastAt: number | null): SentMessage["after"] {
  if (!held?.page) return { id: null, line: 0, at: lastAt };
  const { said, line } = botSaid(held.page, held.older);
  const newest = Math.max(...said.map((one) => one.id), ...held.page.items.map((item) => item.id), ...line.map((one) => one.id));
  // A message keeps its number when its turn takes it out of the line.
  // A kept copy ends before what was said since, which the row's last move tells.
  return { id: newest, line: newest, at: held.copy ? lastAt : null };
}
