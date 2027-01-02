// One conversation with a bot and its box, the same in the room's centre (the bot's lasting conversation, contract B1) and
// at its right (a thread, or a new one not sent yet, B6): its messages drawn by `DeskChat` from the page read with
// `desk_thread_call`, the answer being written live through `desk_live.threads`, what waits for its turn, and the box
// under it, dimmed at its size while the cursor is in the room's other box (B21). The room (`DeskScreen.tsx`) says which
// conversation stands where; the core decides every state.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ComponentProps, type ReactNode, type RefObject } from "react";
import type { Actions } from "./actions";
import type { PressPlace } from "./deskRoom";
import { threadFolders, threadFoldersKey } from "./answerPaths";
import { useAnswerTurn } from "./answerTurn";
import { agentProductName } from "./agentAdapters";
import { signInStart } from "./agentProfiles";
import { AuthorFace, authorKey, authorMine, postName } from "./components/desk/post-author";
import { QuoteBand, type DeskPostMenu } from "./components/desk/post-menu";
import { useComposerMenus } from "./components/desk/composer-menus";
import type { AskLine } from "./components/open-asks";
import { answeredThread, questionQuote } from "./deskQuote";
import { bringsResult } from "./talkLines";
import { boxWords, seatBot, takesWords, type MentionPlace } from "./botTalk";
import { deviceLine, deviceStops, seatAway, waitsForAnswer, workUnheard } from "./deviceBots";
import { TalkBar, useBotWords, useChatTalk, useTalkBots, useTalkNames } from "./components/desk/bot-talk";
import { contextShown } from "./components/desk/context-meter";
import { agentContinues, ContinueWith } from "./components/desk/continue-with";
import { questionFoldOf } from "./components/desk/bot-ask-card";
import { DeskChat, DeskUserMessage, TalkSpeakingTurn, type DeskChatActions, type DeskNoticeAction, type MessageLines } from "./components/desk/desk-chat";
import { useTalkAnswers } from "./voice/talk";
import { DeskAgentBar, DeskComposer } from "./components/desk/desk-composer";
import { SwitchAgentBar } from "./components/desk/switch-bar";
import { FileDropZone } from "./components/desk/file-drop";
import type { MentionInputHandle } from "./components/desk/mention-input";
import { QueueGroup } from "./components/desk/queue-group";
import { threadSent } from "./components/desk/recall";
import { threadRunningWork, type RunningItem } from "./components/desk/running-work";
import { ROW_FACE, ThreadAsks } from "./components/desk/thread-asks";
import { useThreadMission } from "./components/desk/thread-mission";
import { threadSessions, useDeskThreadPage } from "./components/desk/desk-thread-panel";
import { useThreadTray } from "./components/desk/thread-tray";
import { outputTrayViews, type TrayViews } from "./components/desk/output-shelf";
import { JOINED_ROOM, ThreadMessage, useMessageHover } from "./components/conversation/thread-message";
import { Button } from "./components/ui/button";
import { useMinuteClock } from "./components/elapsed";
import { limitStands, limitWords } from "./deskLimit";
import { threadTurnLine, type DeskItem, type DeskJob, type DeskMention, type DeskOutput, type DeskQueuedMessage, type DeskRecord } from "./desk";
import { keptScroll } from "./conversationScroll";
import { deskBoxSends } from "./deskBox";
import { EMPTY_BOX, unsentDraft, type DeskDraft } from "./deskBoxes";
import type { HIDE_FACE } from "./deskBots";
import { outgoing, pickCommand, pickMention, useComposerTray, type ComposerTray } from "./deskComposer";
import { findsIn, takeKeyboard, takeSeek, enterBox, type TalkSide } from "./deskRoom";
import { madeView, outputKey, threadRow } from "./deskThreads";
import { useDeskTyping, type DeskTypingBox } from "./deskTyping";
import { outsideReaches } from "./externalTools";
import { useInterfaceTranslation } from "./i18n/client";
import { withParticle } from "./i18n/particle";
import { allAgents, agentsByPane } from "./paneAgents";
import { localDeviceId, type DeskAgent, type DeskAgentId, type DeskBot, type DeskGlanceFile, type DeskThreadBlocked, type DeskThreadMade, type DeskThreadRow } from "./snapshot";
import { startRequestId } from "./startAnswer";
import { startTargets } from "./startTargets";
import { FixCommand } from "./settings/FixCommand";
import { useShellStore } from "./store";
import { targetBox, useTalkSend, type TalkTarget } from "./talkSend";
import { useThreadEdges } from "./threadHistory";
import { useUiStore } from "./ui";
import { useConversationFoot } from "./useConversationFoot";
import { pageLooked } from "./viewFocus";

/** A bar that shows what a bot of another device runs on picks nothing. */
const noPick = () => undefined;

/** What the room opens from a conversation (`RoomActions` in `DeskScreen.tsx`), as far as the conversation itself presses it. */
export type TalkOpens = { pane: (pane: string | null, how?: { answer?: boolean }) => void; mission: (mission: string) => void };

/** The bot a conversation is with, as its face and name are drawn. */
type TalkBot = DeskBot | typeof HIDE_FACE;

const NO_JOBS: readonly DeskJob[] = [];
const NO_ITEMS: readonly DeskItem[] = [];
const NO_QUEUED: readonly DeskQueuedMessage[] = [];
const NO_RECORDS: readonly DeskRecord[] = [];
const NO_MISSIONS: readonly string[] = [];
const NO_OLDER: readonly DeskThreadRow[] = [];
const NO_OUTPUTS: NonNullable<DeskThreadMade["outputs"]> = [];
const NO_PROJECTS: NonNullable<DeskThreadRow["projects"]> = [];
const NO_GLANCE_FILES: readonly DeskGlanceFile[] = [];
const NO_AGENTS: readonly DeskAgent[] = [];

/**
 * What a window holds of one conversation, the centre's and a thread's alike: its page, its row as the core sends it now,
 * the cards and the records of what it started, the folders a relative path its bot writes is read under, and the Views
 * it opened with how one opens. Nothing while `thread` is null, a bot never talked to or a new thread not sent.
 */
/** `from` is where its presses are made (`tabFor`): the bot's conversation's in the room, so what it opens lands in 파일. */
export function useTalkPage(thread: number | null, older: readonly DeskThreadRow[] = NO_OLDER, actions: Actions, from?: PressPlace) {
  const section = useShellStore((s) => s.deskThreads);
  const listed = useMemo(() => (thread === null ? null : threadRow(thread, section, older)), [thread, section, older]);
  const read = useDeskThreadPage(thread, listed?.rev ?? null, section?.sweep_rev ?? null, true);
  const page = thread === null ? null : read.page;
  const row = listed ?? page?.row ?? null;
  const live = useShellStore((s) => s.deskJobs?.jobs ?? NO_JOBS);
  const cards = useMemo(() => {
    const all: Record<string, DeskJob> = {};
    for (const card of page?.cards ?? []) all[card.id] = card;
    for (const one of page?.spawned ?? []) if (one.card) all[one.job_id] = one.card;
    // What the snapshot carries now wins over what the page read carried then.
    for (const card of live) all[card.id] = card;
    return all;
  }, [page, live]);
  const sessions = useMemo(() => threadSessions(page, cards), [page, cards]);
  // A thread no longer kept is dimmed wherever the conversation names it, its first post too (B20).
  const gone = useMemo<ReadonlySet<number>>(() => new Set(page?.gone_threads ?? []), [page?.gone_threads]);
  // The projects it worked in are the core's record (`row.projects`); the folders its bot's own words read a relative
  // path under are what the bot opened in it, then those projects' homes (`threadFolders`, operator 2026-12-04).
  const snapshot = useShellStore((s) => s.rest);
  const glance = useShellStore((s) => s.deskJobs?.glance.files ?? NO_GLANCE_FILES);
  const projects = row?.projects ?? NO_PROJECTS;
  const latest = useMemo(() => threadFolders(snapshot, projects, glance.filter((file) => thread !== null && file.thread === thread)), [snapshot, projects, glance, thread]);
  // Kept while its content holds (its key names it all), so each reply reads its relative paths again only when the folders change.
  const foldersKey = threadFoldersKey(latest);
  const folders = useMemo(() => latest, [foldersKey]);
  // What it opened, as the core decided it on its row (`made`), read for the tray over its box (볼 것); a View opens in the
  // project its session works in, as the core listed it.
  const outputs = row?.made?.outputs ?? NO_OUTPUTS;
  const openOutput = useCallback((output: DeskOutput) => {
    const one = outputs.find((made) => outputKey(made) === outputKey(output));
    if (!one) throw new Error(`View ${output.id} is not one the conversation listed`);
    actions.deskOpen({ kind: "output", ...madeView(one) }, { from });
  }, [actions, outputs, from]);
  const views = useMemo<TrayViews | null>(() => outputTrayViews(outputs, openOutput), [outputs, openOutput]);
  return { read: { ...read, page }, row, cards, sessions, records: page?.records ?? NO_RECORDS, gone, folders, projects, outputs, openOutput, views };
}

export type TalkPage = ReturnType<typeof useTalkPage>;

/**
 * Reads the job cards the operator can see (a card read is its row read, as
 * the sidebar reads it): cards in the conversation's view while this window
 * is in front, each change of a card once.
 */
function useReadShownCards(scroller: RefObject<HTMLDivElement | null>, jobs: readonly DeskJob[], onRead: (id: string) => void) {
  const sent = useRef(new Set<string>());
  useEffect(() => {
    const box = scroller.current;
    if (!box) return;
    let frame = 0;
    const read = () => {
      frame = 0;
      if (!pageLooked()) return;
      const view = box.getBoundingClientRect();
      const unread = new Map(jobs.filter((job) => !job.read).map((job) => [job.id, job]));
      for (const card of Array.from(box.querySelectorAll<HTMLElement>("[data-desk-job-id]"))) {
        const job = unread.get(card.dataset.deskJobId!);
        if (!job) continue;
        const rect = card.getBoundingClientRect();
        if (rect.bottom <= view.top || rect.top >= view.bottom) continue;
        const key = `${job.id}\u0000${job.changed_at_unix_ms}`;
        if (sent.current.has(key)) continue;
        sent.current.add(key);
        onRead(job.id);
      }
    };
    const soon = () => {
      if (!frame) frame = requestAnimationFrame(read);
    };
    soon();
    box.addEventListener("scroll", soon, { passive: true });
    window.addEventListener("focus", soon);
    document.addEventListener("visibilitychange", soon);
    return () => {
      if (frame) cancelAnimationFrame(frame);
      box.removeEventListener("scroll", soon);
      window.removeEventListener("focus", soon);
      document.removeEventListener("visibilitychange", soon);
    };
  }, [scroller, jobs, onRead]);
}

type DraftComposerProps = Omit<ComponentProps<typeof DeskComposer>, "value" | "draft" | "inputRef" | "textRef" | "focused" | "menu" | "menuOpen" | "menuEmpty" | "menuIds" | "onMenuOpenChange" | "onChange" | "onCaret" | "onKeyDown" | "onSend" | "onSendApart" | "onRecall"> & {
  /** The box whose words these are (`deskBoxes.ts`). */
  boxKey: string;
  /** What the box tells the core while words are written in it (`useDeskTyping`). */
  typing: DeskTypingBox;
  actions: Actions;
  /** The agent the box's words go to, whose `/` commands its menu lists. */
  agent: DeskAgent | null;
  /** The agent is opening, so its `/` list may still change. */
  opening: boolean;
  /** The bot whose threads the `@` menu lists. */
  face: Parameters<typeof useComposerMenus>[0]["threads"];
  /** Where the box writes, whose `@` menu lists the other bots first (PRD bot-to-bot-talk 3); none for a new thread's box. */
  mentionPlace: MentionPlace | null;
  /** The thread the box writes in, which its `@` does not offer. */
  ownThread: number | null;
  inputRef: RefObject<MentionInputHandle | null>;
  /**
   * The box has no agent to send to (`deskChosenAgent`): the line under it says to pick one before anything is
   * sent, as the phone's box does, and its agent menu stands out (operator 2026-12-07, mission-135).
   */
  pickFirst?: boolean;
  /** A press asked for the keyboard in this box: it takes it where its words were left, and says so. */
  takes: boolean;
  onTaken: () => void;
  onSend: (words: DeskDraft) => void;
  onSendApart?: (words: DeskDraft) => void;
};

/**
 * A bot box with its words (mission-132 bot-typing). The words are the UI store's, written on every key, so a mention
 * another screen adds, a switch of conversation and a send all read the one draft; but only this component reads them,
 * with everything that changes per key (the caret, the `/` and `@` menus, the seat preload), so a key draws the box
 * alone and not the messages around it.
 */
function DraftComposer({ boxKey, typing, actions, agent, opening, face, mentionPlace, ownThread, inputRef, pickFirst = false, notice, hint, tray, dimmed = null, takes, onTaken, onSend, onSendApart, children, ...composer }: DraftComposerProps) {
  const { t, i18n } = useInterfaceTranslation();
  const held = useUiStore((s) => s.deskBoxes[boxKey] ?? EMPTY_BOX);
  const draft = held.draft;
  // The bots the words name with `@`, and so who takes the message: said under the box before it goes (mission-194, M7).
  const named = useMemo(() => outgoing(draft).to, [draft]);
  const desk = useShellStore((s) => s.desk);
  const names = useTalkNames(mentionPlace !== null && "row" in mentionPlace ? mentionPlace.row : null);
  const takesIt = mentionPlace === null ? null : takesWords(desk, mentionPlace, named, names, t, i18n.language);
  const setDraft = (next: DeskDraft) => useUiStore.getState().setDeskBox(boxKey, { draft: next });
  const [caret, setCaret] = useState(held.caret ?? draft.text.length);
  const at = useRef(caret);
  at.current = caret;
  // The box left for another place comes back with its caret where it stood.
  useEffect(() => () => useUiStore.getState().setDeskBox(boxKey, { caret: at.current }), [boxKey]);
  // Before the paint, so no key typed after the press falls between two boxes. A menu whose item was the press still holds
  // the keyboard then and takes it straight back, so the box asks again as each layer over the room closes.
  const layers = useUiStore((s) => (takes ? s.escapeLayers : null));
  useLayoutEffect(() => {
    if (!takes) return;
    inputRef.current?.focus(at.current);
    if (inputRef.current?.focused()) onTaken();
  }, [takes, layers]);
  const mentions = useShellStore((s) => s.deskMentions);
  const commandSection = useShellStore((s) => s.deskCommands);
  // Written in, the box opens the agent its next message goes to (mission-132), `준비 중` until it opened. Words on their
  // way to it count until the core took them, so it is not let go in front of them.
  const typed = useDeskTyping(typing, unsentDraft(held).text, actions.deskTyping, dimmed === null);
  // The `/` and `@` menus, the same as a session's box has (`useComposerMenus`); a pick here is a chip in the draft.
  const writeDraft = (next: { draft: DeskDraft; caret: number }) => {
    setDraft(next.draft);
    setCaret(next.caret);
    inputRef.current?.place(next.caret);
    inputRef.current?.focus();
  };
  const menus = useComposerMenus({
    text: draft.text,
    caret,
    commands: agent ? { agent: agent.label, list: commandSection?.lists[agent.id] ?? null, unread: commandSection?.unread[agent.id] ?? null, opening } : null,
    onCommandsOpen: agent ? () => actions.deskCommandsCheck(agent.id) : undefined,
    mentions,
    projects: true,
    threads: face,
    bots: mentionPlace,
    named,
    ownThread,
    onCommand: (where, command) => writeDraft(pickCommand(draft, where, command)),
    onMention: (where, mention) => writeDraft(pickMention(draft, where, mention)),
  });
  return (
    <DeskComposer
      {...composer}
      dimmed={dimmed}
      value={draft.text}
      draft={draft}
      voice={boxKey}
      inputRef={inputRef}
      tray={tray}
      notice={notice}
      hint={hint ?? takesIt ?? (pickFirst ? t("desk.composer.pickAgent") : null)}
      focused={menus.menuOpen}
      menuOpen={menus.menuOpen}
      menuEmpty={menus.menuEmpty}
      menuIds={menus.menuIds}
      menu={menus.menu}
      onMenuOpenChange={menus.onMenuOpenChange}
      onChange={(text, next) => {
        setDraft({ ...draft, text });
        setCaret(next);
        typed(text);
      }}
      onCaret={setCaret}
      onKeyDown={menus.onKeyDown}
      // A message called back comes with its chips, the caret after its words.
      onRecall={(back) => writeDraft({ draft: { text: back.text, mentions: [...back.mentions] }, caret: back.text.length })}
      onSend={() => onSend(draft)}
      onSendApart={onSendApart ? () => onSendApart(draft) : undefined}
    >
      {children}
    </DeskComposer>
  );
}

/** How a conversation's box stands: the only one on screen, one of two with the cursor in it or dimmed, or covered with its side and not drawn. */
export type BoxLook = "only" | "open" | "dimmed" | "covered";

/** The words a box is named by: its name, and where its words go, on a line over them beside another box. */
export type BoxWords = { label: string; to: string };

/**
 * A conversation and its box. `head` stands over it; `top` leads its messages (a thread's quote of the message it started
 * from), `empty` fills a bot never talked to, `lines` stand under its messages. `posts` is its messages' menu.
 */
export function DeskTalk({ target, side, talk, bot, face, look, words, sends, head, top = null, empty, lines, foot = null, main = false, checks = null, asked, posts, replies = false, box, actions, room, bar, onSent }: {
  target: TalkTarget;
  side: TalkSide;
  talk: TalkPage;
  /** The bot by its id, whose threads outside connections may read (`outsideReaches`). */
  bot: string;
  face: TalkBot;
  look: BoxLook;
  words: BoxWords;
  /** The agent a send goes to now, when the conversation has none of its own yet (`bar` picks it); null where none is chosen. */
  sends: DeskAgent | null;
  head: ReactNode;
  top?: ReactNode;
  /** `send` sends the words at once, or writes them in the box while nothing can be sent. */
  empty?: (send: (words: DeskDraft) => void) => ReactNode;
  lines?: MessageLines;
  /** What Hide places at the conversation's foot, after every message: the answers written here for another thread. */
  foot?: ReactNode;
  /** A bot's main box, over which `checks` stands for its own questions too. */
  main?: boolean;
  /** `확인할 것` over a bot's main box (`useChecksTray`), in place of the questions a thread's tray has. */
  checks?: ReactNode;
  /** The conversation's own question cards that stand in `checks`, which it draws as a line. */
  asked?: ReadonlySet<number>;
  posts: DeskPostMenu & { bot: string };
  /** Its first post heads the replies with `답글 N` under it: a thread that started from no message. */
  replies?: boolean;
  box: RefObject<MentionInputHandle | null>;
  actions: Actions;
  room: TalkOpens & { mention: (mention: DeskMention) => void; parts: Actions };
  /** The agent bar of a box whose conversation has no agent yet: a bot never talked to, a new thread. */
  bar: ReactNode;
  /** Its messages were sent: `apart` into a new thread. */
  onSent?: () => void;
}) {
  // The queued posts are one message of mine, lit as one.
  const queueHover = useMessageHover();
  const { t, i18n } = useInterfaceTranslation();
  const { read, row, cards, sessions, views } = talk;
  const thread = target.kind === "start" ? null : target.thread;
  const centre = side === "centre";
  const desk = useShellStore((s) => s.desk);
  const usage = useShellStore((s) => s.usage);
  const live = useShellStore((s) => (thread === null ? null : (s.deskLive?.threads?.[String(thread)] ?? null)));
  const page = read.page;
  const items = page?.items ?? NO_ITEMS;
  // A kept page drawn before its read answered (`keptThreads.ts`): nothing on it is news, and a place asked for waits.
  const confirmed = page !== null && read.state !== "reading";
  // A card past what the page and the snapshot carry is not drawn; its line goes with it. Nor is, in the main conversation, the letter a result came by.
  const shown = useMemo(() => items.filter((item) => (item.kind !== "job" || cards[item.job_id] !== undefined) && !(centre && bringsResult(item))), [items, cards, centre]);
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  // What ↑ calls back into the box: the operator's messages the page holds.
  const sentWords = useMemo(() => threadSent(page, items), [page, items]);
  // The answer stays on its line from its last written word to the stored reply the page reads after the turn's end.
  const answer = useAnswerTurn(thread, live, row?.rev ?? null, page?.row.rev ?? null);
  const liveAnswer = useMemo(() => (answer ? { text: answer.text, lines: answer.lines, cut: answer.lines_cut, compactions: answer.compactions, mentions: answer.mentions, missions: answer.missions, automations: answer.automations } : null), [answer]);
  // The working line stands from the send to the turn's end, while a seat starts too, and goes while a card waits (feedback
  // 1 c3); waiting, it counts from the oldest message that waits, a reply's or a first one's (mission-132).
  const waitingSince = page?.queued[0]?.at_ms ?? (page && row?.replies === 0 ? page.head.at_unix_ms : null);
  // A thread whose bot's device is away says so in place of the work it cannot hear of (`DropLine`, PRD bot-other-device).
  const turnLine = useMemo(() => (row && !workUnheard(row) ? threadTurnLine(live, row, asks, waitingSince) : null), [asks, live, row, waitingSince]);
  // The agent opens ahead of the message being written (mission-132).
  const preparing = useShellStore((s) => (thread !== null && (s.deskLive?.opening?.threads.includes(thread) ?? false)) || (target.kind !== "thread" && (s.deskLive?.opening?.bots.includes(target.bot) ?? false)));
  const started = page?.agent ?? row?.agent ?? null;
  // The agent the next turn runs on, one picked for it while it waits (mission-163): the box, its commands, its sends and
  // what holds it up are that agent's.
  const runsOn = page?.switch?.agent ?? started;
  const agent = row ? (desk?.agents.find((one) => one.id === runsOn) ?? null) : sends;
  // The bot its replies are written as, its lead where another bot leads it (PRD bot-to-bot-talk 3), and the agent a
  // message that names none ran on.
  const leadBot = row?.lead ?? null;
  const talkBots = useTalkBots(row);
  const lead = useMemo(() => (leadBot === null ? undefined : talkBots.find((one) => one.id === leadBot)), [leadBot, talkBots]);
  const leadFace = lead ?? face;
  const writer = useMemo(() => ({ face: leadFace, name: leadFace.name || t("desk.name"), agent: started, ...(lead?.device ? { device: lead.device } : {}) }), [leadFace, lead, started, t]);
  // Where its box writes, whose `@` menu offers the other bots (PRD bot-to-bot-talk 3), and the talk between bots its
  // messages carry: the bots' faces and names, each message's tag and what a used-up talk's question adds.
  const mentionPlace = useMemo<MentionPlace | null>(() => (target.kind === "conversation" ? { room: target.bot } : target.kind === "thread" && row ? { row } : null), [target.kind, target.kind === "conversation" ? target.bot : null, row]);
  // The answers of bots called in a room wear the faces their threads name them by, a bot of another device's too.
  const calledBots = lines?.bots;
  const talkRow = useMemo(() => (row && calledBots?.length ? { ...row, device_bots: [...(row.device_bots ?? []), ...calledBots] } : row), [row, calledBots]);
  const chatTalk = useChatTalk(talkRow, items, thread);
  const botWords = useBotWords(useShellStore((s) => s.desk?.bot_talk === true), row);
  // An approval card says only Hide answers it while an outside connection can read this bot's threads (PRD external-connections B13).
  const outside = useShellStore((s) => outsideReaches(s.access, bot));
  const scroller = useRef<HTMLDivElement>(null);
  const scrollKey = centre ? `desk:talk:${bot}` : `desk:thread:${thread ?? "start"}`;
  const stick = useConversationFoot(scroller, scrollKey, true);
  useThreadEdges(scroller, stick, items, page?.more, page?.newer, read.earlier, read.later);
  const jobs = useMemo(() => sessions.flatMap((one) => (one.card ? [one.card] : [])), [sessions]);
  useReadShownCards(scroller, confirmed ? jobs : NO_JOBS, actions.deskJobRead);

  const key = targetBox(target);
  const set = useUiStore.getState().setDeskBox;
  const tray = useComposerTray(key);
  // The cursor goes to this box, where its words were left (contract B21).
  const enter = useCallback(() => useUiStore.getState().setDeskRoom((now) => enterBox(now, side)), [side]);
  // The keyboard reaching the box by itself (a press on its words or a control, Tab) makes it the one the cursor is in.
  const entered = useCallback(() => {
    const ui = useUiStore.getState();
    const next = enterBox(ui.deskRoom, side, false);
    if (next !== ui.deskRoom) ui.setDeskRoom(() => next);
  }, [side]);
  // Files dropped on the column of a dimmed box go to that box, which takes the cursor (contract, Q-27).
  const dropTray = useMemo<ComposerTray>(() => ({ ...tray, add: (files) => { tray.add(files); if (look === "dimmed") enter(); } }), [tray, look, enter]);
  const send = useTalkSend({ target, last: items.at(-1)?.id ?? null, tray, agent: agent?.label ?? null, onSent: (way) => { if (!way.apart) stick.current = true; onSent?.(); } });
  // Talk mode (docs/ui-behavior/voice-input.md, Talk mode) in the conversation's and a thread's box: each turn goes as a
  // message of its words, marked spoken, and the answers that land are read. A message's new thread (`start`) takes none.
  const talkRef = useRef(send.talk);
  talkRef.current = send.talk;
  const talkSend = useCallback((text: string) => talkRef.current(text), []);
  const talks = target.kind !== "start";
  useTalkAnswers(talks ? key : null, confirmed ? items : NO_ITEMS);
  const blocked = row?.blocked ?? null;
  // The agent picked to go on with while nothing was there to send: the next message goes with it, unless its own came back first.
  const picked = useUiStore((s) => s.deskBoxes[key]?.next ?? null);
  const next = agentContinues(blocked) ? picked : null;
  // A box held up with no agent to go on with; with one it writes and sends as any other.
  const stuck = blocked !== null && next === null;
  // Its agent's account has no usage left: the box writes and sends as ever, and offers another agent before the retry.
  const now = useMinuteClock();
  const limit = blocked === null && limitStands(row?.limit, now) ? row!.limit! : null;
  useEffect(() => {
    if (picked !== null && row && !row.blocked) set(key, { next: null });
  }, [picked, row, key, set]);
  const sendExample = (words: DeskDraft) => {
    if (deskBoxSends(sends)) return send.send(words);
    set(key, { draft: words });
    enter();
  };
  const quote = useUiStore((s) => s.deskBoxes[key]?.quote ?? null);
  // A quote picked gives the box the keyboard; one it held when it came back does not.
  const quoted = useRef(quote);
  useEffect(() => {
    if (quote && quoted.current !== quote) enter();
    quoted.current = quote;
  }, [quote, enter]);
  // `답하기` on a question of the tray quotes it in the box, whose next message answers it; one put away is answered no more.
  const answerAsk = (ask: AskLine) => set(key, { quote: questionQuote(ask) });
  const foldAsk = (id: string, status: "open" | "dismissed") => {
    if (status === "dismissed" && quote?.asks === id) set(key, { quote: null });
    actions.deskAskFold([id], status);
  };
  const elsewhere = answeredThread(quote);
  const takes = useUiStore((s) => s.deskRoom.keyboard !== null) && (look === "only" || look === "open");
  const onTaken = () => useUiStore.getState().setDeskRoom((now) => (now.keyboard === null ? now : takeKeyboard(now, now.keyboard)));

  const onNoticeAction = (action: DeskNoticeAction, notice: Extract<DeskItem, { kind: "notice" }>) => {
    if (thread === null || !page) return;
    switch (action) {
      case "restart":
        return actions.deskRestart(thread);
      case "reinstall": {
        const which = notice.agent ?? page.agent;
        if (which) actions.deskInstall(which);
        return;
      }
      case "retry":
        return send.again();
    }
  };
  const chatActions: DeskChatActions = {
    onOpen: (job) => room.pane(job.pane_id),
    onAnswer: (job) => room.pane(job.pane_id, { answer: true }),
    onCancel: (job) => actions.deskJobCancel(job.id),
    onRequeue: (job) => actions.deskJobRequeue(job.id),
    onRetry: (job) => actions.deskJobRequeue(job.id),
    onMission: room.mission,
    onAutomation: (id) => actions.openAutomation(id, null, "bot"),
    onApproval: (id, option, text) => { if (thread !== null) actions.deskApproval(thread, id, option, text); },
    onAsk: send.answer,
    questionFold: thread === null || page === null ? undefined : questionFoldOf(thread, page, (id, status) => actions.deskAskFold([id], status)),
    onNoticeAction,
    onCopy: (text, what) => actions.copyText(text, what),
    onMention: room.mention,
    // A letter's other side opens at the left, as every session the conversation names.
    onHanded: (paneId) => room.pane(paneId),
    // A file the bot's conversation names opens on its desk at the right, a thread there giving way (operator decision
    // 2026-12-17); a thread's opens on that thread's desk at its left.
    onFile: centre ? (file, external) => actions.deskConversationFile(file, external) : (file, external) => actions.openFileLink(file, external),
  };
  const queued = page?.queued ?? NO_QUEUED;
  const paused = page?.queued_paused ?? false;
  const held = page?.queued_held ?? false;
  const cleared = page?.queued_cleared ?? null;
  // Waiting messages stand where they will go, dimmed (frame ④); a line ■ stopped or a refusal holds keeps the line's own controls.
  const quietLine = !paused && !held;
  // Another bot's turn writes nothing here while it works: ■ stops a guest's of this machine as the core says it can, and
  // one of another device there.
  const answering = live !== null || (row !== null && (row.answering === true || deviceStops(row, asks)));
  // A conversation the core cannot read until it is restored says so where a send would, and keeps the words (core, desk_conversation_unreadable).
  const unreadable = page === null && read.code === "desk_conversation_unreadable";
  const nextLabel = next === null ? null : (desk?.agents.find((one) => one.id === next)?.label ?? agentProductName(next) ?? next);
  // A refused send says why first, then the agent the next message goes with, then what holds the box up.
  // A new topic asked for while the answer runs stands once it ended; the box says so meanwhile (mission-163).
  const hint = nextLabel === null ? (page?.topic_due ? t("desk.topic.due") : null) : t("desk.talk.continuesNext", { agent: withParticle(nextLabel, "toward", i18n.language) });
  const lineNotice = unreadable ? t("desk.send.desk_conversation_unreadable") : send.notice ?? (blocked && !hint ? t(`desk.talk.blocked.${blocked}`, { agent: agent?.label ?? agentProductName(runsOn) ?? "" }) : limit && !hint ? limitWords(limit, now, t, i18n.language) : null);
  // What it asks, read or not, stands over its box until answered or folded (final.html 4), as a session's does,
  // the one value its dot reads (with-hide/hide issue 3838); while a session's stands there, the box says the bot passes the
  // answer on (`desk.panel.replyAsk`).
  const question = page?.question ?? null;
  const holds = (item: number) => page !== null && ((!page.more && item === page.head.item) || items.some((one) => one.id === item));
  // A find over its whole record (`DeskFindBar`): a hit on a message before the held ones reads back to it,
  // and is lit and brought to the middle once held; the conversation stops following its foot.
  const find = useShellStore((s) => s.sessionThreadFind);
  const hit = useMemo(() => (thread !== null && find && find.item !== undefined && find.term !== "" && findsIn(find, { thread }) ? { item: find.item, term: find.term, at: `${find.index}/${find.total}:${find.item}` } : null), [find, thread]);
  const hitHeld = hit !== null && holds(hit.item);
  const reach = read.reach;
  const reached = useRef<string | null>(null);
  useEffect(() => {
    if (hit === null) return;
    stick.current = false;
    if (hitHeld || reached.current === hit.at) return;
    reached.current = hit.at;
    reach(hit.item);
  }, [hit?.at, hitHeld, reach]);
  // What it still runs (`ThreadAsks`' `running`, as a session's conversation has it): its sessions whose turn
  // has not finished, by their rows, then what its agent started in the background, the core's list on its row.
  const agents = useShellStore((s) => s.agents);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const sessionRows = useMemo(() => {
    const rows = agentsByPane(allAgents(agents, remote));
    return sessions.flatMap((one) => (one.pane && rows.get(one.pane) ? [rows.get(one.pane)!] : []));
  }, [agents, remote, sessions]);
  const work = useMemo(() => (row ? threadRunningWork(row, sessionRows) : null), [row, sessionRows]);
  const openRunning = useCallback((item: RunningItem) => { if (item.kind === "session") room.pane(item.child.pane_id); }, [room]);
  // The tray's question and running work, and where a press on one goes, as the phone's thread has them (`useThreadTray`).
  const trayHead = useMemo(() => (page ? { item: page.head.item, at_ms: page.head.at_unix_ms } : null), [page]);
  // The mission its sessions conduct, in the thread (with-hide/hide issue 3802): its question over the box, answered as
  // the operator's own answer to the mission, and the answer and the end at the conversation's foot.
  // Its card and its end open the mission's map, a pull request or a session at the thread's left, as every press in the
  // thread does, never the Workspace (operator, thread #94, 2026-12-11).
  const mission = useThreadMission(thread ?? 0, row?.asking_missions ?? NO_MISSIONS, row?.missions ?? NO_MISSIONS, items, room.parts);
  const trayLines = useThreadTray({
    question: main ? null : question, folds: page?.question_folds ?? false, held: main ? null : (page?.held_question ?? null), head: trayHead, items, more: page?.more ?? false, earlier: read.earlier, reach, work,
    onSessionAsk: (pane) => room.pane(pane, { answer: true }),
    // The mission's own card stands over the box (`mission.ask`), which the tray leaves its question to.
    onMission: null,
    onOpen: openRunning, face: ROW_FACE,
    onMissing: (id) => useShellStore.getState().noteDiagnostic(`desk thread question: ${id} names no item`),
  });
  // A place asked for from outside (a record line's source chip, PRD bot-thread-analysis B10, B15; `대화에서 보기`, contract
  // B23): once the page stands the conversation goes to it, lit once, and the press is spent; it stops following its foot.
  const seek = useUiStore((s) => (thread !== null && s.deskRoom.seek?.thread === thread ? s.deskRoom.seek : null));
  const { goItem } = trayLines;
  useEffect(() => {
    if (seek === null || !confirmed) return;
    stick.current = false;
    goItem(seek.item, seek.exact ?? false);
    useUiStore.getState().setDeskRoom((now) => takeSeek(now, seek));
  }, [seek, confirmed]);
  // A bot's lasting conversation holds its first message only once no earlier page remains; a thread always heads with its own.
  // One whose older posts were moved into it (the core's `rooms.rs`) starts with no words of its own.
  // A thread a bot's call opened heads with that call, drawn as the calling bot's message (PRD bot-to-bot-talk 3, frame 3).
  const callHead = !centre && row?.talk !== undefined && page?.head.author?.kind === "bot";
  const first = page && (!centre || !page.more) && !page.head.is_start && (page.head.author?.kind !== "bot" || callHead) && (page.head.text !== "" || page.head.attachments.length > 0)
    ? { item: page.head.item, text: page.head.text, mentions: page.head.mentions, attachments: page.head.attachments, at_ms: page.head.at_unix_ms, replies: replies ? (row?.replies ?? 0) : 0, author: page.head.author ?? row?.opener }
    : null;
  const paired = look === "open" || look === "dimmed";
  // A thread more than its room's bot takes part in says who a message with no `@` goes to (PRD bot-to-bot-talk 3).
  const talkTo = row && target.kind === "thread" ? boxWords(row, chatTalk?.names ?? (() => ""), t) : null;
  const away = row ? seatAway(row, seatBot(row)) : null;
  const placeholder = stuck ? t("desk.talk.blockedWrite") : away !== null ? deviceLine("box", away, t, i18n.language) : question?.ask.kind === "session" ? t("desk.panel.replyAsk")
    : talkTo !== null ? talkTo
    : !paired || stuck ? words.to
      : answering || turnLine ? t("desk.talk.whileWorking")
        : t(target.kind === "thread" ? "desk.talk.goOn" : "desk.talk.easy");
  return (
    // A file dropped anywhere on the conversation attaches to its box.
    <FileDropZone tray={look === "covered" ? null : dropTray} className="flex min-h-0 min-w-0 flex-1 flex-col" {...(centre ? { "data-desk-chat-drop": "true", "data-desk-find-scope": "room", "data-desk-conversation": thread ?? "none" } : { "data-desk-thread-drop": String(thread ?? "start") })}>
      {head}
      {/* A talk's bar stands over its messages as they scroll (Doop frames 3, 5). */}
      {row?.talk && target.kind === "thread" ? <div className="mx-auto w-full max-w-(--size-editor-measure) shrink-0 pb-xs"><TalkBar talk={row.talk} /></div> : null}
      <div ref={scroller} className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto [overflow-anchor:none]" {...(centre ? { "data-desk-chat-scroll": "true" } : { "data-desk-thread-scroll": "true" })}>
        {top}
        {page === null ? (
          <>
            {thread === null ? empty?.(sendExample) : <p className="m-auto px-md text-caption text-muted-foreground" data-desk-talk-unread={read.code ?? read.state}>{t(unreadable ? "desk.send.desk_conversation_unreadable" : read.state === "failed" ? "desk.panel.readFailed" : "desk.panel.reading")}</p>}
            {talks ? <TalkSpeakingTurn box={key} /> : null}
          </>
        ) : (
          <>
            {/* Only the messages near the box's viewport are drawn, from where the operator left it; each conversation its own list. */}
            <DeskChat
              key={scrollKey}
              opens={{ at: keptScroll(scrollKey)?.anchor ?? null }}
              items={shown}
              first={first}
              bot={writer}
              talk={chatTalk}
              row={row}
              botWords={botWords}
              days={centre}
              lines={lines}
              earlier={page.more ? <Button variant="text" size="inline" className="text-caption text-muted-foreground" data-desk-thread-earlier="true" onClick={read.earlier}>{t(centre ? "desk.talk.earlier" : "desk.panel.earlier")}</Button> : null}
              jobs={cards} agents={desk?.agents ?? NO_AGENTS} queued={queued} held={held} live={liveAnswer} working={turnLine} posts={posts} found={hitHeld ? hit : null} goTo={trayLines.goTo} onGoEnd={trayLines.onGoEnd} outsideReaches={outside} asked={asked} {...chatActions} missionAnswer={mission.missionAnswer}
            />
            {quietLine && queued.length > 0 ? (
              <ol className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col" data-desk-thread-queue={queued.length}>
                {queued.map((one, index) => (
                  <li key={one.id}>
                    <ThreadMessage face={<AuthorFace author={one.author} bot={face} />} name={postName(one.author, authorMine(one.author))} at={null} grouped={index > 0 && authorKey(queued[index - 1]!.author) === authorKey(one.author)} ends={index === queued.length - 1} room={JOINED_ROOM} lit={queueHover.lit(0)} onHover={(on) => queueHover.hover(0, on)} mine={authorMine(one.author)} data-desk-message={authorKey(one.author)}>
                      <DeskUserMessage text={one.text} mentions={one.mentions} attachments={one.attachments ?? []} mine={authorMine(one.author)} spoken={one.spoken === true} queued={{ onCancel: () => actions.deskQueue(thread!, "remove", one.id), ...(one.deliverable ? { onDeliver: () => actions.deskDeliver(thread!, one.id), first: index === 0 } : {}), delivering: one.delivering === true }} onMention={chatActions.onMention} />
                    </ThreadMessage>
                  </li>
                ))}
              </ol>
            ) : null}
            {talks ? <TalkSpeakingTurn box={key} /> : null}
            {mission.foot}
            {foot ? <div className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col gap-sm px-lg pt-md pb-sm" data-desk-talk-foot="true">{foot}</div> : null}
          </>
        )}
      </div>
      {look === "covered" ? null : (
      <div className="mx-auto flex w-full max-w-(--size-editor-measure) shrink-0 flex-col gap-xs px-lg pb-md pt-xs">
        {/* `모두 지우기` ends the pause, so the undo stands here on its own once the line is quiet again (desk-queue D-09). */}
        {thread !== null && (!quietLine || cleared) ? (
          <QueueGroup
            state={paused ? "paused" : held ? (waitsForAnswer(items, row) ? "asked" : "held") : "waiting"}
            lines={quietLine ? [] : queued.map((one) => ({ id: one.id, text: one.text, files: (one.attachments ?? []).map((file) => file.name), sending: one.once || one.delivering, failure: one.failure }))}
            cleared={cleared}
            sendable={!answering && deskBoxSends(agent)}
            onAction={(action, id) => actions.deskQueue(thread, action, id)}
          />
        ) : null}
        {quote && quote.asks === undefined ? <QuoteBand quote={quote} onRemove={() => set(key, { quote: null })} /> : null}
        <div className="flex min-w-0 flex-col">
          {/* The one tray a session's conversation has too (`ThreadView`), with what the thread still runs. */}
          {main ? null : mission.ask}
          <ThreadAsks over={checks} asks={trayLines.asks} onGo={trayLines.onGo} onSet={foldAsk} answering={quote?.asks ?? null} onAnswer={target.kind === "thread" ? answerAsk : undefined} lit={trayLines.lit} gone={trayLines.gone} views={views} running={trayLines.running} />
          <div className="relative min-w-0" onFocus={paired ? entered : undefined}>
            <DraftComposer
              boxKey={key}
              band={quote?.asks !== undefined ? <QuoteBand quote={quote} onRemove={() => set(key, { quote: null })} /> : null}
              typing={thread !== null ? { thread } : { bot }}
              actions={actions}
              agent={agent}
              opening={row?.state === "thinking"}
              face={face}
              mentionPlace={mentionPlace}
              ownThread={thread}
              inputRef={box}
              pickFirst={target.kind !== "thread" && !row && sends === null}
              label={words.label}
              placeholder={quote?.asks !== undefined && !stuck ? t("desk.asks.write") : placeholder}
              // A question being answered names where the words go in its band, so the line under it would say it twice.
              to={paired && !stuck && quote?.asks === undefined ? words.to : null}
              dimmed={look === "dimmed" && !stuck ? enter : null}
              takes={takes}
              onTaken={onTaken}
              tray={tray}
              kept={send.kept}
              sent={sentWords}
              notice={lineNotice}
              hint={elsewhere === null ? hint : t("desk.asks.goesTo", { thread: elsewhere })}
              context={contextShown(live?.context ?? page?.context ?? null, centre)}
              answering={answering}
              preparing={preparing && !answering}
              // A blocked box still takes words, which wait and go once by whichever way the operator takes (contract, Q-5).
              held={send.sending || (!row && !deskBoxSends(sends))}
              waits={stuck ? t("desk.talk.sendWaits") : null}
              onSend={(draft) => send.send(draft, next === null ? {} : { agent: next })}
              onSendApart={centre ? (draft) => send.send(draft, { apart: true }) : undefined}
              onEnterEmpty={thread !== null && queued[0]?.deliverable ? () => actions.deskDeliver(thread, queued[0]!.id) : undefined}
              onStop={thread === null ? undefined : () => actions.deskStop(thread)}
              escapeStops={!asks}
              talkSend={talks ? talkSend : undefined}
              // The core's say on whether the conversation answers: its turn runs, opens or waits, or a send is on its way.
              // The answer stays its turn's from its last written word until the page holds its post (`useAnswerTurn`).
              busy={turnLine !== null || answer !== null || preparing || send.sending}
            >
              {/* The bar stays beside it, since another model of the same agent may still have usage. */}
              {limit ? (
                <span className="mr-auto flex min-w-0 flex-wrap items-center gap-x-md gap-y-xxs">
                  {limit.fixed ? null : <ContinueWith agents={desk?.agents ?? NO_AGENTS} current={limit.agent} onPick={(id) => { send.goOn(id, true); enter(); }} />}
                  <Button variant="text-link" size="inline" className="text-caption" data-desk-talk-retry="true" onClick={() => send.again()}>{t("desk.action.retry")}</Button>
                </span>
              ) : null}
              {blocked ? (
                <span className="mr-auto flex min-w-0 flex-wrap items-center gap-md">
                  <BlockedFix blocked={blocked} agent={runsOn} agents={desk?.agents ?? NO_AGENTS} profile={page?.switch?.agent ? (page.switch.profile ?? null) : (page?.profile ?? null)} actions={actions} />
                  {agentContinues(blocked) ? <ContinueWith agents={desk?.agents ?? NO_AGENTS} current={runsOn} onPick={(id) => { send.goOn(id, queued.length > 0); enter(); }} /> : null}
                </span>
              ) : !row ? bar : lead?.device && desk ? (
                // Its agent is its bot's, set on that device: the bar shows what it runs on and changes nothing.
                <DeskAgentBar agents={desk.agents} selection={{ agent: started, model: page?.model ?? null, effort: page?.effort ?? null }} still={t("deviceBot.bar.still", { name: lead.name, device: lead.device })} onAgent={noPick} onModel={noPick} onEffort={noPick} />
              ) : agent && desk && thread !== null ? (
                <SwitchAgentBar
                  onLoadModels={(agent, profile) => actions.deskModels(agent, profile, bot)}
                  agents={desk.agents}
                  current={{ agent: started, model: page?.model ?? null, effort: page?.effort ?? null, profile: page?.profile ?? null }}
                  waiting={page?.switch ?? null}
                  choice={page?.choice}
                  usage={usage}
                  onSwitch={(pick) => actions.deskThreadSwitch(thread, pick)}
                  onModel={(model) => actions.deskThreadSelect(thread, model, null)}
                  onEffort={(effort) => actions.deskThreadSelect(thread, null, effort)}
                />
              ) : null}
            </DraftComposer>
          </div>
        </div>
      </div>
      )}
    </FileDropZone>
  );
}

/**
 * The fix for what holds a box up, first in its row (contract, Q-5 widened: never a dead end): signed out, `로그인` starts
 * the agent in a tab of this machine's project with the box's profile, as Settings' sign-in does, and the agent shows its
 * own sign-in, the waiting words going once it reports signed in; with no project to start it in, its sign-in command to
 * copy, as the core says it of each of Hide Bot's agents (`login_command`), one a definition file adds included, which has
 * no row in Settings › Agents. Any other cause is Settings › Agents.
 */
function BlockedFix({ blocked, agent, agents, profile, actions }: { blocked: DeskThreadBlocked; agent: DeskAgentId | null; agents: readonly DeskAgent[]; profile: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const settings = <Button variant="text-link" size="inline" className="text-caption" data-desk-thread-agent-settings="true" onClick={() => actions.openSettings("agents")}>{t("desk.panel.blockedAction")}</Button>;
  if (blocked !== "signed_out" || agent === null) return settings;
  const rest = useShellStore.getState().rest;
  const device = localDeviceId(rest);
  const start = signInStart(startTargets(rest, useUiStore.getState().screen, t, true), device, agent);
  if (start) {
    return (
      <Button variant="text-link" size="inline" className="text-caption" data-desk-talk-sign-in={agent}
        onClick={() => actions.startAgent({ target: { checkoutPath: start.checkoutPath }, deviceId: device, provider: start.provider, launch: null, ...(profile ? { profile } : {}), requestId: startRequestId() })}>
        {t("desk.talk.signIn")}
      </Button>
    );
  }
  const command = agents.find((one) => one.id === agent)?.login_command;
  return command ? <FixCommand command={command} what={`${agent} sign-in command`} actions={actions} data-desk-talk-sign-in-command={agent} /> : settings;
}
