import { textMentions, type DeskItem, type DeskMention, type ThreadLine } from "../../desk";
import { rowBot } from "../../deskBots";
import { sentWords } from "../../deskComposer";
import { splitSessionAnswer } from "../../deskQuote";
import type { DeskThreadPage, DeskThreadRow } from "../../snapshot";

/**
 * Calling back what the operator sent with ↑ and ↓ in a box that uses `DeskComposer` (mission-135): a bot's room, a
 * bot thread and a session's conversation. The words come from what the conversation already holds, oldest first;
 * nothing is stored for it. A recalled message is plain words in the box: edited or not, sending it is a new send.
 */
export type Recalled = { text: string; mentions: readonly DeskMention[] };

/** Where ↑ has taken the box: the message shown, by its place in the list, and the words written before the first ↑. */
export type RecallPlace = { index: number; draft: Recalled };

/** The operator's messages a box can call back, oldest first: empty ones are left out, and a message sent twice in a row is one. */
export function recallList(sent: Iterable<Recalled>): Recalled[] {
  const out: Recalled[] = [];
  for (const one of sent) {
    if (one.text.trim() === "" || out.at(-1)?.text === one.text) continue;
    out.push(one);
  }
  return out;
}

/**
 * What ↑ or ↓ does in a box with `text`: the place it moves to and the words the box shows then, or null when the key
 * moves the caret as it always does. `onEdgeLine` says whether the caret is on the first line the box draws for ↑, the
 * last for ↓, a wrapped line counting as one (`caretOnEdgeLine`); it is asked only when there is a message to move to.
 * ↑ calls back the newest message from the first line, then each one before it; ↓ on the last line goes to the next,
 * and past the newest brings back the words written before the first ↑. A place whose message the box no longer shows (edited, sent, another
 * conversation) is over, so the next ↑ starts from the newest again with the box's words as the ones to come back to.
 */
export function recallStep(key: "ArrowUp" | "ArrowDown", box: { text: string; mentions: readonly DeskMention[]; onEdgeLine: () => boolean }, sent: readonly Recalled[], place: RecallPlace | null): { place: RecallPlace | null; show: Recalled } | null {
  const held = place !== null && sent[place.index]?.text === box.text ? place : null;
  if (key === "ArrowUp") {
    const index = held ? held.index - 1 : sent.length - 1;
    if (index < 0 || !box.onEdgeLine()) return null;
    return { place: { index, draft: held ? held.draft : { text: box.text, mentions: box.mentions } }, show: sent[index]! };
  }
  if (!held || !box.onEdgeLine()) return null;
  const index = held.index + 1;
  if (index >= sent.length) return { place: null, show: held.draft };
  return { place: { index, draft: held.draft }, show: sent[index]! };
}

/**
 * A bot room's messages: the operator's posts in bot `bot`'s threads, the room's every listed post whatever it is
 * filtered to; a post longer than its row holds (`text_cut`) is left out, since only its thread holds it whole.
 */
export function roomSent(rows: readonly DeskThreadRow[], bot: string): Recalled[] {
  return recallList(rows.filter((row) => rowBot(row) === bot && row.opener.kind === "operator" && !row.text_cut).map((row) => ({ text: row.text, mentions: textMentions(row.text, []) })));
}

/** A bot thread's messages: its first post when the operator wrote it, then their replies the page holds. */
export function threadSent(page: Pick<DeskThreadPage, "row" | "head"> | null, items: readonly DeskItem[]): Recalled[] {
  if (!page) return [];
  const head = page.row.opener.kind === "operator" ? [{ text: page.head.text, mentions: page.head.mentions }] : [];
  return recallList([...head, ...items.flatMap((item) => (item.kind === "user" && (item.author === undefined || item.author.kind === "operator") ? [{ text: item.text, mentions: item.mentions }] : []))]);
}

/** A session's conversation's messages: the operator's own lines the record holds, never a letter's, without the files a box put before their words. */
export function sessionSent(lines: readonly ThreadLine[]): Recalled[] {
  return recallList(lines.flatMap((line) => (line.kind === "user" && line.origin === "operator" ? [{ text: splitSessionAnswer(sentWords(line.text).words).words, mentions: [] }] : [])));
}
