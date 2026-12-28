// Hide Bot's threads read and posted apart from the snapshot (PRD
// hide-bot-threads D-02, B15, B24, B46): one `desk_thread_call` per call,
// answered by one `desk_thread_result` frame to this window alone. A row's
// `rev` in the `desk_threads` section says when a thread the window holds
// is to be read again; a reply being written comes through `desk_live`.

import type { DeskAgentId, DeskAttachment, DeskBotLook, DeskMention, DeskThreadCancelled, DeskThreadListPage, DeskThreadPage, DeskThreadsPage, DeskThreadsRead, DeskThreadsSearch, DeskThreadStart, DeskThreadStopped } from "./snapshot";
import type { DeskSelection } from "./desk";
import { type CallAnswer, windowCalls } from "./windowCall";

/** How a bot's question card was answered (PRD Hide Bot 2 B52): a choice pressed, or the operator's own words. */
export type AskWay = "choice" | "direct";

/**
 * A call on the threads, exactly one kind. `stages` are the box's staged uploads, committed by hided only once the core
 * admitted the message; `kept` the paths a cancelled post gave back; `intent` keys a new post, so one sent again makes
 * one thread (B52). `source` sends to the bot's one conversation from that place and names no thread, `context` reaches
 * its agent alone after the words, and `open` brings this machine's windows forward on its thread once taken
 * (mission-156, the small window's ⌘Enter).
 */
export type DeskThreadCall =
  | { send: { thread?: number; bot?: string; text: string; mentions: DeskMention[]; stages?: string[]; kept?: string[]; again?: number; ask?: number; intent?: string; way?: AskWay; /** A thread's question answered in its bot's main conversation, which is told what comes of it; left out, the thread keeps it. */ from_conversation?: boolean; source?: "hotkey" | "conversation"; start?: DeskThreadStart; continue_with?: DeskAgentId; context?: string; picked?: { app: string; pid: number; window_id: string; title: string }; pick?: DeskSelection; open?: boolean; new_conversation?: boolean; /** Talk mode's turn, sent only to a core whose `desk.spoken_posts` says it keeps it. */ spoken?: boolean; /** The bots the person picked with `@`, by id: in a room a new thread led by the first, in a thread each of them, its lead or its guest or a bot brought in as its guest; sent only to a core whose `desk.bot_talk` says so. */ to?: string[] } }
  /** This machine's windows come forward on thread `thread` with nothing sent (the small window's ⌘Enter on an empty box). */
  | { open: { thread: number } }
  /** `through` reaches back at least to that item, a find's hit on an older page (`DeskThreadRead`). */
  | { read: { thread: number; before?: number; through?: number; after?: number } | { pane: string; before?: number } }
  /** `through` reaches back at least to that thread number, a find's hit on an older post. */
  | { list: { before: number; bot?: string; through?: number } }
  /** One bot's threads by when each last moved, or those `find` names (contract B17, B20; `useThreadPages.ts`). */
  | { threads: DeskThreadsRead }
  /** A turn of a list is over: what it still has the core reading is wanted no more. */
  | { threads_stop: DeskThreadsSearch }
  | { cancel: { thread: number } }
  /** ■ on the thread's turn; it answers the message given back when the agent had done nothing but think. */
  | { stop: { thread: number } }
  /** The words ■ gave back stand in this window's box, so message `item` may leave the thread; said twice it changes nothing. */
  | { stop_taken: { thread: number; item: number } }
  /**
   * `스레드 지우기…`: the thread and its conversation go for good; the sessions it started run on as the operator's,
   * or with `end_sessions` (`세션도 끝내기`) the ones its row's `ending` lists end in the same call (issue 3784).
   */
  | { delete: { thread: number; end_sessions?: boolean } }
  /** Which of `threads` have no thread now, at most `DESK_THREAD_GONE_MAX` a call (review round 3, C3). */
  | { gone: { threads: number[] } }
  /** `새 주제로 시작` in a bot room's `⋯` (mission-163): the room's next message starts a new topic; absent bot is the default one. */
  | { topic: { bot?: string } }
  | { bot_create: DeskBotEdit }
  | { bot_edit: DeskBotEdit & { id: string } }
  | { bot_delete: { id: string } }
  /** `3번 더` on a talk's last question (PRD bot-to-bot-talk 4): three more calls, the call the count stopped goes and the question closes as answered; sent only to a core whose `desk.bot_talk` says so, refused `desk_talk_not_out` when its talk has calls left. */
  | { talk_more: { thread: number } }
  /** `지금 전달` on waiting message `id`, one its page says is `deliverable`: the turn that runs reads it (with-hide/hide issue 4185). */
  | { deliver: { thread: number; id: number } }
  /** `다시 시도` on a thread: its last message goes again as whoever wrote it. `since`, a check's `since_unix_ms`, names the stop, so sent again after it went it sends nothing. */
  | { retry: { thread: number; since?: number } };

/**
 * A bot's settings as a window sends them (PRD Hide Bot 2 B4, B6, B8, B9): each field named is set and each left out
 * stays; `look: null` reads the face from the name again, `photo` is the stage of a picture the window uploaded, and
 * `project: null` clears it. `intent` keys a create, so one sent again makes no second bot.
 */
export type DeskBotEdit = {
  name?: string;
  look?: DeskBotLook | null;
  photo?: string;
  agent?: DeskAgentId | null;
  model?: string | null;
  effort?: string | null;
  /** The agent's profile by id, `default` or null for its built-in one (mission-132). */
  profile?: string | null;
  project?: string | null;
  words?: string;
  /** How it answers; empty is the default alone. */
  answer_style?: string;
  memory?: boolean;
  /** How many times bots may call each other in a talk of its room, 0 to 20 (PRD bot-to-bot-talk); past 20 refused `desk_bot_talk_limit`. */
  talk_limit?: number;
  intent?: string;
};

type Answer<C> = C extends { send: unknown } | { open: unknown }
  ? { thread: number }
  : C extends { read: unknown }
    ? DeskThreadPage
    : C extends { list: unknown }
      ? DeskThreadListPage
      : C extends { threads: unknown }
      ? DeskThreadsPage
      : C extends { threads_stop: unknown }
      ? Record<string, never>
      : C extends { cancel: unknown }
        ? DeskThreadCancelled
        : C extends { stop: unknown }
        ? DeskThreadStopped
        : C extends { delete: unknown } | { stop_taken: unknown } | { topic: unknown } | { deliver: unknown } | { talk_more: unknown } | { retry: unknown }
          ? { thread: number }
          : C extends { gone: unknown }
          ? { gone: number[] }
          : C extends { bot_delete: unknown }
          ? { bot: string }
          : { bot: string };

export type { CallAnswer } from "./windowCall";

/** Thread numbers one `gone` call asks about at most (`DESK_THREAD_GONE_MAX` in hide-core). */
export const DESK_THREAD_GONE_MAX = 100;

const calls = windowCalls("desk_thread_call", "desk_thread_unavailable", "not_connected");

/** Sets where calls go and returns where they went before. */
export const configureDeskThreadCalls = calls.configure;

/** The files a send refused after hided committed them, held for the box and sent again as `kept` paths; none for any other refusal. */
export function keptOnRefusal(answer: CallAnswer<unknown>): DeskAttachment[] {
  return !answer.ok && Array.isArray(answer.kept) ? (answer.kept as DeskAttachment[]) : [];
}

export function callDeskThreads<C extends DeskThreadCall>(call: C): Promise<CallAnswer<Answer<C>>> {
  return calls.call<Answer<C>>(call);
}

/** A `desk_thread_result` frame; one no call waits for (its window reloaded) is dropped. */
export const receiveDeskThreadResult = calls.receive;

/** The socket closed: no answer comes for a call still waiting. */
export const refuseWaitingDeskThreadCalls = calls.refuseWaiting;
