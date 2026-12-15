// The room's centre: a bot's one lasting conversation (contract B1; drawings 01 to 08). Its messages and its box are
// `DeskTalk`'s, as a thread's are; what is the centre's own is the threads started from its messages, each a line under
// the one it started from (`ThreadLines`), and a bot never talked to, which offers first tasks in its place.

import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { AnswerFolders } from "./components/desk/file-path-chip";
import { DeskAgentBar } from "./components/desk/desk-composer";
import { DeskEmpty, GoneThreads, type MessageLines } from "./components/desk/desk-chat";
import type { MentionInputHandle } from "./components/desk/mention-input";
import { ThreadLines, type LineFailure, type ThreadLineActions } from "./components/desk/thread-lines";
import { useThreadRowMenu } from "./components/desk/thread-row-menu";
import { BotFace } from "./components/bot-mark";
import { DeskFindBar } from "./Overlays";
import { botBox, startBox, type ThreadStart } from "./deskBoxes";
import { HIDE_FACE } from "./deskBots";
import { deskChosenAgent } from "./deskBox";
import { letGoTrays, useTrayStarts } from "./deskComposer";
import { examplePost, exampleProject } from "./deskExamples";
import { conversationRow, type StartedThreads } from "./talkLines";
import { DeskTalk, useTalkPage, type BoxLook, type TalkOpens } from "./DeskTalk";
import type { DeskItem, DeskJob, DeskMention } from "./desk";
import { useInterfaceTranslation } from "./i18n/client";
import { catalogWorkspaces, type DeskAgent, type DeskBot } from "./snapshot";
import { useShellStore } from "./store";
import { cancelThread, forgetFirstSent, retryThread } from "./talkSend";
import { useUiStore } from "./ui";
import { usePostMenu } from "./usePostMenu";
import { useStartedThreads } from "./useStartedThreads";

const NO_AGENTS: readonly DeskAgent[] = [];
const NO_ITEMS: readonly DeskItem[] = [];
const NO_JOBS: readonly DeskJob[] = [];
const NO_SELECTION = { agent: null, model: null, effort: null };

/** How a press inside the conversation opens what it names, as a press in a thread does, for the thread or for the conversation itself. */
export type ConversationOpens = TalkOpens & {
  mention: (mention: DeskMention) => void;
  parts: Actions;
  /** Where one thread's line presses its missions, sessions and pull requests to. */
  line: Pick<ThreadLineActions, "child" | "pulls">;
};

export function DeskConversation({ bot, botId, head, look, actions, room }: { bot: DeskBot | null; botId: string; head: ReactNode; look: BoxLook; actions: Actions; room: ConversationOpens }) {
  const { t } = useInterfaceTranslation();
  const desk = useShellStore((s) => s.desk);
  const usage = useShellStore((s) => s.usage);
  const face = bot ?? HIDE_FACE;
  const conversation = useShellStore((s) => conversationRow(s.deskThreads, botId)?.number ?? null);
  const unreadable = useShellStore((s) => s.deskThreads?.unreadable ?? false);
  const talk = useTalkPage(conversation, undefined, actions);
  const page = talk.read.page;
  const started = useStartedThreads(botId, conversation, page);
  const box = useRef<MentionInputHandle>(null);
  const onStart = useCallback((item: number) => {
    if (conversation !== null) actions.openDeskStart({ conversation, item });
  }, [actions, conversation]);
  const posts = usePostMenu(botBox(botId), face.name, actions, onStart);
  const { lines, dialog } = useMessageLines({ botId, conversation, started, items: page?.items ?? NO_ITEMS, head: page?.head.item ?? null, newer: page?.newer ?? false, actions, line: room.line });

  // Before the first message the box picks what the conversation starts on: the bot's own choice.
  const selection = bot?.selection ?? desk?.selection ?? NO_SELECTION;
  const sends = unreadable ? null : (deskChosenAgent(selection, desk?.agents ?? NO_AGENTS) ?? null);
  const bar = desk ? <DeskAgentBar agents={desk.agents} selection={selection} usage={usage} pickFirst={sends === null} onAgent={(id, profile) => actions.deskSelect(id, null, null, botId, profile)} onModel={(model) => actions.deskSelect(null, model, null, botId)} onEffort={(effort) => actions.deskSelect(null, null, effort, botId)} /> : null;
  // Which first tasks a bot never talked to offers: about a project once Hide lists one (`deskExamples.ts`).
  const hasProject = useShellStore((s) => catalogWorkspaces(s.rest).length > 0);
  const findPlace = useMemo(() => ({ bot: conversation === null ? { room: botId } : { thread: conversation } }), [botId, conversation]);
  const to = t("desk.talk.to", { name: face.name });
  return (
    <AnswerFolders.Provider value={talk.folders}>
      <GoneThreads.Provider value={talk.gone}>
        <DeskTalk
          target={{ kind: "conversation", bot: botId, thread: conversation }}
          side="centre"
          talk={talk}
          bot={botId}
          face={face}
          look={look}
          words={{ label: t("desk.composer.labelOf", { name: face.name }), to, lead: <BotFace bot={face} size="mark" />, folded: to }}
          sends={sends}
          head={(
            <>
              <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border px-md text-caption" data-desk-chat-head="true">{head}</div>
              <DeskFindBar actions={actions} place={findPlace} />
            </>
          )}
          empty={(send) => <DeskEmpty bot={face} project={hasProject} onExample={(words) => send(examplePost(words, exampleProject(useShellStore.getState().rest, bot)))} />}
          lines={lines}
          posts={posts}
          box={box}
          actions={actions}
          room={room}
          bar={bar}
        />
        {dialog}
      </GoneThreads.Provider>
    </AnswerFolders.Provider>
  );
}

/**
 * The lines under the conversation's messages: the threads started from each and its new thread not sent yet. A line of a
 * message the window does not hold yet, the answer still being written, stands under that answer.
 */
function useMessageLines({ botId, conversation, started, items, head, newer, actions, line }: { botId: string; conversation: number | null; started: StartedThreads; items: readonly DeskItem[]; head: number | null; newer: boolean; actions: Actions; line: ConversationOpens["line"] }): { lines: MessageLines; dialog: ReactNode } {
  const { t } = useInterfaceTranslation();
  const [failure, setFailure] = useState<LineFailure | null>(null);
  const open = useUiStore((s) => s.deskRoom.thread);
  const start = useUiStore((s) => s.deskRoom.start);
  const cards = useShellStore((s) => s.deskJobs?.jobs ?? NO_JOBS);
  const jobs = useMemo(() => Object.fromEntries(cards.map((job) => [job.id, job])), [cards]);
  // Which messages have a new thread written and not sent, as one string, so a key in its box redraws its line alone.
  const written = useUiStore((s) => (conversation === null ? "" : Object.entries(s.deskBoxes).flatMap(([key, box]) => (key.startsWith(`start:${conversation}:`) && (box.draft.text.trim() !== "" || box.kept.length > 0) ? [key.slice(key.lastIndexOf(":") + 1)] : [])).join(" ")));
  const attached = useTrayStarts(conversation);
  const drafts = useMemo(() => new Set(`${written} ${attached}`.split(" ").filter(Boolean).map(Number)), [written, attached]);
  const arrived = useArrivals(conversation, started, items, head);

  // Read at the press, so a line's handlers stay the same while other threads move and only a changed line is drawn again.
  const held = useRef(started);
  held.current = started;
  const cancel = useCallback((thread: number) => {
    setFailure(null);
    const row = [...held.current.values()].flat().find((one) => one.number === thread);
    const origin = row?.origin?.opened_by === "operator" ? { conversation: row.origin.conversation, item: row.origin.item } : null;
    void cancelThread(thread, origin).then((code) => {
      if (code === null) {
        // What was open there is the message's unsent thread again.
        if (origin && useUiStore.getState().deskRoom.thread === thread) actions.openDeskStart(origin);
        return;
      }
      setFailure({ thread, text: t("desk.list.cancelFailed") });
      useShellStore.getState().noteDiagnostic(`desk thread cancel: ${code}`);
    });
  }, [actions, t]);
  const retry = useCallback((thread: number) => {
    setFailure(null);
    void retryThread(thread).then((code) => {
      if (code === null) return;
      setFailure({ thread, text: t("desk.line.retryFailed") });
      useShellStore.getState().noteDiagnostic(`desk thread retry: ${code}`);
    });
  }, [t]);
  const menu = useThreadRowMenu(actions, cancel);
  const select = useRef(menu.select);
  select.current = menu.select;
  const lineActions = useMemo<ThreadLineActions>(() => ({ ...line, onOpen: (thread) => actions.openDeskThread(thread, botId), onCancel: cancel, onRetry: retry, onMenu: (row, action) => select.current(row, action) }), [line, actions, botId, cancel, retry]);

  const lines = useMemo<MessageLines>(() => {
    const draw = (item: number) => {
      const rows = started.get(item) ?? [];
      const draft = conversation !== null && drafts.has(item) ? { conversation, item } : null;
      if (rows.length === 0 && draft === null) return null;
      return (
        <ThreadLines
          rows={rows} draft={draft} open={open} openDraft={start !== null && start.item === item && start.conversation === conversation} arrived={arrived} jobs={jobs} failure={failure} actions={lineActions}
          onDraft={(one) => actions.openDeskStart(one)} onClearDraft={(one) => clearStart(one, actions)}
        />
      );
    };
    const last = items.at(-1)?.id ?? head;
    const coming = newer || last === null ? [] : [...started.keys()].filter((item) => item > last && !items.some((one) => one.id === item)).sort((a, b) => a - b);
    return { under: draw, tail: coming.length > 0 ? coming.map((item) => <div key={item}>{draw(item)}</div>) : null };
  }, [started, drafts, conversation, open, start, arrived, jobs, failure, lineActions, actions, items, head, newer]);
  return { lines, dialog: menu.dialog };
}

/** `지우기` on a new thread not sent yet: its words, quote and files go, and its side closes if it stands open. */
function clearStart(start: ThreadStart, actions: Actions): void {
  const key = startBox(start);
  const { deskRoom, deskBoxes, setDeskBox } = useUiStore.getState();
  const intent = deskBoxes[key]?.intent;
  if (intent) forgetFirstSent(intent);
  setDeskBox(key, { draft: { text: "", mentions: [] }, quote: null, kept: [], intent: null, caret: null });
  letGoTrays((tray) => tray === key);
  if (deskRoom.start?.conversation === start.conversation && deskRoom.start.item === start.item) actions.deskCloseSession();
}

/**
 * The threads that came under a message the window already held, which the bot or an automation opened: their lines slide
 * in. One that came with its message (the room drawn, an earlier page read) stands there at once, and so does one older
 * than the newest the window knew, which a page brought late. A line takes its number out as it is drawn.
 */
function useArrivals(conversation: number | null, started: StartedThreads, items: readonly DeskItem[], head: number | null): Set<number> {
  const arrived = useRef(new Set<number>());
  const seen = useRef<{ conversation: number | null; newest: number; held: Set<number>; last: number } | null>(null);
  const before = seen.current?.conversation === conversation ? seen.current : null;
  if (head !== null && before) {
    for (const [item, rows] of started) {
      if (!before.held.has(item) && item <= before.last) continue;
      for (const row of rows) if (row.number > before.newest && row.origin?.opened_by !== "operator") arrived.current.add(row.number);
    }
  }
  useEffect(() => {
    if (head === null) return;
    const held = new Set([head, ...items.map((item) => item.id)]);
    seen.current = { conversation, newest: Math.max(0, ...[...started.values()].flat().map((row) => row.number)), held, last: Math.max(...held) };
  }, [conversation, started, items, head]);
  return arrived.current;
}
