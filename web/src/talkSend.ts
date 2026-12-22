// What a Hide Bot box sends and where (contract B1, B4, B6): a bot's conversation, a thread, or a new thread started from
// one of the conversation's messages. The words, the files and the quote leave the box only once the core took them; a
// refusal keeps them and is said under the box.

import { useEffect, useRef, useState } from "react";
import { refusalText, stageDeskFiles } from "./attachments";
import { answeredElsewhere, withQuote } from "./components/desk/post-menu";
import type { DeskAgentId, DeskMention } from "./desk";
import { botBox, EMPTY_BOX, givenBack, isStartBox, startBox, threadBox, type DeskBox, type DeskDraft, type DeskSend, type ThreadStart } from "./deskBoxes";
import { dropTrayFiles, keepSent, moveTray, outgoing, trayFiles, type ComposerTray } from "./deskComposer";
import { deskSendRefusal } from "./deskBox";
import { botTalkOn } from "./botTalk";
import { answeredThread } from "./deskQuote";
import { sentStart } from "./deskRoom";
import { callDeskThreads, keptOnRefusal, type AskWay, type CallAnswer } from "./deskThreadCall";
import { useInterfaceTranslation } from "./i18n/client";
import { sameParts, takenParts } from "./sentParts";
import { STAGE_LOST } from "./resendKey";
import type { DeskAttachment } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

/** Where a box's words go: bot `bot`'s conversation, thread `thread`, or a new thread of that bot from message `start`. */
export type TalkTarget = { kind: "conversation"; bot: string; thread: number | null } | { kind: "thread"; thread: number } | { kind: "start"; bot: string; start: ThreadStart };

/** The box a target's words are kept in (`deskBoxes.ts`). */
export function targetBox(target: TalkTarget): string {
  switch (target.kind) {
    case "conversation":
      return botBox(target.bot);
    case "thread":
      return threadBox(target.thread);
    case "start":
      return startBox(target.start);
  }
}

/**
 * How a send differs from ↵: `apart` goes straight into a new thread (⌘↵ in the conversation's box, B4), `agent` goes on
 * with another agent where the conversation's or the thread's own is blocked (Q-5), `spoken` is talk mode's turn: its
 * words alone, none of the box's files, quote or kept files, marked spoken where the core keeps the mark
 * (`desk.spoken_posts`; an older core would refuse the field, so there it goes unmarked).
 */
export type SendWay = { apart?: boolean; agent?: DeskAgentId; spoken?: boolean };

const boxNow = (key: string) => useUiStore.getState().deskBoxes[key] ?? EMPTY_BOX;
const NO_KEPT: readonly DeskAttachment[] = [];
type Picked = NonNullable<ReturnType<ComposerTray["outgoing"]>>;

/** The tray owns the bytes. A retry after a disconnect can name the original stages even when their tiles are gone. */
function stage(files: Picked) {
  const staged = stageDeskFiles(files.map(({ name, bytes }) => ({ name, bytes })));
  if (!staged) return { refused: "forward_failed" };
  if ("refused" in staged) return staged;
  files.forEach((file, index) => keepSent(staged.stages[index]!, file.name, file.image));
  return staged;
}

/** One message per key. The daemon may answer from its cache without asking the core about this send again. */
function retry(sent: DeskSend, draft: DeskDraft, quote: DeskBox["quote"], ids: string[], paths: string[], way: SendWay) {
  const { call } = sent;
  return sameParts(sent, draft, ids) && sent.quote === quote && call.continue_with === way.agent
    && (call.start === "new") === (!!way.apart || (call.to?.length ?? 0) > 0) && (call.kept?.length ?? 0) === paths.length
    && paths.every((path, index) => path === call.kept?.[index]) && (call.spoken === true) === marksSpoken(way);
}

/** Whether a send marks its words spoken: a talk turn, to a core that keeps the mark. */
function marksSpoken(way: SendWay): boolean {
  return way.spoken === true && useShellStore.getState().desk?.spoken_posts === true;
}

/** A thread may already have a reply in this window when its start is acknowledged. */
function joinReply(there: DeskBox, left: DeskBox): DeskBox {
  if (there === EMPTY_BOX) return left;
  const draft = !left.draft.text ? there.draft : !there.draft.text ? left.draft : givenBack(there.draft, left.draft, "after");
  return {
    ...there, draft, caret: there.draft.text ? there.caret : left.caret, quote: there.quote ?? left.quote,
    kept: [...there.kept, ...left.kept.filter((file) => !there.kept.some((one) => one.path === file.path))],
  };
}

export function useTalkSend({ target, tray, agent, last = null, onSent }: { target: TalkTarget; /** The newest item its conversation holds, which an answer sent elsewhere from it stands after. */ last?: number | null; tray: ComposerTray; /** The agent's name, for a refusal's words. */ agent: string | null; onSent: (way: SendWay) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const [notice, setNotice] = useState<string | null>(null);
  const [resending, setResending] = useState(false);
  const key = targetBox(target);
  const lastItem = useRef(last);
  lastItem.current = last;
  const thread = target.kind === "start" ? null : target.thread;
  const set = useUiStore.getState().setDeskBox;
  const sending = useUiStore((s) => s.deskBoxes[key]?.pending?.waiting ?? false) || resending;
  const kept = useUiStore((s) => s.deskBoxes[key]?.kept ?? NO_KEPT);

  const refusal = useUiStore((s) => s.deskBoxes[key]?.refusal);
  // B6: emptying a start and leaving it ends even an unanswered press. Its accepted thread can still arrive as a row. The
  // agent picked for its next message is a choice, not a word, and waits there for it.
  useEffect(() => () => {
    if (!isStartBox(key)) return;
    const now = boxNow(key);
    if (!now.draft.text.trim() && !now.quote && !now.kept.length && !trayFiles(key).length) set(key, { ...EMPTY_BOX, next: now.next });
  }, [key, set]);

  const settle = (sent: DeskSend, answer: CallAnswer<{ thread: number }>, uncertain: boolean) => {
    const { call } = sent;
    const now = boxNow(key);
    if (now.pending?.sent !== sent) return;
    const taken = takenParts(sent, now.draft, trayFiles(key));
    if (!answer.ok) {
      // A refusal names committed files in upload order. Never put a tile back that the operator removed.
      const back = uncertain ? [] : keptOnRefusal(answer);
      const held = back.filter((_, index) => taken.files.includes(sent.files[index]!));
      if (held.length) dropTrayFiles(key, taken.files);
      set(key, {
        pending: uncertain ? { sent, waiting: false } : null,
        refusal: uncertain ? "uncertain" : answer.code,
        kept: held.length ? [...now.kept, ...held] : now.kept,
      });
      return;
    }

    const left: DeskBox = {
      pending: null, refusal: null,
      draft: taken.draft ? EMPTY_BOX.draft : now.draft,
      caret: taken.draft ? null : now.caret,
      quote: now.quote === sent.quote ? null : now.quote,
      kept: now.kept.filter((one) => !call.kept?.includes(one.path)),
      next: now.next === call.continue_with ? null : now.next,
    };
    dropTrayFiles(key, taken.files);
    if (target.kind === "start") {
      const to = threadBox(answer.value.thread);
      set(key, EMPTY_BOX);
      set(to, joinReply(boxNow(to), left));
      moveTray(key, to);
      useUiStore.getState().setDeskRoom((room) => sentStart(room, target.start, answer.value.thread));
    } else set(key, left);
    if (sent.quote && call.thread !== undefined && call.thread === answeredThread(sent.quote)) useUiStore.getState().noteAnswered({ box: key, thread: call.thread, text: answeredElsewhere(sent.quote, t, outgoing(sent.draft).text), mentions: call.mentions, after: lastItem.current });
    onSent({ apart: call.start === "new", agent: call.continue_with });
  };

  /** Whether the core took it. */
  const deliver = async (sent: DeskSend, files: Picked, retrying: boolean): Promise<boolean> => {
    const { call } = sent;
    setNotice(null);
    set(key, { pending: { sent, waiting: true }, refusal: null });
    let answer = await callDeskThreads({ send: call });
    if (boxNow(key).pending?.sent !== sent) return false;
    // A restart lost the stages. Upload the exact picks of the press once, never the tray as edited meanwhile.
    if (!answer.ok && answer.code === STAGE_LOST && sent.files.length) {
      const originals = sent.files.flatMap((id) => files.filter((file) => file.id === id));
      if (originals.length === sent.files.length) {
        const staged = stage(originals);
        if ("refused" in staged) answer = { ok: false, code: staged.refused };
        else answer = await callDeskThreads({ send: { ...call, stages: staged.stages } });
      }
    }
    // Failure to dispatch a retry tells us nothing about the earlier press.
    settle(sent, answer, !answer.ok && (answer.code === "socket_closed" || (retrying && answer.code === "not_connected")));
    return answer.ok;
  };

  /** Sends `words` the way `way` says; whether the core took them (false for a send that did not go). */
  const send = async (words: DeskDraft = boxNow(key).draft, asked: SendWay = {}): Promise<boolean> => {
    const now = boxNow(key);
    // An answer to another thread's question goes there whichever key sent it, on that thread's own agent.
    const answers = asked.spoken ? null : answeredThread(now.quote);
    const way = answers === null ? asked : {};
    if (now.pending?.waiting || resending) return false;
    // A spoken turn is its words alone: the box's files, quote and kept files stay for the person's own send.
    const files = way.spoken ? [] : tray.outgoing();
    if (!files) return false;
    const out = outgoing(words);
    const kept = way.spoken ? [] : now.kept;
    const said = out.text !== "" || files.length > 0 || kept.length > 0;
    if (!said && !way.agent) return false;
    const quote = said && !way.spoken ? now.quote : null;
    const ids = files.map((file) => file.id);
    const paths = kept.map((file) => file.path);
    const previous = now.pending?.sent;
    if (previous && retry(previous, words, quote, ids, paths, way)) return deliver(previous, files, true);
    if (previous && target.kind === "start") {
      // Ask only for the receipt. desk_sent_before answers an existing intent before validating an empty message.
      // Only the empty-message refusal proves the key was unused. Nothing else permits sending the edited draft.
      const { bot, start, intent } = previous.call;
      setNotice(null);
      set(key, { pending: { sent: previous, waiting: true }, refusal: null });
      const receipt = await callDeskThreads({ send: { bot, start, intent, text: "", mentions: [] } });
      if (boxNow(key).pending?.sent !== previous) return false;
      if (receipt.ok || receipt.code !== "message_size") {
        settle(previous, receipt, true);
        return receipt.ok;
      }
      set(key, { pending: null });
    }

    const staged = files.length ? stage(files) : null;
    if (staged && "refused" in staged) {
      setNotice(refusalText(staged.refused, t));
      return false;
    }
    const text = quote ? withQuote(quote, t, i18n.language, out.text) : out.text;
    // The bots picked with `@`, by id, only to a core that takes them (PRD bot-to-bot-talk 3); an older one would refuse the field.
    const to = out.to.length > 0 && botTalkOn(useShellStore.getState().desk) ? out.to : [];
    // In a room, a message calling another bot opens a new thread under it that bot leads, as ⌘↵ opens one.
    const place = answers !== null ? { thread: answers }
      : target.kind === "thread" ? { thread: target.thread }
      : target.kind === "start" ? { bot: target.bot, start: target.start }
      : way.apart || to.length > 0 ? { bot: target.bot, start: "new" as const }
      : { bot: target.bot, source: "conversation" as const };
    const call = {
      ...place, intent: crypto.randomUUID(), text, mentions: out.mentions.map(({ kind, id, name }) => ({ kind, id, name })),
      ...(staged ? { stages: staged.stages } : {}), ...(paths.length ? { kept: paths } : {}),
      ...(way.agent ? { continue_with: way.agent } : {}),
      ...(marksSpoken(way) ? { spoken: true } : {}),
      ...(to.length > 0 ? { to } : {}),
      // The card its words answer, so of several standing over the box they answer this one alone.
      ...(quote?.card !== undefined ? { ask: quote.card, way: "direct" as const } : {}),
    };
    return deliver({ draft: words, quote, files: ids, call }, files, false);
  };
  /**
   * Talk mode's turn (docs/ui-behavior/voice-input.md, Talk mode): its words alone, marked spoken; `later` while the
   * box's last send is still on its way, which talk holds and offers again.
   */
  const talk = async (text: string): Promise<"taken" | "refused" | "later"> => {
    if (boxNow(key).pending?.waiting || resending) return "later";
    return (await send({ text, mentions: [] }, { spoken: true })) ? "taken" : "refused";
  };
  /**
   * `다른 에이전트로 이어 가기` (contract, Q-5): agent `next` goes on with what the box holds and what waits (`waiting`). With
   * neither there is nothing to send, so the box keeps the pick and its next message goes with that agent.
   */
  const goOn = (next: DeskAgentId, waiting: boolean) => {
    const files = tray.outgoing();
    const now = boxNow(key);
    if (!files || now.pending?.waiting || resending || (!waiting && !files.length && !now.kept.length && !outgoing(now.draft).text)) {
      setNotice(null);
      return set(key, { next, refusal: null });
    }
    void send(undefined, { agent: next });
  };
  /** `다시 시도`: the thread's message `id` again, its files and its 🎤 going with it, a refusal said under the box (B34). */
  const again = (message: { id: number; text: string; mentions: readonly DeskMention[]; spoken?: boolean }) => {
    if (thread === null || sending) return;
    setNotice(null);
    setResending(true);
    void sendAgain(thread, message).then((code) => {
      setResending(false);
      if (code !== null) setNotice(deskSendRefusal(code, agent, t));
    });
  };
  /**
   * The operator's answer to the bot's question card `card` (PRD Hide Bot 2 B18, B46): a reply of these words alone,
   * so the box's words and files stay. It names the card, so a card a newer question replaced, or one answered from
   * another screen, answers nothing; a refusal is said under the box and the card can be answered again.
   */
  const answer = (card: number, text: string, way: AskWay): Promise<boolean> => {
    if (thread === null) return Promise.resolve(false);
    setNotice(null);
    return callDeskThreads({ send: { thread, text, mentions: [], ask: card, way } }).then((answered) => {
      if (!answered.ok) setNotice(deskSendRefusal(answered.code, agent, t));
      return answered.ok;
    });
  };
  /** The kept files as the box's tiles draw them, each with its ✕. */
  const keptTiles = kept.map((file) => ({ name: file.name, path: file.path, size: file.bytes, onRemove: () => set(key, { kept: boxNow(key).kept.filter((one) => one.path !== file.path) }) }));
  const refused = refusal === "uncertain" ? t("desk.queue.failure.uncertain") : refusal ? deskSendRefusal(refusal, agent, t) : null;
  return { send, talk, goOn, again, answer, notice: notice ?? refused, sending, kept: keptTiles };
}

/** A thread's message sent again as it was, its 🎤 too; the refusal's code, or null once taken. */
function sendAgain(thread: number, message: { id: number; text: string; mentions: readonly DeskMention[]; spoken?: boolean }): Promise<string | null> {
  const spoken = marksSpoken({ spoken: message.spoken === true });
  return callDeskThreads({ send: { thread, text: message.text, mentions: message.mentions.map(({ kind, id, name }) => ({ kind, id, name })), again: message.id, ...(spoken ? { spoken: true } : {}) } }).then((answer) => (answer.ok ? null : answer.code));
}

/**
 * `다시 시도` on a thread's line (contract B14), where its messages are not at hand: the last message the operator sent it,
 * or its first, is read and sent again in place. The refusal's code, or null once taken.
 */
export async function retryThread(thread: number): Promise<string | null> {
  const page = await callDeskThreads({ read: { thread } });
  if (!page.ok) return page.code;
  const last = [...page.value.items].reverse().find((item) => item.kind === "user");
  return sendAgain(thread, last?.kind === "user" ? last : { id: page.value.head.item, text: page.value.head.text, mentions: page.value.head.mentions });
}

/**
 * `취소` on a thread still waiting for a seat (contract, Q-20): one the operator opened from a message comes back as that
 * message's new thread not sent yet, its words, chips and files with it; one the bot opened is gone. False when it had
 * already started.
 */
export async function cancelThread(thread: number, start: ThreadStart | null): Promise<string | null> {
  const answer = await callDeskThreads({ cancel: { thread } });
  if (!answer.ok) return answer.code;
  if (start) {
    const key = startBox(start);
    const now = boxNow(key);
    useUiStore.getState().setDeskBox(key, { draft: givenBack(now.draft, answer.value, "after"), kept: [...now.kept, ...answer.value.kept] });
  }
  return null;
}
