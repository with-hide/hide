// What a Hide Bot box sends and where (contract B1, B4, B6): a bot's conversation, a thread, or a new thread started from
// one of the conversation's messages. The words, the files and the quote leave the box only once the core took them; a
// refusal keeps them and is said under the box.

import { useState } from "react";
import { refusalText, stageDeskFiles } from "./attachments";
import { postHead } from "./components/desk/post-menu";
import type { DeskAgentId, DeskMention } from "./desk";
import { botBox, EMPTY_BOX, givenBack, startBox, threadBox, type DeskBox, type DeskDraft, type DeskSend, type ThreadStart } from "./deskBoxes";
import { dropTrayFiles, keepSent, moveTray, outgoing, trayFiles, type ComposerTray } from "./deskComposer";
import { deskSendRefusal } from "./deskBox";
import { quotedText } from "./deskQuote";
import { sentStart } from "./deskRoom";
import { callDeskThreads, keptOnRefusal, type AskWay } from "./deskThreadCall";
import { useInterfaceTranslation } from "./i18n/client";
import { sameParts, takenParts } from "./sentParts";
import { STAGE_LOST } from "./resendKey";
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
  // A message's new thread is a single start until taken, definitely refused or explicitly cleared.
  if (typeof call.start === "object") return true;
  return sameParts(sent, draft, ids) && sent.quote === quote && call.continue_with === way.agent
    && (call.start === "new") === !!way.apart && (call.kept?.length ?? 0) === paths.length
    && paths.every((path, index) => path === call.kept?.[index]);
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

export function useTalkSend({ target, tray, agent, onSent }: { target: TalkTarget; tray: ComposerTray; /** The agent's name, for a refusal's words. */ agent: string | null; onSent: (way: SendWay) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const [notice, setNotice] = useState<string | null>(null);
  const [resending, setResending] = useState(false);
  const key = targetBox(target);
  const thread = target.kind === "start" ? null : target.thread;
  const set = useUiStore.getState().setDeskBox;
  const sending = useUiStore((s) => s.deskBoxes[key]?.pending?.waiting ?? false) || resending;
  const kept = useUiStore((s) => s.deskBoxes[key]?.kept ?? NO_KEPT);

  const deliver = async (sent: DeskSend, files: Picked) => {
    const { call } = sent;
    setNotice(null);
    set(key, { pending: { sent, waiting: true } });
    let answer = await callDeskThreads({ send: call });
    if (boxNow(key).pending?.sent !== sent) return;
    // A restart lost the stages. Upload the exact picks of the press once, never the tray as edited meanwhile.
    if (!answer.ok && answer.code === STAGE_LOST && sent.files.length) {
      const originals = sent.files.flatMap((id) => files.filter((file) => file.id === id));
      if (originals.length === sent.files.length) {
        const staged = stage(originals);
        if ("refused" in staged) answer = { ok: false, code: staged.refused };
        else answer = await callDeskThreads({ send: { ...call, stages: staged.stages } });
      }
    }
    const now = boxNow(key);
    if (now.pending?.sent !== sent) return;
    const taken = takenParts(sent, now.draft, trayFiles(key));
    if (!answer.ok) {
      // A refusal names committed files in upload order. Never put a tile back that the operator removed.
      const back = keptOnRefusal(answer);
      const held = back.filter((_, index) => taken.files.includes(sent.files[index]!));
      if (held.length) dropTrayFiles(key, taken.files);
      set(key, {
        pending: answer.code === "socket_closed" ? { sent, waiting: false } : null,
        kept: held.length ? [...now.kept, ...held] : now.kept,
      });
      return setNotice(deskSendRefusal(answer.code, agent, t));
    }

    const left: DeskBox = {
      pending: null,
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
    onSent({ apart: call.start === "new", agent: call.continue_with });
  };

  const send = (words: DeskDraft = boxNow(key).draft, way: SendWay = {}) => {
    const now = boxNow(key);
    if (now.pending?.waiting || resending) return;
    const files = tray.outgoing();
    if (!files) return;
    const out = outgoing(words);
    const said = out.text !== "" || files.length > 0 || now.kept.length > 0;
    if (!said && !way.agent) return;
    const quote = said ? now.quote : null;
    const ids = files.map((file) => file.id);
    const paths = now.kept.map((file) => file.path);
    if (now.pending && retry(now.pending.sent, words, quote, ids, paths, way)) return void deliver(now.pending.sent, files);

    const staged = files.length ? stage(files) : null;
    if (staged && "refused" in staged) return setNotice(refusalText(staged.refused, t));
    const text = quote ? quotedText(quote, postHead(t, i18n.language, quote.who, quote.at_ms), out.text) : out.text;
    const place = target.kind === "thread" ? { thread: target.thread }
      : target.kind === "start" ? { bot: target.bot, start: target.start }
      : way.apart ? { bot: target.bot, start: "new" as const }
      : { bot: target.bot, source: "conversation" as const };
    const call = {
      ...place, intent: crypto.randomUUID(), text, mentions: out.mentions.map(({ kind, id, name }) => ({ kind, id, name })),
      ...(staged ? { stages: staged.stages } : {}), ...(paths.length ? { kept: paths } : {}),
      ...(way.agent ? { continue_with: way.agent } : {}),
    };
    void deliver({ draft: words, quote, files: ids, call }, files);
  };
  /**
   * `다른 에이전트로 이어 가기` (contract, Q-5): agent `next` goes on with what the box holds and what waits (`waiting`). With
   * neither there is nothing to send, so the box keeps the pick and its next message goes with that agent.
   */
  const goOn = (next: DeskAgentId, waiting: boolean) => {
    const files = tray.outgoing();
    if (!waiting && files?.length === 0 && boxNow(key).kept.length === 0 && outgoing(boxNow(key).draft).text === "") {
      setNotice(null);
      return set(key, { next });
    }
    send(undefined, { agent: next });
  };
  /** `다시 시도`: the thread's message `id` again, its files going with it, a refusal said under the box (B34). */
  const again = (message: { id: number; text: string; mentions: readonly DeskMention[] }) => {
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
  return { send, goOn, again, answer, notice, sending, kept: keptTiles };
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
