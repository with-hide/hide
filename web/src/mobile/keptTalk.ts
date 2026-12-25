// The conversations opened on this phone, kept so one opens on its newest words at once and with no link (mission-186,
// docs/adr/0059-mobile-companion/kept-on-the-phone.md): an agent's and a Hide Bot thread's alike, sealed and
// forgotten as a kept View is (`keptStore.ts`).
//
// One is written as it leaves the person's sight (its page left, another tab of it, the app put away), so the copy is what they last
// saw of it, and what the computer sends past it are the new words (`newWords.ts`). It holds what was said and nothing the computer
// decides now: no question waiting for an answer, no words waiting to be sent, no work that runs, and nothing on its way from this phone.

import { cameBetween, looked, sinceSeen } from "./newWords";
import { dropTalk, keepTalk, readTalk, type KeptBy } from "./keptStore";
import { agentWorking, newestMessages, sameKey, type Conversation, type PhoneItem, type PhoneThreadPage } from "./protocol";
import { agentOf, heldRow, patch, placeOf, usePhone, type BotPage, type Detail, type LookScope, type PhoneState } from "./store";

/** How many messages of each, as many as the computer's first page of a session carries (`PAGE_MESSAGES`). */
export const KEPT_MESSAGES = 30;

/** The shape of a copy: one of another shape, a later or an earlier app's, is read as none. */
const SHAPE = 1;
/** A copy: a session's by the name the computer gives it, a thread's by when it began, so neither is drawn for another in its place. */
type KeptTalk = { session: string; conversation: Conversation; /** Where it stood as it was left (`Detail.said`, `Detail.asks`), absent in a copy from before they were kept. */ said?: string | null; asks?: string; /** The agent worked as it was left. */ unfinished?: true } | { began: number; page: PhoneThreadPage };

let pairing: () => KeptBy | null = () => null;
let reads: (thread: number) => boolean = () => false;
/** When the computer was last heard: what is on screen was said by then, and a copy's age counts from it, however late a lost link is noticed. */
let heardAt: () => number = Date.now;

/** The pairing conversations are kept under, whether a thread's newest page is on its way and when the computer was last heard, set once by the connection; from then on the one on screen is followed. */
export function bindTalks(by: () => KeptBy | null, threadReads: (thread: number) => boolean, lastHeard: () => number): void {
  pairing = by;
  reads = threadReads;
  heardAt = lastHeard;
  usePhone.subscribe(follow);
}

/** Whose conversation's page is on screen, whichever tab of it (`placeOf`); none before the computer is entered. */
function talkOf(state: PhoneState): LookScope | null {
  if (state.room === null || (state.settingsOpen && !state.detail)) return null;
  const place = placeOf(state);
  switch (place.kind) {
    case "agent": return place.key;
    case "thread": return { thread: place.thread };
    case "bot": {
      const thread = state.bots?.bots.find((bot) => bot.id === place.id)?.conversation?.number;
      return thread === undefined ? null : { thread };
    }
    default: return null;
  }
}

const sameTalk = (a: LookScope | null, b: LookScope | null): boolean => (a && b ? ("thread" in a ? "thread" in b && a.thread === b.thread : !("thread" in b) && sameKey(a, b)) : a === b);

type Slot = "botPage" | "botTalk";
const slotOf = (state: PhoneState): Slot => (state.threadOpen !== null ? "botPage" : "botTalk");

/** The words of the talk on screen the person sees and the computer said: not a copy's, not another tab's, not those around a found word. */
function seenWords(state: PhoneState): { detail: Detail; conversation: Conversation } | { slot: Slot; page: BotPage & { page: PhoneThreadPage } } | null {
  const talk = talkOf(state);
  if (!talk) return null;
  if ("thread" in talk) {
    const page = state[slotOf(state)];
    return page?.thread === talk.thread && page.page && !page.copy && !page.page.newer && page.state !== "gone" ? { slot: slotOf(state), page: { ...page, page: page.page } } : null;
  }
  const { detail } = state;
  const conversation = detail?.conversation;
  return detail?.tab === "conversation" && detail.awaits !== "copy" && conversation && conversation !== "none" && !conversation.apart ? { detail, conversation } : null;
}

const itemsOf = (page: BotPage): PhoneItem[] => [...page.older, ...(page.page?.items ?? [])];
/** The number of a page's last item, its first message's before any other. */
const lastItem = (page: BotPage & { page: PhoneThreadPage }): number => itemsOf(page).at(-1)?.id ?? page.page.head.item;

/** The page as it is kept: its newest items, without what the computer says of now. */
function keptPage(page: BotPage & { page: PhoneThreadPage }): PhoneThreadPage {
  const items = itemsOf(page);
  const from = items.map((item, at) => (item.kind === "user" || item.kind === "reply" ? at : -1)).filter((at) => at >= 0).at(-KEPT_MESSAGES) ?? 0;
  const now = { queued: [], queued_cut: undefined, question: undefined, held_question: undefined, question_folds: undefined, threads: undefined, threads_more: undefined } satisfies Partial<PhoneThreadPage>;
  return { ...page.page, ...now, items: items.slice(from), more: from > 0 || (page.olderMore ?? page.page.more) };
}

/** Keeps what the person sees of the talk on screen, and remembers in the page itself how far that was. */
function leaveSight(state: PhoneState): void {
  const by = pairing();
  const talk = talkOf(state);
  const words = seenWords(state);
  if (!talk || !words) return;
  if ("detail" in words) {
    const agent = agentOf(state.groups, words.detail.key, state.folded);
    if (by && words.detail.session) write(by, talk, { session: words.detail.session, conversation: newestMessages(words.conversation, KEPT_MESSAGES), said: words.detail.said, asks: words.detail.asks, ...(agent && agentWorking(agent) ? { unfinished: true as const } : {}) });
    const { detail } = usePhone.getState();
    if (detail && sameKey(detail.key, words.detail.key)) patch({ detail: { ...detail, seen: words.conversation.updates } });
    return;
  }
  if (by) write(by, talk, { began: words.page.page.row.at_unix_ms, page: keptPage(words.page) });
  const held = usePhone.getState()[words.slot];
  if (held?.thread === words.page.thread) patch({ [words.slot]: { ...held, seen: lastItem(words.page) } });
}

const write = (by: KeptBy, talk: LookScope, kept: KeptTalk): void => void keepTalk(by, talk, JSON.stringify({ shape: SHAPE, ...kept }), heardAt());

/** The page is put away or left with the app: what is on screen now is what was last seen. */
export const keepTalkInSight = (): void => leaveSight(usePhone.getState());

function follow(state: PhoneState, before: PhoneState): void {
  const [was, now] = [talkOf(before), talkOf(state)];
  // The same agent opened again, by a notice, is a page of its own too.
  const same = sameTalk(was, now) && !(before.detail?.conversation && state.detail?.conversation === null);
  const [wasTab, tab] = [before.detail?.tab, state.detail?.tab];
  if (was && (!same || (wasTab === "conversation" && tab !== wasTab))) leaveSight(before);
  if (now && !same) enterSight(state, now);
  // Back from another tab of the page: what came meanwhile is here.
  if (now && same && tab === "conversation" && wasTab !== tab) settleInSight();
  if (!now || !same) return;
  if ("thread" in now) {
    // The computer has no such thread any more. That a session cannot be read now says nothing of the next time, so its copy stays.
    const by = pairing();
    if (by && state[slotOf(state)]?.state === "gone" && before[slotOf(before)]?.state !== "gone") void dropTalk(by, now);
    return;
  }
  // The computer's list came while a copy stands: the pane runs another conversation than the one it is of.
  const { detail } = state;
  if (detail?.awaits === "copy" && (state.groups !== before.groups || state.folded !== before.folded) && !runs(state, detail, detail.session)) patch({ detail: { ...detail, conversation: null, session: undefined, said: undefined, seen: undefined, unfinished: undefined, awaits: "held" } });
}

/** Whether the pane of `detail` runs the conversation `session` names, as its row says. */
const runs = (state: PhoneState, detail: Detail, session: string | undefined): boolean => session !== undefined && agentOf(state.groups, detail.key, state.folded)?.session === session;

/** A talk's page came on screen: one gone back to goes on from what it held, any other opens on its copy. */
function enterSight(state: PhoneState, talk: LookScope): void {
  if ("thread" in talk) {
    const slot = slotOf(state);
    const page = state[slot];
    if (page?.thread === talk.thread && page.page) {
      patch({ [slot]: { ...page, seen: page.seen ?? lastItem({ ...page, page: page.page }) } });
      settleIfCurrent(usePhone.getState(), talk.thread);
      return;
    }
  } else if (state.detail!.conversation) {
    if (state.detail!.conversation !== "none") patch({ detail: { ...state.detail!, seen: state.detail!.conversation.updates } });
    return;
  }
  const by = pairing();
  if (!by) return;
  readTalk(by, talk).then((text) => {
    const kept = text === null ? null : (JSON.parse(text) as KeptTalk & { shape: number });
    if (kept?.shape === SHAPE && pairing()?.credential === by.credential) land(talk, kept);
  }).catch((error: unknown) => {
    // The conversation is read from its computer as if none were kept. No name or word of it is logged.
    console.warn("phone.kept_failed", { reason: error instanceof Error ? error.name : "unknown" });
  });
}

/** A copy was read for the talk still on screen: drawn while the computer has not said its own, and either way what was last seen. */
function land(talk: LookScope, kept: KeptTalk): void {
  const state = usePhone.getState();
  if (!sameTalk(talkOf(state), talk)) return;
  if ("thread" in talk) {
    if (!("page" in kept)) return;
    const slot = slotOf(state);
    const held = state[slot];
    const page = held?.thread === talk.thread ? held : null;
    const seen = lastItem({ ...BLANK, thread: talk.thread, page: kept.page });
    if (page?.page) {
      if (page.seen === undefined && !page.fresh && page.page.row.at_unix_ms === kept.began) patch({ [slot]: { ...page, ...cameBetween(seen, itemsOf(page).at(-1)?.id) } });
      return;
    }
    const row = heldRow(state, talk.thread) ?? state.bots?.bots.find((bot) => bot.conversation?.number === talk.thread)?.conversation?.row;
    if (page?.state === "gone" || (row && row.at_unix_ms !== kept.began)) return;
    patch({ [slot]: { ...BLANK, thread: talk.thread, page: kept.page, state: "ok", olderMore: kept.page.more, copy: true, seen } });
    return;
  }
  const { detail } = state;
  if (!detail || !("conversation" in kept)) return;
  const { conversation, session, unfinished } = kept;
  // A copy draws no question that waited, so words written under one are said to none.
  const said = kept.asks === "" ? kept.said : null;
  if (detail.conversation === null) {
    if (runs(state, detail, session)) patch({ detail: { ...detail, conversation, session, said, asks: "", seen: conversation.updates, awaits: "copy", unfinished } });
  } else if (detail.conversation !== "none" && !detail.awaits && !detail.seen && !detail.fresh && detail.session === session) {
    patch({ detail: { ...detail, ...sinceSeen(conversation.updates, detail.conversation) } });
  }
}

const BLANK = { page: null, state: "reading", stale: false, older: [], olderMore: null, olderReading: false, olderFailed: false } as const satisfies Omit<BotPage, "thread">;

/** The computer sent the newest page of thread `thread`: if it is on screen, what came since it was last seen is known now. */
export function settleThread(thread: number): void {
  const state = usePhone.getState();
  const talk = talkOf(state);
  if (!looked() || !talk || !("thread" in talk) || talk.thread !== thread) return;
  const slot = slotOf(state);
  const page = state[slot];
  if (page?.thread === thread && page.page && !page.copy && page.seen !== undefined) patch({ [slot]: { ...page, seen: undefined, ...cameBetween(page.seen, itemsOf(page).at(-1)?.id) } });
}

/**
 * The same with no page sent, since none will be: the thread's row, said on this connection, has the revision of the page on screen and
 * no read of it is on its way. A row from before a lost connection says nothing of what came meanwhile. `all` the computer had sent is
 * here, so a thread outside its rows, whose page is read whenever its bot's move, has nothing more to come either.
 */
export function settleIfCurrent(state: PhoneState, thread: number, all = false): void {
  if (!state.connected || state.unheard.includes("bots") || reads(thread)) return;
  const rev = state.bots?.bots.find((bot) => bot.conversation?.number === thread)?.conversation?.rev ?? state.bots?.rows.find((row) => row.number === thread)?.rev;
  if (rev === undefined ? all : rev === state[slotOf(state)]?.page?.row.rev) settleThread(thread);
}

/**
 * All the computer had sent is here: it answered a `ping`, the first of a connection behind its first lists and the one of the app's way
 * back behind what waited on the link that held; or the person came back from another tab of the page. A frame on its own says no such
 * thing, since the next may be right behind it.
 */
export function settleInSight(): void {
  const state = usePhone.getState();
  const talk = talkOf(state);
  if (!talk || !looked()) return;
  if ("thread" in talk) return settleIfCurrent(state, talk.thread, true);
  const { detail } = state;
  if (detail?.seen && !detail.awaits && detail.tab === "conversation" && detail.conversation && detail.conversation !== "none") patch({ detail: { ...detail, ...sinceSeen(detail.seen, detail.conversation) } });
}

/** Whether what is on screen of the open talk is a copy the computer has not answered yet, which the dot beside its title says. */
export const drawsCopy = (state: PhoneState): boolean => {
  const talk = talkOf(state);
  return talk !== null && ("thread" in talk ? state[slotOf(state)]?.copy === true : state.detail?.awaits === "copy");
};

/** An item the computer may since have settled: a question or an approval that waited as the copy was written. */
export const waits = (item: PhoneItem): boolean => (item.kind === "ask" && item.answer === null && !item.replaced) || (item.kind === "approval" && item.state === "waiting");

/** The items of a page as they are drawn: a copy's cards that waited are not. */
export const drawnItems = (page: BotPage): PhoneItem[] => (page.copy ? itemsOf(page).filter((item) => !waits(item)) : itemsOf(page));

/** What stays of a copy before the page the computer sent: from its last card that waited on, read from the computer again when it is pulled to. */
export const settledPrefix = (items: readonly PhoneItem[]): PhoneItem[] => items.slice(items.findLastIndex(waits) + 1);

/** A session's words as its copy is drawn: a call that had not ended as it was written, a question that waited among them, has ended since for all the phone knows. */
export function drawnTalk(conversation: Conversation): Conversation {
  const open = new Map<string, boolean>();
  for (const { update } of conversation.updates) {
    if (update.sessionUpdate === "tool_call") open.set(update.toolCallId, update.status !== "completed" && update.status !== "failed");
    else if (update.sessionUpdate === "tool_call_update" && update.status && open.has(update.toolCallId)) open.set(update.toolCallId, update.status !== "completed" && update.status !== "failed");
  }
  return { ...conversation, updates: conversation.updates.filter(({ update }) => !("toolCallId" in update) || !open.get(update.toolCallId)) };
}
