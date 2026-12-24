// A bot's lasting conversation in a What's new scene: the room's own messages and the lines of the threads started from
// them or told by them (`DeskChat`, `ThreadLineView`, `ResultHead`), and what the room holds under an answer (an automation's card),
// drawn from the scene's example alone, with nothing to press and nothing read from the window's own bots.

import { useMemo, type ComponentProps, type ReactNode } from "react";
import type { DeskItem, DeskJob, ThreadTurnLine } from "../../desk";
import type { DeskAgentId, DeskBot, DeskThreadAsk, DeskThreadRow } from "../../snapshot";
import { DeskChat, type DeskChatActions } from "../desk/desk-chat";
import { ResultHead } from "../desk/result-head";
import { ThreadLineView } from "../desk/thread-lines";
import { threadTitles } from "../../talkLines";

const noop = () => undefined;
const NO_JOBS: Readonly<Record<string, DeskJob>> = {};
/** An answer being written with no words yet, which the working line stands for. */
const NOTHING_YET: ComponentProps<typeof DeskChat>["live"] = { text: "", lines: [], cut: 0, mentions: [], missions: [] };
const SILENT: DeskChatActions = {
  onOpen: noop, onAnswer: noop, onCancel: noop, onRequeue: noop, onRetry: noop, onMission: noop,
  onAsk: () => Promise.resolve(false), onCopy: () => Promise.resolve(false), onMention: noop,
};
const NO_PRESS: Parameters<typeof ThreadLineView>[0]["actions"] = { onOpen: noop, onCancel: noop, onRetry: noop, child: () => { throw new Error("a scene's thread has no work of its own"); }, pulls: { of: () => [], onOpen: noop } };

/** The operator's message, or the automation's that wrote it. */
export const sceneSaid = (id: number, text: string, at_ms: number, author?: Extract<DeskItem, { kind: "user" }>["author"]): DeskItem => ({ kind: "user", id, text, at_ms, mentions: [], ...(author ? { author } : {}) });
/** The bot's answer, with what it holds besides its words (`part`, such as the automation threads it tells). */
export const sceneAnswer = (id: number, agent: DeskAgentId, text: string, at_ms: number, part: Partial<Extract<DeskItem, { kind: "reply" }>> = {}): DeskItem => ({ kind: "reply", id, agent, text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...part });

/** A thread's row started from message `item`, as its line reads it. */
export function sceneThread(number: number, bot: string, title: string, at: number, item: number, part: Partial<DeskThreadRow>): DeskThreadRow {
  return {
    number, bot, opener: { kind: "operator" }, origin: { conversation: 0, item, opened_by: "bot", asked_in: "conversation" }, at_unix_ms: at, last_at_unix_ms: at, agent: "claude", title, text: title, text_cut: false,
    files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at, ...part,
  };
}

/**
 * The conversation at one moment: its messages, oldest first, each thread's line under the message it started from and its
 * name over each reply that tells its result (`automation_threads`), as the room places them; `asks`
 * are the threads' questions, `held` what stands under a message before its lines (the room's automation cards), and
 * `days` the day caption over each day's first message. With `first` it is a thread's, headed by the post that opened it.
 */
export function SceneTalk({ bot, items, threads, asks = [], working = null, first = null, held = null, days = false, talk = null, row = null, botWords }: { /** A thread two bots take part in: who writes each message, and the row that names them. */ talk?: ComponentProps<typeof DeskChat>["talk"]; row?: ComponentProps<typeof DeskChat>["row"]; /** The names whose `@` the words draw in the accent. */ botWords?: readonly string[]; bot: DeskBot; items: readonly DeskItem[]; threads: readonly DeskThreadRow[]; asks?: readonly DeskThreadAsk[]; /** The bot answers in the conversation now. */ working?: ThreadTurnLine | null; first?: ComponentProps<typeof DeskChat>["first"]; held?: ((item: number) => ReactNode) | null; days?: boolean }) {
  const lines = useMemo(() => ({
    over: (item: number) => {
      const said = items.find((one) => one.id === item);
      return said?.kind === "reply" ? <ResultHead threads={said.automation_threads ?? []} titles={threadTitles(threads)} onOpen={noop} /> : null;
    },
    under: (item: number) => {
      const rows = threads.filter((row) => row.origin?.item === item);
      const cards = held?.(item) ?? null;
      if (rows.length === 0) return cards;
      return (
        <>
          {cards}
          <div className="mt-xxs flex max-w-full min-w-0 flex-col">
            {rows.map((row, index) => <ThreadLineView key={row.number} row={row} first={index === 0} last={index === rows.length - 1} jobs={NO_JOBS} facts={{ live: null, ask: asks.find((ask) => ask.thread === row.number) ?? null, resting: null }} actions={NO_PRESS} />)}
          </div>
        </>
      );
    },
    tail: null,
  }), [items, threads, asks, held]);
  return <DeskChat items={items} first={first} bot={{ face: bot, name: bot.name, agent: bot.agent }} days={days} lines={lines} live={working ? NOTHING_YET : null} working={working} talk={talk} row={row} botWords={botWords} jobs={NO_JOBS} agents={[]} {...SILENT} />;
}
