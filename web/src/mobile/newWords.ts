// Which of a conversation's words came since the person last had it in sight, over the first of which `여기부터 새 말` stands
// (docs/ui-behavior/phone-app/conversation.md, New words): a session's and a Hide Bot thread's alike. Pure; `keptTalk.ts` says when a
// conversation is in sight and when the computer has said what came.

import { lineIdOf, type ThreadLine } from "../desk";
import { endOf, type Conversation, type PhoneItem, type PhoneThreadUpdate } from "./protocol";

/** The updates of a session, or the items of a thread, that came since, by number: past `after`, `upTo` the last of them. */
export type NewWords = { after: number; upTo: number };
/** Whether the person can see the page now: what comes while the app is put away waits to be told new when they are back. */
export const looked = (): boolean => typeof document === "undefined" || document.visibilityState !== "hidden";

type Told = { seen?: readonly PhoneThreadUpdate[]; fresh?: NewWords };

/** What came between two numbers; nothing leaves the line where it stood. */
export const cameBetween = (after: number, upTo: number | undefined): { fresh?: NewWords } => (upTo !== undefined && upTo > after ? { fresh: { after, upTo } } : {});

/**
 * What came after `seen`, the updates held when the conversation was last in sight, now that the computer has said what it holds. While
 * its pages do not reach back to them yet, they wait for the page that does.
 */
export function sinceSeen(seen: readonly PhoneThreadUpdate[], conversation: Conversation): Told {
  const after = endOf(seen, conversation);
  if (after === null) return conversation.before === null ? { seen: undefined } : {};
  return { seen: undefined, ...cameBetween(after, conversation.updates.at(-1)?.id) };
}

/** The first of a session's new words among `lines`, made of `updates`: the agent's, or a letter's; what the operator wrote is no news to them. */
export function firstNewLine(lines: readonly ThreadLine[], updates: readonly PhoneThreadUpdate[], fresh: NewWords | undefined): string | null {
  if (!fresh) return null;
  const came = new Set(updates.filter(({ id }) => id > fresh.after && id <= fresh.upTo).map(({ id }) => lineIdOf(String(id))));
  return lines.find((one) => came.has(one.id) && (one.kind === "agent" || (one.kind === "user" && one.origin !== "operator")))?.id ?? null;
}

/** Whose words an item of a thread is, when not the operator's: another's in the room, or an outside connection's (`openerOf`). */
const anothers = (item: Extract<PhoneItem, { kind: "user" }>): boolean => (item.author ? item.author.kind !== "operator" : item.connection !== undefined);

const speaks = (item: PhoneItem): boolean => {
  switch (item.kind) {
    case "reply": case "letter": case "ask": case "approval": return true;
    case "user": return anothers(item);
    default: return false;
  }
};

/** The first of a thread's new words, by its item; none while the items held do not reach back to what was seen (`more` stand before them). */
export function firstNewItem(items: readonly PhoneItem[], fresh: NewWords | undefined, more: boolean): number | null {
  if (!fresh || (more && !items.some((item) => item.id <= fresh.after))) return null;
  return items.find((item) => item.id > fresh.after && item.id <= fresh.upTo && speaks(item))?.id ?? null;
}
