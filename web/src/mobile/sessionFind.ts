// A find in the open session's conversation (docs/ui-behavior/phone-app.md): the computer searches the whole record by the
// desktop's rule and says how many hits there are; the phone counts them off the words it holds, newest first, and asks the
// computer for a hit it does not hold, which brings the conversation around it in place of what the phone held.

import type { SessionThreadFindSection } from "../snapshot";
import type { Conversation, PhoneThreadUpdate } from "./protocol";

export type SessionFind = {
  /** What the bar counts, in the desktop's shape (`threadFindCount`); `index` is 0 while no hit is shown. */
  section: SessionThreadFindSection;
  /** The update the shown hit is, once the conversation holds it. */
  at: number | null;
  /** Which hit of the record the newest one held is, 1 for the record's newest. */
  base: number;
  /** The newest update when `base` was counted: what the agent said since is no hit of this search. */
  newest: number;
  /** Moves with each step, so a hit shown again is brought into view again. */
  press: number;
};

/** The words a find matches in an update, the desktop's rule (`words` in hide-core's `session_thread/find.rs`): the operator's own and the agent's. */
function wordsOf({ update }: PhoneThreadUpdate): string | null {
  if (update.sessionUpdate !== "agent_message_chunk" && update.sessionUpdate !== "user_message_chunk") return null;
  if (update.sessionUpdate === "user_message_chunk" && update._meta?.hide?.origin) return null;
  return update.content.type === "text" ? update.content.text : null;
}

/** The hits the phone holds, newest first. */
function heldHits(conversation: Conversation, { section, newest }: SessionFind): number[] {
  const needle = section.term.toLowerCase();
  return conversation.updates.filter((one) => one.id <= newest && wordsOf(one)?.toLowerCase().includes(needle)).map((one) => one.id).reverse();
}

const newestOf = (conversation: Conversation) => conversation.updates.at(-1)?.id ?? 0;

/** A term's search on its way to the computer. */
export function searching(term: string, press: number): SessionFind {
  return { section: { generation: 0, term, index: 0, total: 0, truncated: false, searching: true }, at: null, base: 1, newest: 0, press };
}

/** The computer counted the hits: over the conversation's newest page the newest one held is the record's newest. */
export function searched(find: SessionFind, conversation: Conversation, frame: { total: number; truncated: boolean; unavailable?: SessionThreadFindSection["unavailable_reason"] }): SessionFind {
  return {
    ...find,
    section: { ...find.section, index: 0, total: frame.total, truncated: frame.truncated, searching: false, ...(frame.unavailable ? { unavailable_reason: frame.unavailable } : {}) },
    at: null,
    // A window around an older hit holds none of the record's newest that it could count from.
    base: conversation.apart ? Number.POSITIVE_INFINITY : 1,
    newest: newestOf(conversation),
  };
}

/**
 * The next older hit (`1`) or newer (`-1`), round from either end, the first step showing the newest: the find with it shown where
 * the phone holds it, or `ask`, its place in the record, for the computer to bring.
 */
export function stepped(find: SessionFind, conversation: Conversation, by: -1 | 1): { find: SessionFind; ask: number | null } {
  const { index, total } = find.section;
  if (total === 0) return { find, ask: null };
  const next = index === 0 ? 1 : ((index - 1 + by + total) % total) + 1;
  const at = heldHits(conversation, find)[next - find.base];
  return at === undefined
    ? { find, ask: next }
    : { find: { ...find, section: { ...find.section, index: next }, at, press: find.press + 1 }, ask: null };
}

/** The find over a conversation read anew: around the hit asked for (`found`), or its newest page, where no hit stands yet. */
export function reread(find: SessionFind, conversation: Conversation, found: { index: number; id: number } | undefined): SessionFind {
  const over = { ...find, newest: newestOf(conversation) };
  if (!found) return { ...over, base: 1, at: null };
  const place = heldHits(conversation, over).indexOf(found.id);
  return { ...over, section: { ...find.section, index: found.index }, base: found.index - Math.max(place, 0), at: found.id, press: find.press + 1 };
}
