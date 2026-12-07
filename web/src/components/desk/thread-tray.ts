// The tray over a Hide Bot thread's box (`ThreadAsks`), as the desktop's room and the phone's thread both draw it (mission-135
// tray-phone): the thread's one question, read or not, until it is answered or folded, and what the thread still runs; a press
// goes to where it was asked or started, reading the page before while that message is not held, and the conversation lights it
// (`DeskChat`'s `goTo`). The thread's Views (볼 것) are each screen's own list of them, handed to the tray beside this.

import { useEffect, useMemo, useState } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { deskAskItem, deskAskLine, type DeskAskWords } from "../../ownAsks";
import type { AskLine } from "../open-asks";
import { threadWorkItem, type RunningChild, type RunningItem, type RunningWork } from "./running-work";
import type { SessionFace, TrayRunning } from "./thread-asks";

/** The thread's question as its page carries it; a session's names its pane where the screen can open it (the desktop). */
export type TrayQuestion = { id: string; since_unix_ms: number; ask: DeskAskWords & { pane_id?: string } };

/** A message of the thread a press can go to: its item and when it was written. */
type Held = { id: number; kind: string; at_ms?: number };

const NO_ASK_LINES: readonly AskLine[] = [];
const NO_GONE: ReadonlySet<string> = new Set();

/**
 * The tray's questions and running work for a thread and where a press on one goes. `head` is the page's first post (null while
 * no page is held) and `items` the messages it holds, `more` whether pages before them exist and `earlier` reads the one before.
 * A question a session the thread started asks opens that session (`onSessionAsk`) where the screen can, and nothing where it
 * cannot (the phone, B40); `onOpen` is a running session's press, `face` how the screen draws one, and `onMissing` hears of a
 * question that names no message.
 */
export function useThreadTray<C extends RunningChild>({ question, head, items, more, earlier, work, onSessionAsk, onOpen, face, onMissing }: {
  question: TrayQuestion | null;
  head: { item: number; at_ms: number } | null;
  items: readonly Held[];
  more: boolean;
  earlier: () => void;
  work: RunningWork<C> | null;
  onSessionAsk?: (pane: string) => void;
  onOpen: (item: RunningItem<C>) => void;
  face: SessionFace<C>;
  onMissing?: (question: string) => void;
}): { asks: readonly AskLine[]; gone: ReadonlySet<string>; onGo: () => void; lit: string | null; running: TrayRunning<C> | null; goTo: { item: number; press: number } | null; onGoEnd: () => void } {
  const { t } = useInterfaceTranslation();
  const asks = useMemo<readonly AskLine[]>(() => (question ? [{ id: question.id, text: deskAskLine(question, t), at_unix_ms: question.since_unix_ms }] : NO_ASK_LINES), [question, t]);
  // Pressed, a question is gone to by its item, its card or the reply Hide AI read as one, as a session's tray goes to
  // its message, and its tray row stays lit until the conversation has lit the item (`DeskChat`'s `goTo`): while the
  // item is not held, the page before is read in, and with no page left the question is gone (`대화에 없음`).
  const [seek, setSeek] = useState<{ item: number; press: number; from: string } | null>(null);
  const holds = (item: number) => head !== null && (item === head.item || items.some((one) => one.id === item));
  const go = (item: number, from: string) => setSeek((now) => ({ item, from, press: (now?.press ?? 0) + 1 }));
  const questionItem = question && question.ask.kind !== "session" ? deskAskItem(question.id) : null;
  const gone = useMemo<ReadonlySet<string>>(() => (question && questionItem !== null && head !== null && !more && !holds(questionItem) ? new Set([question.id]) : NO_GONE), [question, questionItem, head, more, items]);
  const onGo = () => {
    if (!question) return;
    if (question.ask.kind === "session") {
      if (question.ask.pane_id) onSessionAsk?.(question.ask.pane_id);
      return;
    }
    if (questionItem === null) return onMissing?.(question.id);
    go(questionItem, question.id);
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
  const seekHeld = seek !== null && holds(seek.item);
  useEffect(() => {
    if (seek === null || seekHeld) return;
    if (more) earlier();
    else setSeek(null);
  }, [seek, seekHeld, more, earlier]);
  return { asks, gone, onGo, lit, running, goTo: seekHeld ? seek : null, onGoEnd: () => setSeek(null) };
}
