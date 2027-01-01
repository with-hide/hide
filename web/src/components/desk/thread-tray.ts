// The tray over a Hide Bot thread's box (`ThreadAsks`), as the desktop's room and the phone's thread both draw it (mission-135
// tray-phone): what the thread asks, read or not, until it is answered or folded, the one value its dot reads too
// (with-hide/hide issue 3838), and what the thread still runs; a question press goes to its turn's body, an approval to its card and work to where it started, reading the page before
// while that message is not held, and the conversation lights it (`DeskChat`'s `goTo`). The thread's Views (볼 것) are each
// screen's own list of them, handed to the tray beside this.

import { calledThread } from "../../calledAnswers";
import { useEffect, useMemo, useState } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { deskAskItem, deskAskLine, type AskOf, type DeskAskWords } from "../../ownAsks";
import type { AskLine } from "../open-asks";
import { threadWorkItem, type RunningChild, type RunningItem, type RunningWork } from "./running-work";
import type { SessionFace, TrayRunning } from "./thread-asks";

/** What the thread asks as its page carries it; a session's names its pane where the screen can open it (the desktop). */
export type TrayQuestion = { id: string; since_unix_ms: number; screen?: string; ask: DeskAskWords & { pane_id?: string } } & Omit<AskOf, "ask">;

/** A message of the thread a press can go to: its item and when it was written. */
type Held = { id: number; kind: string; at_ms?: number };

/** Whether the thread's box answers it: the bot's own question or a reply read as one, never Hide's question for using the screen, which only its two choices answer. */
const answerable = (question: TrayQuestion) => (question.ask.kind === "question" || question.ask.kind === "bot") && question.screen === undefined;

const NO_ASK_LINES: readonly AskLine[] = [];

/**
 * The message a question was asked in, which a press goes to: the bot's card, the reply Hide AI read as one, a card that
 * waits; a session's and a mission's are asked elsewhere.
 */
function itemOf(question: TrayQuestion): number | null {
  return question.ask.kind === "session" || question.ask.kind === "mission" ? null : deskAskItem(question.id);
}

/**
 * A question's id stays on its latest reply or question card. Navigation goes to the first reply after the operator
 * last spoke before that item, where the body starts. Without that boundary, read back before choosing a reply;
 * the head is the boundary only once no earlier page remains. A card with no reply yet still goes to its own row.
 * The first post (`head`) stands outside `items`: its body is the first reply the thread holds once no earlier page
 * remains (a record line's source chip naming the turn the first post started, PRD bot-thread-analysis B10).
 */
function questionBody(item: number, items: readonly Held[], more: boolean, head: number | null): number | null {
  const first = head !== null && item === head;
  const asked = first ? -1 : items.findIndex((one) => one.id === item);
  if (asked < 0 && !first) return null;
  let start = asked;
  while (start >= 0 && items[start]!.kind !== "user") start -= 1;
  if (start < 0 && more) return null;
  for (let at = start + 1; at < items.length; at += 1) {
    const one = items[at]!;
    if (one.kind === "user") break;
    if (one.kind === "reply" && calledThread(one) === null) return one.id;
  }
  return item;
}
const NO_GONE: ReadonlySet<string> = new Set();

/**
 * The tray's questions and running work for a thread and where a press on one goes. `head` is the page's first post (null while
 * no page is held) and `items` the messages it holds, `more` whether pages before them exist and `earlier` reads the one before.
 * `folds` is whether `×` puts the question away (the page's `question_folds`); a card that waits and a
 * mission's question stand until answered, while a held question and a session's call fold, and `held`, the question the thread holds under another ask (the page's
 * `held_question`), is listed after it, where `×` folds it. A question a session the thread started asks opens that session (`onSessionAsk`)
 * where the screen can, and nothing where it cannot (the phone, B40); a mission's question opens the mission (`onMission`), or,
 * null, is left to the mission's own card the screen draws over the box (the desktop's `ThreadMissionAsk`), never drawn twice.
 * `onOpen` is a running session's press, `face` how the screen draws one, and `onMissing` hears of a question that names no
 * message.
 */
export function useThreadTray<C extends RunningChild>({ question, folds, held, head, items, more, earlier, reach, work, onSessionAsk, onMission, onOpen, face, onMissing }: {
  question: TrayQuestion | null;
  folds: boolean;
  held: TrayQuestion | null;
  head: { item: number; at_ms: number } | null;
  items: readonly Held[];
  more: boolean;
  earlier: () => void;
  /** Reads straight back to an item, however far; without it a place far back is paged to. */
  reach?: (item: number) => void;
  work: RunningWork<C> | null;
  onSessionAsk?: (pane: string) => void;
  onMission: ((mission: string) => void) | null;
  onOpen: (item: RunningItem<C>) => void;
  face: SessionFace<C>;
  onMissing?: (question: string) => void;
}): { asks: readonly AskLine[]; gone: ReadonlySet<string>; onGo: (ask: AskLine) => void; lit: string | null; running: TrayRunning<C> | null; goTo: { item: number; press: number } | null; onGoEnd: () => void; goItem: (item: number, exact?: boolean) => void } {
  const { t } = useInterfaceTranslation();
  // A mission's question the screen's own card draws is not listed again.
  const first = question && !(question.ask.kind === "mission" && onMission === null) ? question : null;
  const asks = useMemo<readonly AskLine[]>(() => {
    const lines = [
      ...(first ? [{ id: first.id, text: deskAskLine(first, t), at_unix_ms: first.since_unix_ms, untilAnswered: !folds, answeredThere: !answerable(first) }] : []),
      ...(held ? [{ id: held.id, text: deskAskLine(held, t), at_unix_ms: held.since_unix_ms, answeredThere: !answerable(held) }] : []),
    ];
    return lines.length > 0 ? lines : NO_ASK_LINES;
  }, [first, folds, held, t]);
  // Question identity and navigation are separate: bot questions and inferred questions go to their turn's body,
  // approvals to their own card. The tray stays lit while the conversation lights that destination.
  const [seek, setSeek] = useState<{ item: number; press: number; from: string; body: boolean } | null>(null);
  const holds = (item: number) => head !== null && (item === head.item || items.some((one) => one.id === item));
  const go = (item: number, from: string, body = false) => setSeek((now) => ({ item, from, body, press: (now?.press ?? 0) + 1 }));
  const gone = useMemo<ReadonlySet<string>>(() => {
    if (head === null || more) return NO_GONE;
    const lost = [question, held].flatMap((one) => {
      const item = one ? itemOf(one) : null;
      return one && item !== null && !holds(item) ? [one.id] : [];
    });
    return lost.length > 0 ? new Set(lost) : NO_GONE;
  }, [question, held, head, more, items]);
  const onGo = ({ id }: AskLine) => {
    const pressed = [question, held].find((one) => one?.id === id);
    if (!pressed) return;
    if (pressed.ask.kind === "session") {
      if (pressed.ask.pane_id) onSessionAsk?.(pressed.ask.pane_id);
      return;
    }
    if (pressed.ask.kind === "mission") return onMission?.(pressed.ask.mission);
    const item = itemOf(pressed);
    if (item === null) return onMissing?.(pressed.id);
    go(item, pressed.id, pressed.ask.kind === "question" || pressed.ask.kind === "bot");
  };
  // A piece of work pressed is gone to where it started, the newest message written by then (`threadWorkItem`); while
  // none held was, the page before is read in, and past the first page there is nowhere to go.
  const [workSeek, setWorkSeek] = useState<{ since: number; from: string } | null>(null);
  useEffect(() => {
    if (workSeek === null || head === null) return;
    const messages = [{ id: head.item, at_ms: head.at_ms }, ...items.flatMap((item) => ((item.kind === "user" || item.kind === "reply") && item.at_ms !== undefined ? [{ id: item.id, at_ms: item.at_ms }] : []))];
    const at = threadWorkItem(messages, workSeek.since);
    if (at !== null || !more) {
      setWorkSeek(null);
      if (at !== null) go(at, workSeek.from);
      return;
    }
    earlier();
  }, [workSeek, head, items, more, earlier]);
  const lit = seek?.from ?? null;
  const running = useMemo<TrayRunning<C> | null>(() => (work ? {
    work,
    onGo: (item) => { if (item.since !== null) setWorkSeek({ since: item.since, from: item.id }); },
    onOpen,
    canGo: (item) => item.since !== null,
    lit,
    face,
  } : null), [work, onOpen, lit, face]);
  const destination = seek === null ? null : seek.body ? questionBody(seek.item, items, more, head?.item ?? null) : seek.item;
  const seekHeld = destination !== null && holds(destination);
  useEffect(() => {
    if (seek === null || seekHeld) return;
    if (more && reach && !seek.body) reach(seek.item);
    else if (more) earlier();
    else setSeek(null);
  }, [seek, seekHeld, head, items, more, earlier]);
  // A record line's source chip goes to the item its turn answered, the reply that follows it in view (PRD
  // bot-thread-analysis B10), paging back as a question's press does; `exact` goes to the item itself, the message a
  // thread started from (contract B23).
  const goItem = (item: number, exact = false) => go(item, `item:${item}`, !exact);
  return { asks, gone, onGo, lit, running, goTo: seekHeld ? { item: destination!, press: seek!.press } : null, onGoEnd: () => setSeek(null), goItem };
}
