// What a Hide Bot box sends and where (contract B1, B4, B6): a bot's conversation, a thread, or a new thread started from
// one of the conversation's messages. The words, the files and the quote leave the box only once the core took them; a
// refusal keeps them and is said under the box.

import { useState } from "react";
import { refusalText, stageDeskFiles } from "./attachments";
import { postHead } from "./components/desk/post-menu";
import type { DeskAgentId, DeskMention } from "./desk";
import { botBox, EMPTY_BOX, givenBack, startBox, threadBox, type DeskDraft, type ThreadStart } from "./deskBoxes";
import { keepSent, moveTray, outgoing, type ComposerTray } from "./deskComposer";
import { deskSendRefusal } from "./deskBox";
import { quotedText } from "./deskQuote";
import { sentStart } from "./deskRoom";
import { callDeskThreads, keptOnRefusal, type AskWay } from "./deskThreadCall";
import { useInterfaceTranslation } from "./i18n/client";
import { resendKey, STAGE_LOST } from "./resendKey";
import type { DeskAttachment } from "./snapshot";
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

/** How a send differs from ↵: `apart` goes straight into a new thread (⌘↵ in the conversation's box, B4), `agent` goes on with another agent where the conversation's or the thread's own is blocked (Q-5). */
export type SendWay = { apart?: boolean; agent?: DeskAgentId };

/**
 * What each new thread's key was first sent with and not yet answered, while the window lives: a send whose answer was
 * lost goes again under its key, and the core answers a key it took with the thread it made then, whatever the later
 * send carries. Kept as first sent however often it goes again, and dropped once answered or the box is cleared, so a
 * later send that carries anything else is checked against the thread it opened (`useTalkSend`).
 */
const firstSent = new Map<string, string>();
/** The key's first send is no longer unanswered: the box was cleared (`지우기`). */
export const forgetFirstSent = (intent: string) => firstSent.delete(intent);

const boxNow = (key: string) => useUiStore.getState().deskBoxes[key] ?? EMPTY_BOX;
const NO_KEPT: readonly DeskAttachment[] = [];

export function useTalkSend({ target, tray, agent, onSent }: { target: TalkTarget; tray: ComposerTray; /** The agent's name, for a refusal's words. */ agent: string | null; onSent: (way: SendWay) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const [notice, setNotice] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const key = targetBox(target);
  const thread = target.kind === "start" ? null : target.thread;
  const set = useUiStore.getState().setDeskBox;
  // The files Hide holds for this box until it sends them (B24): a message taken back, or a refused send's it already took.
  const kept = useUiStore((s) => s.deskBoxes[key]?.kept ?? NO_KEPT);
  // A message's key (B52): the same one sent again, after a lost answer or a staging hided emptied, is taken once. A new
  // thread's is its box's own, so it makes one thread however often it is sent and wherever it is sent from.
  const [postKey] = useState(resendKey);
  const intentOf = (what: string) => {
    if (target.kind !== "start") return postKey.of(what);
    const held = boxNow(key).intent ?? crypto.randomUUID();
    set(key, { intent: held });
    return held;
  };
  const send = (words: DeskDraft = boxNow(key).draft, way: SendWay = {}, restaged = false) => {
    if (sending && !restaged) return;
    const out = outgoing(words);
    const files = tray.outgoing();
    // Going on with another agent needs no words: the message that waits goes (Q-5).
    if (!files || (!out.text && files.length === 0 && kept.length === 0 && !way.agent)) return;
    const staged = files.length > 0 ? stageDeskFiles(files.map(({ name, bytes }) => ({ name, bytes }))) : null;
    if (staged && "refused" in staged) return setNotice(refusalText(staged.refused, t));
    if (files.length > 0 && !staged) return setNotice(refusalText("forward_failed", t));
    // The pictures this window sent stay drawn on their message while the page lives.
    if (staged) files.forEach((file, index) => keepSent(staged.stages[index]!, file.name, file.image));
    setNotice(null);
    setSending(true);
    const sentKept = kept.map((file) => file.path);
    // Going on with an agent alone leaves the quote for the words it is for.
    const said = out.text !== "" || files.length > 0 || kept.length > 0;
    // A quote goes as Markdown ahead of the words (PRD Hide Bot 2 D-29, B14): a reply's of its thread's post, the conversation's of one of its messages or of a thread (`인용해 말하기`).
    const quote = said ? boxNow(key).quote : null;
    const text = quote ? quotedText(quote, postHead(t, i18n.language, quote.who, quote.at_ms), out.text) : out.text;
    const call = { text, mentions: out.mentions.map(({ kind, id, name }) => ({ kind, id, name })), ...(staged ? { stages: staged.stages } : {}), ...(sentKept.length ? { kept: sentKept } : {}) };
    const carried = JSON.stringify({ key, text, mentions: call.mentions, files: files.map((file) => file.id), kept: sentKept, way });
    const intent = target.kind === "thread" && !way.agent ? null : intentOf(carried);
    // Sent before under this key with anything else: the thread the core answers with may hold that, not this.
    const edited = target.kind === "start" && intent !== null && firstSent.has(intent) && firstSent.get(intent) !== carried;
    if (target.kind === "start" && intent !== null && !firstSent.has(intent)) firstSent.set(intent, carried);
    const place = target.kind === "thread"
      ? { thread: target.thread, ...(way.agent ? { continue_with: way.agent, intent: intent! } : {}) }
      : target.kind === "start"
        ? { bot: target.bot, start: target.start, intent: intent! }
        : way.apart
          ? { bot: target.bot, start: "new" as const, intent: intent! }
          : { bot: target.bot, source: "conversation" as const, intent: intent!, ...(way.agent ? { continue_with: way.agent } : {}) };
    void callDeskThreads({ send: { ...call, ...place } }).then(async (answer) => {
      setSending(false);
      // Hided let its staging go (a restart): the same files are staged again and go with the same key, once.
      if (!answer.ok && answer.code === STAGE_LOST && files.length > 0 && !restaged) return send(words, way, true);
      const now = boxNow(key);
      if (!answer.ok) {
        // Files hided took before the refusal stay with the box as kept ones, no longer as uploads to send again.
        const back = keptOnRefusal(answer);
        if (back.length > 0) {
          files.forEach((file) => tray.remove(file.id));
          set(key, { kept: [...now.kept.filter((one) => !back.some((file) => file.path === one.path)), ...back] });
        }
        return setNotice(deskSendRefusal(answer.code, agent, t));
      }
      postKey.taken();
      if (target.kind === "start") {
        firstSent.delete(intent!);
        // The thread may hold what was sent first: unless it opens with all of this send, nothing of the box is known
        // to be taken, so the box as it is now, words typed meanwhile, quote and files with it, becomes the thread's.
        if (edited && !(await opensWith(answer.value.thread, { text, mentions: call.mentions, files: [...files.map((file) => file.name), ...kept.map((file) => file.name)] }))) {
          const latest = boxNow(key);
          set(key, { ...EMPTY_BOX });
          set(threadBox(answer.value.thread), { draft: latest.draft, quote: latest.quote, kept: latest.kept, caret: latest.caret });
          moveTray(key, threadBox(answer.value.thread));
          useUiStore.getState().setDeskRoom((room) => sentStart(room, target.start, answer.value.thread));
          return onSent(way);
        }
      }
      files.forEach((file) => tray.remove(file.id));
      // Words typed while the message was on its way stay in the box, and so does a quote picked since.
      const left = {
        draft: outgoing(now.draft).text === out.text ? EMPTY_BOX.draft : now.draft,
        quote: now.quote === quote ? null : now.quote,
        kept: now.kept.filter((one) => !sentKept.includes(one.path)),
        caret: now.caret,
        next: null,
      };
      if (target.kind === "start") {
        // The box is the new thread's from now on, whatever was written in it meanwhile.
        set(key, { ...EMPTY_BOX });
        set(threadBox(answer.value.thread), left);
        moveTray(key, threadBox(answer.value.thread));
        useUiStore.getState().setDeskRoom((room) => sentStart(room, target.start, answer.value.thread));
      } else set(key, left);
      onSent(way);
    });
  };
  /**
   * `다른 에이전트로 이어 가기` (contract, Q-5): agent `next` goes on with what the box holds and what waits (`waiting`). With
   * neither there is nothing to send, so the box keeps the pick and its next message goes with that agent.
   */
  const goOn = (next: DeskAgentId, waiting: boolean) => {
    const files = tray.outgoing();
    if (!waiting && files?.length === 0 && kept.length === 0 && outgoing(boxNow(key).draft).text === "") {
      setNotice(null);
      return set(key, { next });
    }
    send(undefined, { agent: next });
  };
  /** `다시 시도`: the thread's message `id` again, its files going with it, a refusal said under the box (B34). */
  const again = (message: { id: number; text: string; mentions: readonly DeskMention[] }) => {
    if (thread === null || sending) return;
    setNotice(null);
    setSending(true);
    void sendAgain(thread, message).then((code) => {
      setSending(false);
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
  return { send, goOn, again, answer, notice, sending, kept: keptTiles };
}

/** Whether thread `thread` opens with all a send carried, its words, chips and files, as its page's head has them; false when it cannot be read. */
async function opensWith(thread: number, sent: { text: string; mentions: readonly { id: string }[]; files: readonly string[] }): Promise<boolean> {
  const page = await callDeskThreads({ read: { thread } });
  if (!page.ok) return false;
  const { head } = page.value;
  const same = (a: readonly string[], b: readonly string[]) => a.length === b.length && [...a].sort().every((one, index) => one === [...b].sort()[index]);
  return head.text.trim() === sent.text.trim() && same(head.mentions.map((one) => one.id), sent.mentions.map((one) => one.id)) && same(head.attachments.map((one) => one.name), sent.files);
}

/** A thread's message sent again as it was; the refusal's code, or null once taken. */
function sendAgain(thread: number, message: { id: number; text: string; mentions: readonly DeskMention[] }): Promise<string | null> {
  return callDeskThreads({ send: { thread, text: message.text, mentions: message.mentions.map(({ kind, id, name }) => ({ kind, id, name })), again: message.id } }).then((answer) => (answer.ok ? null : answer.code));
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
