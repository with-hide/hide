// Hide Bot's room on screen, the code's Desk (PRD hide-bot-threads; PRD
// desk-2-ui, desk-own-desk): the center list of posts from `desk_threads`, a
// thread at the right read with `desk_thread_call` and written live through
// `desk_live.threads`, leading to its sessions in the Workspace, and a session opened beside Hide
// Bot with its own desk floating at its left edge (`DeskRoom`). The core
// decides every state, the desk's tabs included; this screen keeps what the
// operator is writing in each box, where the `@` menu is, the pages it read,
// and the room's window state (`deskRoom.ts`), which the core keeps only the
// widths of.

import { ChevronDownIcon, ChevronLeftIcon, FolderOpenIcon, LoaderCircleIcon, PlayIcon, XIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ComponentProps, type ReactNode, type RefObject } from "react";
import { useShallow } from "zustand/react/shallow";
import type { Actions } from "./actions";
import { answerPlace, fileCheckout, threadFolders, threadFoldersKey, type AnswerPlace, type ThreadProject } from "./answerPaths";
import { hostBridge, revealHost } from "./host";
import { windowDeviceId } from "./screenMachine";
import { namedText, quoteOf, quotedText } from "./deskQuote";
import { postHead, QuoteBand, type DeskPostMenu } from "./components/desk/post-menu";
import { useConversationFoot } from "./useConversationFoot";
import { threadPost, threadTabPlace } from "./threadTabs";
import { tabSurface } from "./recent";
import { deskOn, ENDED_JOB_STATES, threadTurnLine, laneCards, livePane, recordCard, type DeskItem, type DeskRecord, type DeskJob, type DeskOutput, type DeskQueuedMessage, type DeskSessionRef } from "./desk";
import { agentShowDesk, closeLastTab, DEFAULT_BOT, deskShown, deskThread, endTerminal, findsIn, followMoved, leftSession, openSession, outputNamed, rightSide, takeAnswer, takeReply, takeSeek, threadFilesPress, threadPick, type DeskLeftSession } from "./deskRoom";
import { DeskFindBar } from "./Overlays";
import { botOf, botThreads, handingCard, HIDE_FACE, roomProjects, roomRows, rowBot, rowBotFace } from "./deskBots";
import { nowParts, nowSections } from "./deskNow";
import { roomSent, threadSent } from "./components/desk/recall";
import { freshRows, leftLive, listRows, madeView, outputKey, threadRow } from "./deskThreads";
import { useDeskTyping, type DeskTypingBox } from "./deskTyping";
import { callDeskThreads, keptOnRefusal, type AskWay } from "./deskThreadCall";
import { DeskThreadList, type ListFailure } from "./components/desk/desk-thread-list";
import type { ChildWorkActions, RowPulls } from "./components/desk/thread-child-work";
import { useThreadRowMenu } from "./components/desk/thread-row-menu";
import { standingSessions, ThreadFilesButton, ThreadFolderPick, ThreadHead, ThreadPanelToggle, threadSessions, useDeskThreadPage, useThreadFilesRequest, type ThreadFolder, type ThreadSession, type ThreadSessionLine } from "./components/desk/desk-thread-panel";
import { ListHead } from "./components/desk/list-head";
import { FilesButton } from "./components/desk/desk-session";
import { openedFiles } from "./explorerOpened";
import { ThreadList, threadViews, type ThreadListActions } from "./components/desk/thread-list";
import { ThreadListRail } from "./components/desk/thread-list-rail";
import { DeskListColumn } from "./components/desk/list-column";
import type { ListColumnChange } from "./listColumn";
import { ThreadViews, type ViewOrigin } from "./components/desk/thread-views";
import { layoutDisplays, listKey, shownLine, staleListKeys, threadList, type ListSession, type ThreadListModel } from "./threadList";
import { AgentPrMark } from "./components/pr-mark";
import { activeDisplay } from "./areaLayout";
import { StoredMissionChip } from "./components/mission-chip";
import { agentProductName } from "./agentAdapters";
import type { DeskDraft } from "./ui";
import { agentOpenedHere, deskViewOf, pullRequestCard, DESK_SCREEN, type DeskOpenOptions, type DeskOpenSeen } from "./deskDesk";
import { CardOnDesk } from "./deskFront";
import { DeskViewAreas } from "./ViewAreas";
import { ExplorerTree, type ExplorerScope } from "./ExplorerTree";
import { ThreadPanel } from "./components/desk/thread-panel";
import { SessionChipProvider } from "./components/desk/session-chip";
import { useSessionChipSource } from "./sessionChipSource";
import { SessionHead, SessionRecordFoot } from "./components/desk/desk-session";
import { SessionTerminal } from "./components/desk/session-terminal";
import { conversationSleep } from "./sleep";
import { LineButton } from "./LinkSessions";
import { resumeBlock, resumeCheckout } from "./linkPanel";
import { resumeFailureText, resumeReason, resumeRequest, useSessionResume } from "./useSessionResume";
import { outputTrayViews, SessionPrMark, SessionViews, type TrayViews } from "./components/desk/output-shelf";
import { botGlance, GlanceCrumb, GlancePanel } from "./components/desk/glance-panel";
import { GlanceNow, GlanceNowLine } from "./components/desk/glance-now";
import { AutomationForm } from "./AutomationForm";
import { AutomationDialog, botAutomations, GlanceAutomations } from "./components/desk/glance-automations";
import { AutomationDetail } from "./AutomationScreen";
import { BotWeekDetail, BotWeekLine } from "./components/desk/bot-week";
import { StartFolder } from "./components/desk/start-folder";
import { automationRuns, botWeekRead, workedWeek } from "./botWeek";
import { rowPulls } from "./prMark";
import { allAgents, agentsByPane } from "./paneAgents";
import { commandLabel } from "./shortcutLabels";
import { projectPlace } from "./projects";
import { AnswerFolders } from "./components/desk/file-path-chip";
import { leaveDesk } from "./keyboard";
import { BotSettingsPanel, useRefusalWords } from "./BotWindows";
import { deskPostTray, keepSent, outgoing, pickCommand, pickMention, useComposerTray, type ComposerTray } from "./deskComposer";
import { resendKey, STAGE_LOST } from "./resendKey";
import { refusalText, stageDeskFiles } from "./attachments";
import { deskBoxSends, deskChosenAgent, deskSendRefusal } from "./deskBox";
import { DeskChat, DeskEmpty, DeskUserMessage, GoneThreads, type DeskChatActions, type DeskNoticeAction } from "./components/desk/desk-chat";
import { examplePost, exampleProject } from "./deskExamples";
import { ROW_FACE, ThreadAsks } from "./components/desk/thread-asks";
import { useThreadMission } from "./components/desk/thread-mission";
import { threadRunningWork, type RunningItem } from "./components/desk/running-work";
import { useThreadTray } from "./components/desk/thread-tray";
import { JOINED_ROOM, ThreadMessage, useMessageHover } from "./components/conversation/thread-message";
import { AuthorFace, AuthorName, authorKey } from "./components/desk/post-author";
import { botConnections, outsideReaches } from "./externalTools";
import { GlanceConnections } from "./components/desk/glance-connections";
import { coreMachineOwnName } from "./screenMachine";
import { ownWindow } from "./pairing";
import { DeskAgentBar, DeskComposer, DeskPermissionMenu } from "./components/desk/desk-composer";
import { QueueGroup } from "./components/desk/queue-group";
import { Separator } from "./components/ui/separator";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import type { MentionInputHandle } from "./components/desk/mention-input";
import { DeskChatColumn, DeskChatHead, DeskRoom } from "./components/desk/desk-room";
import { useComposerMenus } from "./components/desk/composer-menus";
import { DeskSettingsTab } from "./components/desk/desk-settings";
import { FileDropZone } from "./components/desk/file-drop";
import { useEscapeLayer } from "./components/ui/layer";
import { useInterfaceTranslation } from "./i18n/client";
import { machineName } from "./screenMachine";
import type { TFunction } from "i18next";
import { catalogOf, catalogWorkspaces, checkoutOfPane, localDeviceId, paneRowOf, type AgentRow, type DeskJobsSection, type DetailItem, type ViewDisplaySnapshot, type DeskAgent, type DeskAttachment, type DeskBotPart, type DeskGlanceFile, type DeskMention, type DeskThreadMade, type DeskThreadRow, type SessionPull, type SleepingSession, type SnapshotRest } from "./snapshot";
import { askingSession } from "./sessionWork";
import { taskListWord } from "./agentRow";
import { jobStateWords } from "./components/desk/desk-job-card";
import { useShellStore } from "./store";
import { focusTerminal } from "./terminals";
import { useUiStore } from "./ui";
import { AgentMark } from "./AgentMark";
import { DeskWideButton } from "./DeskPairControls";
import { Hint } from "./components/ui/tooltip";
import { ESCAPE_PLACE } from "./escapeStops";
import { pageLooked } from "./viewFocus";

const NO_JOBS: DeskJob[] = [];
const NO_GLANCE_FILES: readonly DeskGlanceFile[] = [];

/** Settings › 봇 (B4, B19, B21; hide-bot-threads B27; external-connections B43). */
export function DeskSettingsPage({ actions }: { actions: Actions }) {
  const desk = useShellStore((s) => s.desk);
  if (!desk) return null;
  return <DeskSettingsTab settings={desk.settings} onChange={(settings) => actions.deskSettings(settings)} />;
}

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

/**
 * Moves the room to the pane a gone session runs in again (`followMoved`),
 * before the screen paints, so the session panel and each of its actions
 * (files, terminal, input) reach the live session, never the gone pane.
 */
function useFollowMoved() {
  const moved = useShellStore((s) => s.deskJobs?.moved);
  useLayoutEffect(() => {
    if (moved?.length) useUiStore.getState().setDeskRoom((room) => followMoved(room, moved));
  }, [moved]);
}

/** A `답하기` press whose pane no longer runs a session the sidebar lists ends, before any later pane could take it. */
function useAnswerEndsWithItsPane() {
  const answer = useUiStore((s) => s.deskRoom.answer);
  const gone = useShellStore((s) => answer !== null && !agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).has(answer));
  useLayoutEffect(() => {
    if (gone && answer !== null) useUiStore.getState().setDeskRoom((room) => takeAnswer(room, answer));
  }, [gone, answer]);
}

/**
 * Stages a box's files and sends its words with them as one `desk_thread_call` `send` (PRD hide-bot-threads D-02,
 * B6, B22, B23): a new post with no `thread`, a reply with one. The words and the files leave the box only once the
 * core took them; a refusal keeps both and says why under the box.
 */
function useThreadSend({ thread, bot = null, setDraft, tray, agent, onSent }: {
  thread: number | null;
  /** The bot a new post goes to (PRD Hide Bot 2 D-06); a reply goes to its thread's. Null on a core before many bots. */
  bot?: string | null;
  setDraft: (draft: DeskDraft) => void;
  tray: ComposerTray;
  agent: string | null;
  onSent: (thread: number) => void;
}) {
  const { t, i18n } = useInterfaceTranslation();
  const [notice, setNotice] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  // The files Hide holds for this box until it sends them (B24): a cancelled post's, or a refused send's it already
  // took; a new post's are its own bot's box's (D-06).
  const postBot = bot ?? DEFAULT_BOT;
  const kept = useUiStore((s) => (thread === null ? s.deskPostKept[postBot] : s.deskKept[thread]) ?? NO_KEPT);
  const keptNow = () => {
    const state = useUiStore.getState();
    return (thread === null ? state.deskPostKept[postBot] : state.deskKept[thread]) ?? NO_KEPT;
  };
  const setKept = (files: readonly DeskAttachment[]) => (thread === null ? useUiStore.getState().setDeskPostKept(postBot, files) : useUiStore.getState().setDeskKept(thread, files));
  // A new post's key (B52): the same post sent again, after a lost answer or a staging hided emptied, makes one thread.
  const [postKey] = useState(resendKey);
  const send = (words: DeskDraft = currentDraft(thread, bot), restaged = false) => {
    if (sending && !restaged) return;
    const out = outgoing(words);
    const files = tray.outgoing();
    if (!files || (!out.text && files.length === 0 && kept.length === 0)) return;
    const stagedOrRefused = files.length > 0 ? stageDeskFiles(files.map(({ name, bytes }) => ({ name, bytes }))) : null;
    if (stagedOrRefused && "refused" in stagedOrRefused) return setNotice(refusalText(stagedOrRefused.refused, t));
    if (files.length > 0 && !stagedOrRefused) return setNotice(refusalText("forward_failed", t));
    const staged = stagedOrRefused;
    // The pictures this window sent stay drawn on their bubble while the page lives.
    if (staged) files.forEach((file, index) => keepSent(staged.stages[index]!, file.name, file.image));
    setNotice(null);
    setSending(true);
    const sentKept = kept.map((file) => file.path);
    // A post quoting one sends the quote as Markdown ahead of its words (PRD Hide Bot 2 D-29, B14): a reply its thread's
    // post, a new post a thread's (`인용해 말하기`, mission-135), which its new thread then carries.
    const quoteNow = () => (thread === null ? useUiStore.getState().deskPostQuotes[postBot] : useUiStore.getState().deskQuotes[thread]);
    const quote = quoteNow();
    const text = quote ? quotedText(quote, postHead(t, i18n.language, quote.who, quote.at_ms), out.text) : out.text;
    const call = { text, mentions: out.mentions.map(({ kind, id, name }) => ({ kind, id, name })), ...(staged ? { stages: staged.stages } : {}), ...(sentKept.length ? { kept: sentKept } : {}) };
    // A core before many bots takes neither `bot` nor `intent`.
    const intent = thread === null && bot !== null ? postKey.of(JSON.stringify({ bot, text, mentions: call.mentions, files: files.map((file) => file.id), kept: sentKept })) : null;
    void callDeskThreads({ send: thread === null ? (bot === null ? call : { ...call, bot, intent: intent! }) : { ...call, thread } }).then((answer) => {
      setSending(false);
      // Hided let its staging go (a restart): the same files are staged again and go with the same key, once.
      if (!answer.ok && answer.code === STAGE_LOST && files.length > 0 && !restaged) return send(words, true);
      if (!answer.ok) {
        // Files hided took before the refusal stay with the box as kept ones, no longer as uploads to send again.
        const back = keptOnRefusal(answer);
        if (back.length > 0) {
          files.forEach((file) => tray.remove(file.id));
          setKept([...keptNow().filter((one) => !back.some((file) => file.path === one.path)), ...back]);
        }
        return setNotice(deskSendRefusal(answer.code, agent, t));
      }
      postKey.taken();
      // Words typed while the post was on its way stay in the box.
      if (outgoing(currentDraft(thread, bot)).text === out.text) setDraft({ text: "", mentions: [] });
      if (quote && quoteNow() === quote) {
        if (thread === null) useUiStore.getState().setDeskPostQuote(postBot, null);
        else useUiStore.getState().setDeskQuote(thread, null);
      }
      files.forEach((file) => tray.remove(file.id));
      setKept(keptNow().filter((one) => !sentKept.includes(one.path)));
      onSent(answer.value.thread);
    });
  };
  /** `다시 시도`: the thread's message `id` again, its files going with it, a refusal said under the box (B34). */
  const again = (message: { id: number; text: string; mentions: readonly DeskMention[] }) => {
    if (thread === null || sending) return;
    setNotice(null);
    setSending(true);
    const mentions = message.mentions.map(({ kind, id, name }) => ({ kind, id, name }));
    void callDeskThreads({ send: { thread, text: message.text, mentions, again: message.id } }).then((answer) => {
      setSending(false);
      if (!answer.ok) setNotice(deskSendRefusal(answer.code, agent, t));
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
    // How it was answered (B52): a choice pressed, or the operator's own words even when they spell a choice; a core
    // before many bots reads it from the words.
    const named = useShellStore.getState().desk?.bots !== undefined;
    return callDeskThreads({ send: { thread, text, mentions: [], ask: card, ...(named ? { way } : {}) } }).then((answered) => {
      if (!answered.ok) setNotice(deskSendRefusal(answered.code, agent, t));
      return answered.ok;
    });
  };
  /** The kept files as the box's tiles draw them, each with its ✕. */
  const keptTiles = kept.map((file) => ({ name: file.name, path: file.path, size: file.bytes, onRemove: () => setKept(keptNow().filter((one) => one.path !== file.path)) }));
  return { send, again, answer, notice, sending, kept: keptTiles, clearNotice: () => setNotice(null) };
}

export function DeskScreen({ actions }: { actions: Actions }) {
  const usage = useShellStore((s) => s.usage);
  const { t } = useInterfaceTranslation();
  const desk = useShellStore((s) => s.desk);
  // Switched off while in front, the room goes and the panel before it comes back (B41).
  const off = desk !== null && !deskOn(desk);
  useEffect(() => {
    if (off) leaveDesk(actions);
  }, [off, actions]);
  const threads = useShellStore((s) => s.deskThreads);
  const jobs = useShellStore((s) => s.deskJobs?.jobs ?? NO_JOBS);
  // The room in front is one bot's (PRD Hide Bot 2 D-06, B7): its threads, its box and its agent.
  const roomBot = useUiStore((s) => s.deskRoom.bot);
  const bot = botOf(desk, roomBot);
  const botId = bot?.id ?? DEFAULT_BOT;
  // A core before many bots takes no `bot` field; its one room is the default bot's.
  const named = desk?.bots !== undefined;
  const filter = useShellStore((s) => s.desk?.lane.bot_filters?.[botId] ?? null);
  // The box's words are read where the box stands (`DraftComposer`), so a key draws the box and not the room's posts.
  const setDraft = useCallback((next: DeskDraft) => useUiStore.getState().setDeskDraft(botId, next), [botId]);
  const open = useUiStore((s) => s.deskRoom.thread);
  const scroller = useRef<HTMLDivElement>(null);
  const tray = useComposerTray(deskPostTray(botId));
  const byId = useMemo(() => Object.fromEntries(jobs.map((job) => [job.id, job])), [jobs]);
  // Older threads of this room's bot this window loaded with `이전 스레드 더 보기` (B46); another window's list is its own.
  const [older, setOlder] = useState<{ bot: string; rows: DeskThreadRow[]; more: boolean } | null>(null);
  // Another bot's room starts from its newest threads again.
  if (older && older.bot !== botId) setOlder(null);
  const [loadingOlder, setLoadingOlder] = useState(false);
  // A loaded older row read while it worked goes stale once it leaves the live rows, so it is read once more.
  const liveRows = threads?.live_rows ?? NO_ROWS;
  const wasLive = useRef<number[]>([]);
  useEffect(() => {
    const left = leftLive(wasLive.current, liveRows, older?.rows ?? NO_ROWS);
    wasLive.current = liveRows.map((row) => row.number);
    for (const number of left) {
      void callDeskThreads({ list: named ? { before: number + 1, bot: botId } : { before: number + 1 } }).then((answer) => {
        if (!answer.ok) return useShellStore.getState().noteDiagnostic(`desk thread list: ${answer.code}`);
        setOlder((now) => (now ? { ...now, rows: freshRows(now.rows, answer.value.rows) } : now));
      });
    }
  }, [liveRows, older]);
  // A refused 취소 or a failed `이전 스레드 더 보기`, said where it was pressed until the next press.
  const [listFailure, setListFailure] = useState<ListFailure | null>(null);
  const sweep = threads?.sweep_rev ?? 0;
  // A sweep can take a loaded row away: the window reads its list from the newest again.
  useEffect(() => setOlder(null), [sweep]);
  const listed = useMemo(() => (threads ? listRows(older?.rows ?? NO_ROWS, threads) : NO_ROWS), [threads, older]);
  const rows = useMemo(() => roomRows(listed, botId, filter), [listed, botId, filter]);
  // What ↑ calls back into the room's box: the operator's posts in this bot's room, whatever it is filtered to.
  const roomWords = useMemo(() => roomSent(listed, botId), [listed, botId]);
  const workingProject = bot?.project ?? null;
  const own = botThreads(threads, botId);
  // The head's chip names the project the room is filtered to as 개요's part does, from the core's parts, which list the
  // filtered project even with no thread; a core before them names it by its id.
  const picked = useMemo(() => {
    if (filter === null) return null;
    if (filter.kind === "no_project") return { label: t("deskBots.filter.none"), gone: false };
    const found = own?.parts?.find((part) => part.project?.id === filter.id)?.project;
    return { label: found?.label ?? filter.id, gone: found?.gone ?? false };
  }, [filter, own, t]);
  const more = older ? older.more : (own?.more ?? threads?.more ?? false);
  // What the room's box picks for the next post: the bot's own choice, else Hide Bot's one choice on an older core.
  const selection = bot?.selection ?? desk?.selection ?? NO_SELECTION;
  const agent = deskChosenAgent(selection, desk?.agents ?? NO_AGENTS);
  const canSend = deskBoxSends(agent) && !(threads?.unreadable ?? false);
  // Which first tasks the empty room offers: about a project once Hide lists one (`deskExamples.ts`).
  const hasProject = useShellStore((s) => catalogWorkspaces(s.rest).length > 0);
  const post = useThreadSend({
    thread: null,
    bot: named ? botId : null,
    setDraft,
    tray,
    agent: agent?.label ?? null,
    // The new post's thread opens where only 한눈에 stood; a thread open there stays (B11).
    onSent: (thread) => {
      stick.current = true;
      if (useUiStore.getState().deskRoom.thread === null) actions.openDeskThread(thread, botId);
    },
  });
  // The thread `인용해 말하기` quotes over the box; a new quote gives the box the keyboard, as `인용해 답글` does a thread's.
  const roomBox = useRef<MentionInputHandle>(null);
  const roomQuote = useUiStore((s) => s.deskPostQuotes[botId] ?? null);
  useEffect(() => {
    if (roomQuote) roomBox.current?.focus();
  }, [roomQuote]);

  const empty = listed.every((row) => rowBot(row) !== botId) && !more;
  const stick = useConversationFoot(scroller, `desk:threads:${botId}`, empty || desk === null);
  // A find over the room's posts (`DeskFindBar`): a hit on a post older than the listed ones reads back to it, and is
  // lit and brought to the middle once listed; the list stops following its foot.
  const roomFind = useShellStore((s) => s.sessionThreadFind);
  const roomPlace = useMemo(() => ({ bot: { room: botId } }), [botId]);
  const roomHit = useMemo(() => (roomFind && roomFind.item !== undefined && roomFind.term !== "" && findsIn(roomFind, { room: botId }) ? { thread: roomFind.item, term: roomFind.term, at: `${roomFind.index}/${roomFind.total}:${roomFind.item}` } : null), [roomFind, botId]);
  const roomHitListed = roomHit !== null && rows.some((row) => row.number === roomHit.thread);
  const roomReached = useRef<string | null>(null);
  useEffect(() => {
    if (roomHit === null) return;
    stick.current = false;
    if (roomHitListed || roomReached.current === roomHit.at) return;
    roomReached.current = roomHit.at;
    loadOlder(roomHit.thread);
  }, [roomHit?.at, roomHitListed]);
  useFollowMoved();
  useAnswerEndsWithItsPane();

  const preparing = useShellStore((s) => s.deskLive?.opening?.bots.includes(botId) ?? false);
  const send = (words: DeskDraft) => {
    if (!canSend) return;
    stick.current = true;
    post.send(words);
  };
  const cancel = (thread: number) => {
    setListFailure(null);
    void callDeskThreads({ cancel: { thread } }).then((answer) => {
      if (!answer.ok) {
        setListFailure({ kind: "cancel", thread });
        return useShellStore.getState().noteDiagnostic(`desk thread cancel: ${answer.code}`);
      }
      // The post comes back into the box as it was written, after anything the box holds now.
      const now = currentDraft(null, botId);
      setDraft(now.text.trim() === "" ? { text: answer.value.text, mentions: answer.value.mentions } : { text: `${now.text}\n${answer.value.text}`, mentions: [...now.mentions, ...answer.value.mentions] });
      const box = useUiStore.getState();
      box.setDeskPostKept(botId, [...(box.deskPostKept[botId] ?? NO_KEPT), ...answer.value.kept]);
    });
  };
  const threadMenu = useThreadRowMenu(actions, cancel);
  // `through`: every post back to that thread, a find's hit on an older post, in one read.
  const loadOlder = (through?: number) => {
    // A bot none of whose threads is among every bot's newest rows reads from its own newest (review round 1 of
    // room-projects-core): its 개요 and `› n개 더` send the operator here for them.
    const first = listed.find((row) => rowBot(row) === botId)?.number ?? Number.MAX_SAFE_INTEGER;
    if (loadingOlder || (through !== undefined && through >= first)) return;
    setLoadingOlder(true);
    setListFailure(null);
    const reach = through === undefined ? {} : { through };
    void callDeskThreads({ list: named ? { before: first, bot: botId, ...reach } : { before: first, ...reach } }).then((answer) => {
      setLoadingOlder(false);
      if (!answer.ok) {
        setListFailure({ kind: "read" });
        return useShellStore.getState().noteDiagnostic(`desk thread list: ${answer.code}`);
      }
      // Reading older rows keeps the operator where they read: the rows grow above the foot.
      stick.current = false;
      setOlder((now) => ({ bot: botId, rows: [...answer.value.rows, ...(now?.bot === botId ? now.rows : [])], more: answer.value.more }));
    });
  };

  const room = useRoomActions(actions);
  // The lines under a post's reply bar press as the same things do inside its thread, at that thread's left, which comes
  // to the right first as a press on the bar brings it (operator, thread #94, 2026-12-11): a session opens with the
  // keyboard in its box while it asks, and a mission chip opens the map on the thread's desk (operator 2026-12-10).
  const childWork = useCallback((thread: number): ChildWorkActions => {
    const opens = roomActions(actions, { thread, bot: botId });
    return { onSession: (pane, answer) => opens.pane(pane, { answer }), parts: deskPartActions(actions, opens, null) };
  }, [actions, botId]);
  // A post's bar ends in the PR mark of its sessions' pull requests, which opens one as the thread's list does, at that
  // thread's left as its lines do.
  const rowPulls = useMemo<RowPulls>(() => ({ of: (row) => row.made?.pulls ?? NO_MADE_PULLS, onOpen: (pull, thread) => roomActions(actions, { thread, bot: botId }).pull(pull) }), [actions, botId]);
  const openSessionPane = useUiStore((s) => leftSession(s.deskRoom));
  const chipSource = useSessionChipSource(room.session, openSessionPane);
  const place = useUiStore((s) => s.deskRoom);
  // 한눈에 folded with nothing at the right: the head carries the way to unfold it.
  const glanceFolded = useShellStore((s) => s.desk?.lane.bot_sides?.[place.bot]?.glance_folded ?? false) && place.thread === null && place.settings === null && place.automation === null && !place.now;
  useDeskAgentOpens();
  useDeskLastTab();

  if (!desk) return null;
  const composer = (
    <div className="flex min-w-0 flex-col gap-xs">
      {roomQuote ? <QuoteBand quote={roomQuote} onRemove={() => useUiStore.getState().setDeskPostQuote(botId, null)} /> : null}
      <DraftComposer
        thread={null}
        bot={botId}
        inputRef={roomBox}
        typing={{ bot: named ? botId : null }}
        actions={actions}
        agent={agent ?? null}
        opening={false}
        face={bot ?? HIDE_FACE}
        pickFirst={agent === undefined}
        label={bot && named ? t("desk.composer.labelOf", { name: bot.name }) : t("desk.composer.label")}
        placeholder={bot && named ? t("desk.composer.placeholderOf", { name: bot.name }) : t("desk.composer.placeholder")}
        tray={tray}
        kept={post.kept}
        sent={roomWords}
        notice={post.notice}
        preparing={preparing}
        held={!canSend || post.sending}
        onSend={send}
      >
        <DeskPermissionMenu permission={desk.settings.permission} agent={agent?.label ?? null} onPermission={(permission) => actions.deskPermission(permission)} />
        <Separator orientation="vertical" className="mx-xxs data-[orientation=vertical]:h-(--size-icon)" />
        <DeskAgentBar agents={desk.agents} selection={selection} usage={usage} pickFirst={agent === undefined} onAgent={(id, profile) => actions.deskSelect(id, null, null, botId, profile)} onModel={(model) => actions.deskSelect(null, model, null, botId)} onEffort={(effort) => actions.deskSelect(null, null, effort, botId)} />
      </DraftComposer>
    </div>
  );
  const head = (
    <DeskChatHead
      bot={named ? bot : null}
      now={nowParts(named ? own?.counts : threads?.counts)}
      picked={named && picked ? { ...picked, onClear: () => actions.deskBotFilter(botId, null) } : null}
      onNow={() => actions.deskOpenNow()}
      onGlance={glanceFolded ? () => actions.deskGlanceFold(false) : null}
    />
  );
  return (
    <SessionChipProvider source={chipSource}>
      <div className="flex min-h-0 min-w-0 flex-1" data-desk-screen="true">
        <DeskRoomView
          actions={actions}
          room={room}
          older={older?.rows ?? NO_ROWS}
          chat={(
            <DeskChatColumn head={head} find={<DeskFindBar actions={actions} place={roomPlace} />} composer={composer} tray={tray} scrollRef={scroller}>
              <DeskThreadList
                rows={rows}
                more={more}
                loading={loadingOlder}
                failure={listFailure}
                open={open}
                jobs={byId}
                empty={<DeskEmpty bot={bot} project={hasProject} onExample={(words) => { const example = examplePost(words, exampleProject(useShellStore.getState().rest, bot ?? null)); if (canSend) send(example); else setDraft(example); }} />}
                filtered={filter !== null && rows.length === 0 && !empty ? { onClear: () => actions.deskBotFilter(botId, null) } : null}
                onMore={() => loadOlder()}
                found={roomHit && rows.some((row) => row.number === roomHit.thread) ? roomHit : null}
                bot={bot}
                working={workingProject?.id ?? null}
                child={childWork}
                pulls={rowPulls}
                onOpen={(thread) => actions.openDeskThread(thread, botId)}
                onFilter={named ? (project: string) => actions.deskBotFilter(botId, { kind: "project", id: project }) : undefined}
                onAction={threadMenu.select}
                onCancel={cancel}
              />
              {threadMenu.dialog}
            </DeskChatColumn>
          )}
        />
      </div>
    </SessionChipProvider>
  );
}

type DraftComposerProps = Omit<ComponentProps<typeof DeskComposer>, "value" | "draft" | "inputRef" | "textRef" | "focused" | "menu" | "menuOpen" | "menuEmpty" | "menuIds" | "onMenuOpenChange" | "onChange" | "onCaret" | "onKeyDown" | "onSend" | "onRecall"> & {
  /** The thread a reply box writes in, or null for a bot room's new-post box. */
  thread: number | null;
  /** The bot whose room the new-post box is (`deskDrafts`); a reply box's words are its thread's. */
  bot: string;
  /** What the box tells the core while words are written in it (`useDeskTyping`). */
  typing: DeskTypingBox;
  actions: Actions;
  /** The agent the box's words go to, whose `/` commands its menu lists. */
  agent: DeskAgent | null;
  /** The agent is opening, so its `/` list may still change. */
  opening: boolean;
  /** The bot whose threads the `@` menu lists. */
  face: Parameters<typeof useComposerMenus>[0]["threads"];
  inputRef?: RefObject<MentionInputHandle | null>;
  /**
   * The box has no agent to send to (`deskChosenAgent`): the line under it says to pick one before anything is
   * sent, as the phone's box does, and its agent menu stands out (operator 2026-12-07, mission-135).
   */
  pickFirst?: boolean;
  onSend: (words: DeskDraft) => void;
};

/**
 * A bot box with its words (mission-132 bot-typing): the room's new-post box and a thread's reply box. The words are
 * the UI store's, written on every key as before, so a mention another screen adds, a switch of thread or bot and a
 * send all read the one draft; but only this component reads them, with everything that changes per key (the caret,
 * the `/` and `@` menus, the seat preload), so a key draws the box alone and not the posts or replies around it.
 */
function DraftComposer({ thread, bot, typing, actions, agent, opening, face, inputRef, pickFirst = false, notice, tray, onSend, children, ...composer }: DraftComposerProps) {
  const { t } = useInterfaceTranslation();
  const draft = useUiStore((s) => (thread === null ? s.deskDrafts[bot] : s.deskThreadDrafts[thread]) ?? EMPTY_DRAFT);
  const setDraft = (next: DeskDraft) => (thread === null ? useUiStore.getState().setDeskDraft(bot, next) : useUiStore.getState().setDeskThreadDraft(thread, next));
  const own = useRef<MentionInputHandle>(null);
  const box = inputRef ?? own;
  const [caret, setCaret] = useState(draft.text.length);
  const mentions = useShellStore((s) => s.deskMentions);
  const commandSection = useShellStore((s) => s.deskCommands);
  // Written in, the box opens the agent its next message goes to (mission-132), `준비 중` until it opened.
  const typed = useDeskTyping(typing, draft.text, actions.deskTyping);
  // The `/` and `@` menus, the same as a session's box has (`useComposerMenus`); a pick here is a chip in the draft.
  const writeDraft = (next: { draft: DeskDraft; caret: number }) => {
    setDraft(next.draft);
    setCaret(next.caret);
    box.current?.place(next.caret);
    box.current?.focus();
  };
  const menus = useComposerMenus({
    text: draft.text,
    caret,
    commands: agent ? { agent: agent.label, list: commandSection?.lists[agent.id] ?? null, unread: commandSection?.unread[agent.id] ?? null, opening } : null,
    onCommandsOpen: agent ? () => actions.deskCommandsCheck(agent.id) : undefined,
    mentions,
    projects: true,
    threads: face,
    onCommand: (at, command) => writeDraft(pickCommand(draft, at, command)),
    onMention: (at, mention) => writeDraft(pickMention(draft, at, mention)),
  });
  return (
    <DeskComposer
      {...composer}
      value={draft.text}
      draft={draft}
      inputRef={box}
      tray={tray}
      notice={notice}
      hint={pickFirst ? t("desk.composer.pickAgent") : null}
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
      onRecall={(words) => writeDraft({ draft: { text: words.text, mentions: [...words.mentions] }, caret: words.text.length })}
      onSend={() => onSend(draft)}
    >
      {children}
    </DeskComposer>
  );
}

const NO_ROWS: readonly DeskThreadRow[] = [];
const NO_SELECTION = { agent: null, model: null, effort: null };
/**
 * Where Desk's chips read their sessions (D-86): the sidebar's rows and
 * every card Desk has, so a chip in the chat or the session panel shows its
 * row's mark, dims once the row is gone, and opens its card under the
 * pointer; a press opens the session beside Desk, and the chip of the session
 * open there is ringed (frame J).
 */
/** The output a session's own line names, as `outputNamed` resolves it, on this machine's node. */
function outputOf(job: DeskJob | undefined, output: DeskOutput, place?: { device: string; checkout: string; folder: string } | null, viewId: string | null = null): DeskOutput {
  return outputNamed(job?.outputs ?? [], output, place ?? null, localDeviceId(useShellStore.getState().rest), viewId);
}

/** What a press in Desk opens (PRD desk-2-ui B2, B13, B16, B20, B47), at the left of the thread in front or of `PressedIn`'s. */
type RoomActions = {
  /** A card: its session at the left; `답하기` gives its input box the keyboard. */
  job: (job: DeskJob, answer?: boolean) => void;
  /**
   * A session a thread names by its pane, pressed by its mark, its chip, its line over the box, its card or its row in
   * the thread's list: at the left where it runs now, the thread staying at the right (operator decision 2026-12-09,
   * thread #66); one whose pane is gone opens its record there. `answer` gives its input box the keyboard; `terminal`
   * shows its terminal, as a row of the thread's list does (operator decision 2026-12-10, thread #80).
   */
  pane: (pane: string | null, how?: { answer?: boolean; terminal?: boolean }) => void;
  /** A mission chip: its map in front of Desk's desk. */
  mission: (missionId: string) => void;
  /** A card (a mission's map, a pull request's card): in front of Desk's desk. */
  card: (card: DetailItem) => void;
  /** A chip, a letter's name, a handed line: that session at the left, by its pane, or by the name its sidebar row carries. */
  session: (session: DeskSessionRef) => void;
  /** A pull request: its card tab on the desk, in the project that lists it (`openPullRequest`). */
  pull: (pull: { url: string; number: number }) => void;
};

/**
 * The thread a press belongs to when it is not the one in front: a part of its row in the room's list, its PR mark or
 * the lines under its bar (operator, thread #94, 2026-12-11). The thread comes to the right first, as a press on its bar
 * brings it, so what the press opens stands at its left, and the thread that stood there keeps its own (`kept` in
 * `deskRoom.ts`); null for a press inside the thread in front, or in the room's own desk.
 */
type PressedIn = { thread: number; bot: string } | null;

function useRoomActions(actions: Actions): RoomActions {
  return useMemo(() => roomActions(actions, null), [actions]);
}

function roomActions(actions: Actions, at: PressedIn): RoomActions {
  const front = () => {
    if (at) actions.openDeskThread(at.thread, at.bot);
  };
  const open = (pane: string, how: { answer?: boolean; terminal?: boolean } = {}) => {
    front();
    actions.openDeskSession(pane, how);
  };
  // A session that moved panes is opened where it runs now, as the left's own session follows it.
  const pane = (paneId: string | null, how: { answer?: boolean; terminal?: boolean } = {}) => {
    if (paneId === null) return useShellStore.getState().noteDiagnostic("desk session: the session pressed has no pane");
    open(livePane(useShellStore.getState().deskJobs?.moved, paneId), how);
  };
  const card = (item: DetailItem) => {
    front();
    actions.deskOpen({ kind: "card", card: item });
  };
  return {
    job: (job, answer = false) => {
      if (job.pane_id) open(job.pane_id, { answer });
      else useShellStore.getState().noteDiagnostic("desk job: no pane behind the card pressed");
    },
    pane,
    mission: (missionId) => card({ kind: "mission", mission: missionId }),
    card,
    // D-09, B9: a session is its sidebar row's; by its pane, else by the work name the row shows. A pane that is gone opens
    // the pane its session runs in now, else its record (frame K); a chip with no record cannot be pressed.
    session: (session) => {
      const state = useShellStore.getState();
      const pane = session.pane_id ? livePane(state.deskJobs?.moved, session.pane_id) : allAgents(state.agents, state.rest?.status?.remote).find((row) => row.identity_label === session.name)?.pane_id;
      if (!pane) return state.noteDiagnostic("desk session: no pane for the session pressed");
      open(pane);
    },
    pull: (pull) => {
      front();
      openPullRequest(actions, pull.url, `#${pull.number}`);
    },
  };
}

/**
 * The app's actions as Desk's parts call them (PRD desk-2-ui D-21, B8,
 * B20, B47): the pane head's chips, the ancestor path, the children chip and
 * the Explorer are the app's own, and only where they open something does
 * Desk differ: a mission, a PR or a file opens on Desk's own desk, a session
 * beside Desk.
 */
function useDeskPartActions(actions: Actions, room: RoomActions, scope: ExplorerScope | null): Actions {
  return useMemo(() => deskPartActions(actions, room, scope), [actions, room, scope]);
}

/** `useDeskPartActions`'s actions, whose opens of a mission, a PR or a session go where `room` opens them. */
function deskPartActions(actions: Actions, room: RoomActions, scope: ExplorerScope | null): Actions {
  // Every other action keeps the app's own object as `this`, so a method that calls another reaches the app's, never Desk's.
  const bound = Object.fromEntries(Object.entries(actions).map(([key, value]) => [key, typeof value === "function" ? value.bind(actions) : value])) as Actions;
  return {
    ...bound,
    ...(scope ? actions.explorerIn(scope.device, scope.checkout.path) : {}),
    openMission: (missionId: string) => room.mission(missionId),
    openSessionPullRequest: (pull: Parameters<Actions["openSessionPullRequest"]>[0]) => room.pull(pull),
    openPrCard: (projectId: string, number: number) => room.card({ kind: "pull_request", workspace_id: projectId, number }),
    followRelation: (_source: string, target: string) => room.pane(target),
    openAgent: (pane: string) => room.pane(pane),
    // An HTML file opens as its page unless the Explorer asks for its source, as the Workspace's does.
    openFile: (path: string, preview: boolean, source = false) => openExplorerFile(actions, scope, path, { preview, source }),
    openFileBeside: (path: string) => openExplorerFile(actions, scope, path, { beside: true, source: true }),
  };
}

/** A pull request's card on Desk's desk, in the project that lists it (the same PR is one tab, B14). */
function openPullRequest(actions: Actions, url: string, label: string) {
  const job = pullJob(useShellStore.getState().deskJobs, url);
  const listed = job?.outputs.find((output) => output.kind === "pr" && output.url === url);
  actions.deskOpen({ kind: "output", output: listed ?? { id: `pr:${url}`, kind: "pr", label, thumb: null, seen: true, pr_state: null, device_id: null, checkout: null, path: null, url }, project: job?.project.workspace_id ?? null });
}

/** The card of Desk that lists the pull request at `url` among its outputs, whose project it opens in. */
function pullJob(jobs: DeskJobsSection | null | undefined, url: string): DeskJob | undefined {
  return laneCards(jobs).find((one) => one.outputs.some((output) => output.kind === "pr" && output.url === url));
}

/** A file Desk's Explorer opened: on Desk's desk, under the session's checkout it lists (B37, B38). */
function openExplorerFile(actions: Actions, scope: ExplorerScope | null, path: string, options: DeskOpenOptions) {
  if (!scope) return useShellStore.getState().noteDiagnostic("desk explorer: no session checkout");
  actions.deskOpen({ kind: "file", device_id: scope.device, root: scope.checkout.path, path }, options);
}


/**
 * Desk's room with the session beside it and Desk's own desk (PRD desk-2-ui
 * B1-B26; PRD desk-own-desk B9, B13, B16, B18, B40): Escape hides the desk
 * through the shell's Escape owner, which gives the keyboard back to what
 * opened it, and never closes the panel beside the room. The desk
 * shows while the room says so and it holds a tab or the Explorer's column.
 */
function DeskRoomView({ actions, room, chat, older }: { actions: Actions; room: RoomActions; chat: React.ReactNode; /** The older rows the center list loaded, where an open thread past the newest finds its row. */ older: readonly DeskThreadRow[] }) {
  const { t } = useInterfaceTranslation();
  const place = useUiStore((s) => s.deskRoom);
  const lane = useShellStore((s) => s.desk?.lane ?? NO_WIDTHS);
  const view = useShellStore((s) => deskViewOf(s.rest, deskThread(place)));
  // What the left's tree lists (B37; Doop 12-04 ⑨, 3): a session's checkout or a project's folder; with no tree, the
  // checkout of the session at the left, where its Explorer's opens land.
  const tree = place.left?.tree ?? null;
  const leftPane = place.left?.session?.pane ?? null;
  const scopePlace = (rest: SnapshotRest | null) => (tree ? ("pane" in tree ? checkoutOfPane(rest, tree.pane) : projectPlace(rest, tree.project)) : leftPane ? checkoutOfPane(rest, leftPane) : null);
  const scopeCheckout = useShellStore((s) => scopePlace(s.rest)?.checkout ?? null);
  const scopeDevice = useShellStore((s) => scopePlace(s.rest)?.device ?? null);
  const scope = useMemo<ExplorerScope | null>(() => (scopeCheckout && scopeDevice ? { device: scopeDevice, checkout: scopeCheckout } : null), [scopeCheckout, scopeDevice]);
  const deskActions = useDeskPartActions(actions, room, scope);
  const shown = deskShown(place, view?.layout.display_count ?? 0);
  // What the thread at the right tells the left: its list, and the gone sessions it knows past the snapshot's caps (its
  // page's records), so one it names opens its record at the left too.
  const [known, setKnown] = useState<ThreadKnown | null>(null);
  const here = known !== null && known.thread === place.thread ? known : null;
  const records = here?.records ?? NO_RECORDS;
  const onThread = useCallback((next: ThreadKnown) => setKnown((was) => (was !== null && was.thread === next.thread && was.records === next.records && was.list === next.list && was.openOutput === next.openOutput && was.folders === next.folders ? was : next)), []);
  const session = place.left?.session ?? null;
  const listActions = useThreadListActions(actions, room, here?.openOutput ?? null, here?.list.viewKey ?? null);
  const origin = useViewOrigin();
  // A thread's left has its list in the column, unless the file tree took the column's place (frame 2, 파일 찾기); a list
  // with no line has no column, and what the left shows takes its width until a line comes, the column's kept width and
  // fold untouched (operator, thread #94, 2026-12-11).
  // While the desk's tabs stand in the content, the line of the tab in front is picked too (operator, thread #94,
  // 2026-12-11): a mission's map, a pull request's card, a browser or file tab, a View.
  const front = view && session === null && !(place.left?.views ?? false) ? (activeDisplay(view.layout)?.display ?? null) : null;
  const line = useShellStore((s) => (here && view && front ? shownLine(here.list, view, front, (pull) => pullRequestCard(s.rest, pull.url, pullJob(s.deskJobs, pull.url)?.project.workspace_id ?? null)) : null));
  const picked = { session: session?.pane ?? null, views: place.left?.views ?? false, line };
  const listed = here !== null && place.left !== null && !tree && here.list.count > 0;
  const listViews = useMemo(() => (here ? threadViews(here.list, listActions) : null), [here, listActions]);
  // The thread's `파일` at the list column head's right end, and in its folded rail's head (mission-152): the tree of a
  // project the thread touched turns the same column into the file tree; dimmed for a thread that touched none.
  const folders = here?.folders ?? NO_FOLDERS;
  const files = useThreadFiles(folders, actions);
  const [picking, onPicking] = useState(false);
  const headFiles = <ThreadFilesButton back folders={folders} shown={files.shown} remembered={files.remembered} chord={files.chord} picking={picking} onPicking={onPicking} onPress={files.press} onPick={files.pick} data-desk-list-files="true" />;
  const thisThread = t("desk.room.thisThread");
  const column = listed ? <><ListHead name={thisThread} label={thisThread} files={headFiles} data-desk-list-head="list" /><ThreadList model={here.list} views={listViews} picked={picked} actions={listActions} /></> : null;
  // The list folded to its rail, which the operator alone folds and unfolds (operator decision 2026-12-10); its head is
  // the folder, which unfolds the column on the tree, the column folding back as the tree closes (mission-152).
  const rail = listed ? <><ListHead compact name={thisThread} label={thisThread} files={headFiles} data-desk-list-head="rail" /><ThreadListRail model={here.list} views={listViews} picked={picked} actions={listActions} onUnfold={() => actions.deskListColumn({ list_folded: false })} /></> : null;
  // The tree's head: its open folder and what it lists, a project the thread touched (its name the pick of another when
  // the thread touched several) or the checkout of the session at the left, and the list icon that turns it back.
  const treeLabel = useShellStore((s) => (tree && scope ? ("project" in tree ? (catalogWorkspaces(s.rest).find((row) => row.id === tree.project)?.label ?? scope.checkout.label) : (scope.checkout.branch ?? scope.checkout.label)) : ""));
  const treeBack = tree && "pane" in tree
    ? <Hint label={t("panes.lane.toList")} shortcut={files.chord ?? undefined}><FilesButton back open data-desk-list-files="true" onClick={() => actions.deskToggleExplorer()} /></Hint>
    : headFiles;
  const treeName = tree && "project" in tree && folders.length > 1 ? (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="sm" className="-ml-xs h-(--size-control-compact) min-w-0 gap-xxs px-xs text-caption font-medium text-foreground" data-desk-list-tree-pick="true">
          <span className="min-w-0 truncate">{treeLabel}</span>
          <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
        </Button>
      </DropdownMenuTrigger>
      <ThreadFolderPick folders={folders} shown={files.shown} onPick={files.pick} />
    </DropdownMenu>
  ) : treeLabel;
  const treeHead = tree && scope ? <ListHead mark={<FolderOpenIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />} name={treeName} label={`${treeLabel} · ${scope.checkout.path}`} files={treeBack} data-desk-list-head="tree" /> : null;
  const views = here && place.left?.views ? <ThreadViews outputs={here.list.views?.all ?? NO_OUTPUTS} more={here.list.views?.more ?? false} origin={origin} onOpen={here.openOutput} /> : null;
  const side = rightSide(place, lane.bot_sides?.[place.bot]?.glance_folded ?? false);
  // A session at the left keeps Escape for itself (its ■, its terminal), so it is no Escape layer and Escape never folds
  // it (keyboard.ts); its `✕`, the dim and ⌘E do. The desk's tabs dim the rest and Escape hides them first; they are
  // where the operator works, so they cover nothing for the close chords, and ⌘W closes a tab (B6).
  useEscapeLayer(shown && session === null, () => actions.deskHideDesk(), false, true);
  // The keyboard goes back to the card or chip that opened the desk.
  const opener = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    if (shown) {
      if (!opener.current) opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      return;
    }
    const back = opener.current;
    opener.current = null;
    if (back?.isConnected) back.focus();
  }, [shown]);
  return (
    <>
    <DeskRoom
      chat={chat}
      widths={lane}
      expanded={place.left?.expanded ?? false}
      glance={side === "glance" || side === "now"}
      side={side === "settings" && place.settings ? <BotSettingsPanel key={place.settings.id} open={place.settings} actions={actions} onClose={() => actions.closeBotSettings(place.settings!)} standing={() => useUiStore.getState().deskRoom.settings === place.settings} /> : side === "automation" && place.automation !== null ? <DeskAutomationSide key={place.automation} id={place.automation} actions={actions} /> : side === "now" ? <DeskNow key={place.bot} actions={actions} bot={place.bot} older={older} /> : side === "thread" && place.thread !== null ? <DeskThreadView key={place.thread} thread={place.thread} older={older} actions={actions} room={room} onThread={onThread} /> : side === "glance" ? <DeskGlance key={place.bot} actions={actions} room={room} bot={place.bot} older={older} /> : null}
      panel={shown ? (
        <DeskDeskView view={view} actions={deskActions} scope={tree ? scope : null} treeHead={treeHead} column={column} rail={rail} lane={lane} onColumn={(change) => actions.deskListColumn(change)} expanded={place.left?.expanded ?? false} session={session}>
          {session ? <DeskSessionPanel key={session.pane} session={session} records={records} expanded={place.left?.expanded ?? false} actions={actions} deskActions={deskActions} room={room} /> : views}
        </DeskDeskView>
      ) : null}
      strip={side === "thread" ? <ThreadStrip onBack={() => actions.deskHideDesk()} /> : null}
      onDim={() => actions.deskHideDesk()}
      onWidth={(panel, width) => actions.deskLaneWidth(panel, width)}
    />
    <DeskAutomationEdit bot={place.bot} editing={place.editing} actions={actions} />
    </>
  );
}

/** What the thread at the right tells the room's left: its list, the gone sessions its page knows, how one of its Views opens, and the projects its `파일` offers. */
type ThreadKnown = { thread: number; records: readonly DeskRecord[]; list: ThreadListModel; openOutput: (output: DeskOutput) => void; folders: readonly ThreadFolder[] };

/** What a line of the thread's list opens, each as the same press elsewhere in the room opens it. */
function useThreadListActions(actions: Actions, room: RoomActions, openOutput: ((output: DeskOutput) => void) | null, key: ((output: DeskOutput) => string) | null): ThreadListActions {
  return useMemo(() => ({
    onView: (output) => {
      if (!openOutput) return useShellStore.getState().noteDiagnostic("desk list: no thread to open the View of");
      openOutput(output);
    },
    onViewClose: (output) => {
      if (!key) return useShellStore.getState().noteDiagnostic("desk list: no thread list to clear the View from");
      actions.deskListClear(key(output));
    },
    onViewsAll: () => actions.deskShowViews(),
    onMission: room.mission,
    // A session's row opens it as every way in does, on its terminal (`openSession`); one asleep or ended has no
    // terminal to show and opens on its conversation or its record (operator decision 2026-12-10, thread #80).
    onSession: (pane) => room.pane(pane),
    onClear: (pane) => actions.deskListClear(listKey({ session: pane })),
    onWorkspace: (pane) => actions.openAgent(pane),
    onEnd: (pane) => actions.closeSession(pane),
    onPull: room.pull,
    onTab: (display) => actions.deskFocusTab(display.id),
  }), [actions, room, openOutput, key]);
}

/**
 * Who opened a View and when, for 볼 것 all's cards, as the core's record of its Views says (`desk_jobs.glance.files`):
 * the session by its sidebar row's name, else its card's, the bot for one its own agent opened; nothing for a View the
 * record does not hold, so no name or time is made up.
 */
function useViewOrigin(): (output: DeskOutput) => ViewOrigin | null {
  const files = useShellStore((s) => s.deskJobs?.glance.files ?? NO_GLANCE_FILES);
  const jobs = useShellStore((s) => s.deskJobs);
  const agents = useShellStore((s) => s.agents);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const desk = useShellStore((s) => s.desk);
  return useMemo(() => {
    const rows = agentsByPane(allAgents(agents, remote));
    const cards = laneCards(jobs);
    return (output: DeskOutput) => {
      const file = files.find((one) => one.id === output.id && one.device_id === output.device_id && one.checkout === output.checkout);
      if (!file) return null;
      const bot = file.bot ? desk?.bots?.find((one) => one.id === file.bot)?.name ?? null : null;
      const who = file.pane_id === null ? bot : (rows.get(file.pane_id)?.identity_label ?? cards.find((card) => card.pane_id === file.pane_id)?.title ?? null);
      return { who, at: file.opened_at_unix_ms ?? null };
    };
  }, [files, jobs, agents, remote, desk]);
}

/** A thread shrunk to its strip in a narrow room while the left takes the rest (frame 2, 좁은 창): `‹` folds the left and the thread stands again. */
function ThreadStrip({ onBack }: { onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center bg-sidebar pt-xs" data-desk-thread-strip="true">
      <Hint label={t("desk.opened.back")} side="left">
        <Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={t("desk.opened.back")} onClick={onBack} data-desk-thread-strip-back="true"><ChevronLeftIcon /></Button>
      </Hint>
    </div>
  );
}

/**
 * An automation pressed inside the room (mission-135 bot-side-automation, operator 2026-12-07): the automation screen's
 * own detail at the right side's width under `‹ 개요 › 자동화`, which goes back to 개요; a run row there opens its
 * thread in the same place and `편집` stands the form in a dialog over the bot. Once the automation is gone, removed
 * here or anywhere, 개요 stands again.
 */
function DeskAutomationSide({ id, actions }: { id: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const section = useShellStore((s) => s.automations);
  const automation = section?.items.find((one) => one.id === id) ?? null;
  const gone = section !== null && automation === null;
  useEffect(() => {
    if (gone && useUiStore.getState().deskRoom.automation === id) actions.deskGlanceBack();
  }, [gone, id, actions]);
  // Removed here, 개요 stands again once the section no longer holds it (above).
  const place = useMemo(() => ({ onBack: null, onEdit: () => actions.editAutomation(id, "bot"), onRemoved: () => undefined }), [actions, id]);
  // The way back stands whatever the section holds, so a side whose automations have not come yet still leads back.
  return (
    <section className="@container/missions flex min-h-0 flex-1 flex-col" aria-label={automation?.name ?? t("automationScreen.title")} data-desk-automation-side={id}>
      <GlanceCrumb title={t("automationScreen.title")} onBack={() => actions.deskGlanceBack()} />
      {automation ? <AutomationDetail automation={automation} run={null} actions={actions} place={place} /> : null}
    </section>
  );
}

/**
 * `편집` pressed inside the room (mission-135 bot-side-automation): the automation screen's form in the dialog `＋ 새
 * 자동화` opens over the bot; a save or a cancel puts it away, and so does the automation going, or leaving this bot.
 */
function DeskAutomationEdit({ bot, editing, actions }: { bot: string; editing: string | null; actions: Actions }) {
  const section = useShellStore((s) => s.automations);
  const automation = editing === null ? null : (section?.items.find((one) => one.id === editing) ?? null);
  const stays = automation !== null && automation.bot?.id === bot;
  useEffect(() => {
    if (editing !== null && section !== null && !stays) actions.closeAutomationEdit();
  }, [editing, section, stays, actions]);
  return (
    <AutomationDialog open={stays} onClose={() => actions.closeAutomationEdit()}>
      {stays && section ? <AutomationForm key={automation.id} section={section} automation={automation} dialog={{ bot, close: () => actions.closeAutomationEdit() }} actions={actions} /> : null}
    </AutomationDialog>
  );
}

/**
 * A Hide Bot thread at the room's right (PRD hide-bot-threads D-15, B11-B16; final.html ⑥⑦): its two-row head, then its
 * replies with its own box. A session it names opens at the room's left, the thread staying here, and its head leads to
 * the Workspace (operator decision 2026-12-09, thread #66). A thread the core no longer keeps closes, and 한눈에 stands
 * there again (B45).
 */
function DeskThreadView({ thread, older, actions, room, onThread }: { thread: number; older: readonly DeskThreadRow[]; actions: Actions; room: RoomActions; /** Hears what the left draws of the thread: its list, and the gone sessions its page knows, which the left opens their records from. */ onThread: (known: ThreadKnown) => void }) {
  const { t } = useInterfaceTranslation();
  const section = useShellStore((s) => s.deskThreads);
  const listed = useMemo(() => threadRow(thread, section, older), [thread, section, older]);
  const read = useDeskThreadPage(thread, listed?.rev ?? null, section?.sweep_rev ?? null);
  const hasTab = useShellStore((s) => threadTabPlace(s.rest, thread) !== null);
  const row = listed ?? read.page?.row ?? null;
  // The thread's posts' right-click, its first post's in the head too; a quote lands in the replies' box (B12, B14).
  const desk = useShellStore((s) => s.desk);
  const box = useRef<MentionInputHandle>(null);
  const posts = usePostMenu(thread, row ? rowBotFace(row, desk).name : "", actions, box);
  const live = useShellStore((s) => s.deskJobs?.jobs ?? NO_JOBS);
  const cards = useMemo(() => {
    const all: Record<string, DeskJob> = {};
    for (const card of read.page?.cards ?? []) all[card.id] = card;
    for (const one of read.page?.spawned ?? []) if (one.card) all[one.job_id] = one.card;
    // What the snapshot carries now wins over what the page read carried then.
    for (const card of live) all[card.id] = card;
    return all;
  }, [read.page, live]);
  const sessions = useMemo(() => threadSessions(read.page, cards), [read.page, cards]);
  const records = read.page?.records ?? NO_RECORDS;
  const open = useMemo(() => ({ sessions, records }), [sessions, records]);
  const gone = read.state === "gone";
  // A thread no longer kept is dimmed wherever this thread names it, its first post too (B20).
  const goneThreads = useMemo<ReadonlySet<number>>(() => new Set(read.page?.gone_threads ?? []), [read.page?.gone_threads]);
  useEffect(() => {
    if (!gone) return;
    actions.deskCloseSession();
    // A swept thread takes no more replies, so its unsent words go with it.
    useUiStore.getState().setDeskThreadDraft(thread, EMPTY_DRAFT);
  }, [gone, actions, thread]);
  // The projects the thread worked in are the core's record (`row.projects`); the folders its bot's own words read a
  // relative path under are what the bot opened in it, then those projects' homes (`threadFolders`, operator 2026-12-04).
  const snapshot = useShellStore((s) => s.rest);
  const glance = useShellStore((s) => s.deskJobs?.glance.files ?? NO_GLANCE_FILES);
  const projects = row?.projects ?? NO_PROJECTS;
  const treeFolders = useThreadTreeFolders(projects);
  const latest = useMemo(() => threadFolders(snapshot, projects, glance.filter((file) => file.thread === thread)), [snapshot, projects, glance, thread]);
  // Kept while its content holds (its key names it all), so each reply reads its relative paths again only when the folders change.
  const foldersKey = threadFoldersKey(latest);
  const folders = useMemo(() => latest, [foldersKey]);
  const findPlace = useMemo(() => ({ bot: { thread } }), [thread]);
  const lines = useThreadSessionLines(sessions);
  // What the thread's sessions made, as the core decided it on its row (`made`), read for its list, its head's chips and
  // the tray over its box (볼 것); a View opens in the project its session works in, as the core listed it.
  const madeOutputs = row?.made?.outputs ?? NO_MADE_OUTPUTS;
  const openOutput = useCallback((output: DeskOutput) => {
    const listed = madeOutputs.find((one) => outputKey(one) === outputKey(output));
    if (!listed) throw new Error(`View ${output.id} is not one the thread listed`);
    actions.deskOpen({ kind: "output", ...madeView(listed) });
  }, [actions, madeOutputs]);
  const views = useMemo<TrayViews | null>(() => outputTrayViews(madeOutputs, openOutput), [madeOutputs, openOutput]);
  const list = useThreadListModel(thread, row, sessions);
  // A cleared View that changed since (opened again, or looked at) is let go, so it does not leave the list again once read.
  const cleared = useUiStore((s) => s.deskRoom.left?.cleared ?? NO_PANES);
  const viewKey = list.viewKey;
  useEffect(() => {
    const stale = staleListKeys(cleared, madeOutputs, viewKey);
    if (stale.length > 0) actions.deskListForget(stale);
  }, [cleared, madeOutputs, viewKey, actions]);
  useEffect(() => onThread({ thread, records, list, openOutput, folders: treeFolders }), [onThread, thread, records, list, openOutput, treeFolders]);
  // Open while the left is drawn, as ⌘E and the toggle read it (`toggleLeft`).
  const deskTabs = useShellStore((s) => deskViewOf(s.rest, thread)?.layout.display_count ?? 0);
  const leftOpen = useUiStore((s) => deskShown(s.deskRoom, deskTabs));
  const listChord = useShellStore((s) => commandLabel("toggle_lane", s.rest?.ui_state)) || null;
  // Its chips read the gone sessions its page keeps past the snapshot's caps too, so an ended one still opens (D-28).
  const chips = useSessionChipSource(room.session, null, records);
  if (!row) return <p className="m-auto px-md text-caption text-muted-foreground" data-desk-thread-reading={thread}>{t(read.state === "failed" ? "desk.panel.readFailed" : "desk.panel.reading")}</p>;
  // `작업공간 ↗` while the thread has a tab or a session standing anywhere, a device's included.
  const workspace = hasTab || lines.length > 0 ? { lines, onOpen: () => openThreadWorkspace(actions, thread, lines), onSession: (session: ThreadSession) => room.pane(session.pane) } : null;
  return (
    <AnswerFolders.Provider value={folders}>
    <GoneThreads.Provider value={goneThreads}>
    <SessionChipProvider source={chips}>
    <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-background" data-hide-bot-thread={thread}>
      <ThreadMade made={row.made} folders={treeFolders} actions={actions} room={room}>
        {(chips, files) => (
          <ThreadHead
            thread={thread}
            title={row.title}
            post={threadPost(row)}
            panel={<ThreadPanelToggle open={leftOpen} count={list.count} chord={listChord} asks={row.mark === "turn" && !row.mark_read} unseen={madeOutputs.some((output) => !output.seen)} onToggle={() => actions.deskToggleList()} />}
            workspace={workspace}
            chips={chips}
            files={files}
            onClose={() => actions.deskCloseSession()}
          />
        )}
      </ThreadMade>
      <DeskFindBar actions={actions} place={findPlace} />
      <ThreadReplies key={thread} thread={thread} row={row} read={read} cards={cards} open={open} views={views} actions={actions} room={room} box={box} posts={posts} />
    </div>
    </SessionChipProvider>
    </GoneThreads.Provider>
    </AnswerFolders.Provider>
  );
}

/** A session as a list draws it: its sidebar row's name, the mark its card or row wears, and that mark in the task list's words; an ended one in its card's words. */
function sessionLine(t: TFunction<"translation">, pane: string, card: DeskJob | null, row: AgentRow | undefined): ListSession | null {
  if (!card && !row) return null;
  const ended = card !== null && ENDED_JOB_STATES.has(card.state);
  const mark = ended ? null : (card?.mark ?? row?.mark ?? null);
  const read = card?.mark_read ?? false;
  const words = (ended ? null : taskListWord(t, mark, read)) ?? (card ? jobStateWords(t, card) : "");
  return { pane, name: row?.identity_label ?? card?.title ?? pane, mark, read, words, ended, agent: card?.agent_kind ?? row?.agent_kind ?? null, rank: row?.state.tree_rank ?? null };
}

/**
 * The sessions `작업공간 ↗` marks, standing somewhere, each named by its sidebar row, a device's row included, and its
 * state said in the task list's words (`taskListWord`); one whose mark says no state says what its card says.
 */
function useThreadSessionLines(sessions: readonly ThreadSession[]): ThreadSessionLine[] {
  const { t } = useInterfaceTranslation();
  const agents = useShellStore((s) => s.agents);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  return useMemo(() => {
    const rows = agentsByPane(allAgents(agents, remote));
    return standingSessions(sessions).flatMap((session) => {
      const line = session.pane ? sessionLine(t, session.pane, session.card, rows.get(session.pane)) : null;
      return line ? [{ session, name: line.name, words: line.words }] : [];
    });
  }, [sessions, agents, remote, t]);
}

/**
 * The thread's list (`threadList`, operator decision 2026-12-09, thread #66): its Views, the missions it records with
 * their Conductors and the workers opened at its left, the sessions it started, its pull requests and its desk's
 * browser and file tabs, each session with the state its card or row already says.
 */
function useThreadListModel(thread: number, row: DeskThreadRow | null, sessions: readonly ThreadSession[]): ThreadListModel {
  const { t } = useInterfaceTranslation();
  const agents = useShellStore((s) => s.agents);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const jobs = useShellStore((s) => s.deskJobs);
  const kept = useShellStore((s) => (s.rest?.missions?.failed ? null : s.rest?.missions?.items));
  const view = useShellStore((s) => deskViewOf(s.rest, thread));
  const left = useUiStore((s) => s.deskRoom.left);
  const glance = useShellStore((s) => s.deskJobs?.glance.files ?? NO_GLANCE_FILES);
  return useMemo(() => {
    const rows = agentsByPane(allAgents(agents, remote));
    const cards = new Map(laneCards(jobs).flatMap((card) => (card.pane_id ? [[card.pane_id, card] as const] : [])));
    // A mission is drawn from the core's record of it, so none is listed while the record cannot be read.
    const missions = (row?.missions ?? row?.made?.missions ?? NO_MADE_MISSIONS).flatMap((id) => kept?.find((one) => one.id === id) ?? []);
    const opened = left?.opened ?? NO_PANES;
    const lines = new Map<string, ListSession>();
    for (const session of sessions) {
      const line = session.pane ? sessionLine(t, session.pane, session.card, rows.get(session.pane)) : null;
      if (line) lines.set(line.pane, line);
    }
    for (const pane of [...missions.map((mission) => mission.conductor.pane_id), ...opened]) {
      const line = lines.has(pane) ? null : sessionLine(t, pane, cards.get(pane) ?? null, rows.get(pane));
      if (line) lines.set(pane, line);
    }
    // When an agent last opened each of the thread's Views, as the core's record of Views stamps it, which keeps a line
    // cleared with × apart from the same View opened again.
    const stamps = new Map((row?.made?.outputs ?? NO_MADE_OUTPUTS).flatMap((output) => {
      const at = glance.find((file) => file.id === output.id && file.device_id === output.device_id && file.checkout === output.checkout)?.opened_at_unix_ms;
      return at ? [[output.id, at] as const] : [];
    }));
    return threadList({
      outputs: row?.made?.outputs ?? NO_MADE_OUTPUTS,
      more: row?.made?.more ?? false,
      stamps,
      missions,
      started: sessions.flatMap((session) => (session.pane ? [session.pane] : [])),
      opened,
      lines,
      cleared: new Set(left?.cleared ?? NO_PANES),
      pulls: row?.made?.pulls ?? NO_MADE_PULLS,
      desk: view ? { device_id: view.device_id, path: view.path, displays: layoutDisplays<ViewDisplaySnapshot>(view.layout.root) } : null,
    });
  }, [agents, remote, jobs, kept, view, left, glance, row, sessions, t]);
}

const NO_PANES: readonly string[] = [];

/**
 * The head's chips and `파일` (PRD Hide Bot 2 D-43, B47; operator decision 2026-12-09, thread #66): each mission the
 * thread's sessions lead, as the core decided it on its row (`DeskThreadRow.made`), drawn as Desk's chip from the
 * core's record of it, and one PR mark over their pull requests, the one a sidebar row and a reply bar draw, each
 * opening what it names at the thread's left at once, as its line of the thread's list does (`room`; operator, thread
 * #94, 2026-12-11): one pull request its card, several a small list under the mark first, a pick opening that card;
 * and `파일` for the projects the catalog lists of those its sessions went to.
 */
function ThreadMade({ made, folders, actions, room, children }: { made: DeskThreadMade | undefined; folders: readonly ThreadFolder[]; actions: Actions; room: RoomActions; children: (chips: ReactNode, files: ReactNode) => ReactNode }) {
  const kept = useShellStore((s) => (s.rest?.missions?.failed ? null : s.rest?.missions?.items));
  // A mission is drawn from the core's record of it, as its Conductor's pane head draws it, so no count is invented while the record cannot be read.
  const missions = (made?.missions ?? NO_MADE_MISSIONS).flatMap((id) => kept?.find((one) => one.id === id) ?? []);
  const pulls = made?.pulls ?? NO_MADE_PULLS;
  const request = useUiStore((s) => s.deskFilesRequest);
  const files = useThreadFiles(folders, actions);
  const { picking, onPicking } = useThreadFilesRequest(request, files.press);
  const chips = missions.length === 0 && pulls.length === 0 ? null : (
    <>
      {missions.map((mission) => <StoredMissionChip key={mission.id} mission={mission} lines={1} onOpen={room.mission} />)}
      {pulls.length > 0 ? <span className="flex shrink-0" data-desk-thread-pulls={pulls.length}><AgentPrMark agent={null} pulls={pulls} side="bottom" onOpen={room.pull} /></span> : null}
    </>
  );
  return children(chips, folders.length > 0 ? <ThreadFilesButton folders={folders} shown={files.shown} remembered={files.remembered} chord={files.chord} picking={picking} onPicking={onPicking} onPress={files.press} onPick={files.pick} /> : null);
}

/** A project the catalog still lists, of those a thread's sessions went to, as its `파일` offers it: its folder is its home checkout's. */
function useThreadTreeFolders(projects: readonly ThreadProject[]): ThreadFolder[] {
  const snapshot = useShellStore((s) => s.rest);
  // A project the catalog no longer lists (removed, its machine away) has no folder to show, so it is left out.
  return useMemo<ThreadFolder[]>(() => projects.flatMap((project) => {
    const place = projectPlace(snapshot, project.id);
    return place ? [{ id: project.id, label: project.label, path: place.checkout.path }] : [];
  }), [projects, snapshot]);
}

/**
 * A thread's `파일`, wherever it is pressed (operator decision 2026-12-12, mission-152): its head row, its list column
 * head, that column's folded rail and ⇧⌘E all act by the one rule (`threadFilesPress`), `press` answering whether the
 * pick is asked for; `pick` opens a project the pick names; `shown` is the project whose tree stands in the column, and
 * `remembered` the project the thread opened last, still listed.
 */
function useThreadFiles(folders: readonly ThreadFolder[], actions: Actions) {
  const ids = useMemo(() => folders.map((folder) => folder.id), [folders]);
  const shown = useUiStore((s) => { const tree = s.deskRoom.left?.tree; return tree != null && "project" in tree ? tree.project : null; });
  const remembered = useUiStore((s) => threadPick(s.deskRoom, ids));
  const chord = useShellStore((s) => commandLabel("toggle_lane_explorer", s.rest?.ui_state)) || null;
  const press = useCallback(() => {
    const next = threadFilesPress(useUiStore.getState().deskRoom, ids);
    if (next.kind === "none") useShellStore.getState().noteDiagnostic("desk files: the thread's replies list no project's folder");
    if (next.kind === "toggle") actions.deskToggleProjectFiles(next.project);
    return next.kind === "pick";
  }, [ids, actions]);
  const pick = useCallback((project: string) => actions.deskToggleProjectFiles(project), [actions]);
  return { shown, remembered, chord, press, pick };
}

const NO_MADE_MISSIONS: readonly string[] = [];
const NO_MADE_OUTPUTS: NonNullable<DeskThreadMade["outputs"]> = [];
const NO_MADE_PULLS: NonNullable<DeskThreadMade["pulls"]> = [];

/** What a thread knows of the sessions it started: their panes and cards, and the records of the ones whose pane is gone. */
type ThreadOpen = { sessions: readonly ThreadSession[]; records: readonly DeskRecord[] };

/**
 * `작업공간 ↗` (final.html ⑦): the thread's tab in front in the Workspace, the keyboard on the pane last used there,
 * its crumb `<bot> › #n` leading back; a thread with no tab, its sessions in tabs of their own on a device, goes to the
 * first of them.
 */
function openThreadWorkspace(actions: Actions, thread: number, lines: readonly ThreadSessionLine[]) {
  const place = threadTabPlace(useShellStore.getState().rest, thread);
  if (place) return actions.openSurface(tabSurface(place.checkout, place.tabId, place.deviceId));
  const first = lines.find((line) => line.session.pane !== null);
  if (first?.session.pane) actions.openAgent(first.session.pane);
}

/** A chip pressed in a thread (B14, B19): a session at the left, whoever started it, a thread at the right, the rest as anywhere in the room. */
function threadMention(actions: Actions, room: RoomActions, mention: DeskMention) {
  if (mention.kind === "thread") {
    const number = Number(mention.id);
    if (Number.isInteger(number)) actions.openDeskThread(number);
    return;
  }
  if (mention.kind === "session") return room.pane(mention.id);
  const rest = useShellStore.getState().rest;
  const project = catalogWorkspaces(rest).find((row) => row.checkouts.some((checkout) => checkout.path === mention.id));
  const checkout = project?.checkouts.find((row) => row.path === mention.id);
  if (project && checkout) actions.openWorkspace(project.device_id, project.id, checkout.id);
}

/**
 * A thread's replies tab (B12, B14, B16, B21, B31-B33): the conversation drawn as Hide Bot's conversation always was
 * (`DeskChat`), the reply being written under it, the replies waiting for it as dimmed bubbles (or the `멈춤` line ■
 * left), and the thread's own box, whose words and files stay with the thread. The core reads the replies while this
 * window shows them (`windowThread.ts`).
 */
function ThreadReplies({ thread, row, read, cards, open, views, actions, room, box, posts }: { thread: number; row: DeskThreadRow; read: ReturnType<typeof useDeskThreadPage>; cards: Readonly<Record<string, DeskJob>>; open: ThreadOpen; views: TrayViews | null; actions: Actions; room: RoomActions; box: RefObject<MentionInputHandle | null>; posts: DeskPostMenu & { bot: string } }) {
  // The queued posts are one message of mine, lit as one.
  const queueHover = useMessageHover();
  const { t } = useInterfaceTranslation();
  const desk = useShellStore((s) => s.desk);
  const usage = useShellStore((s) => s.usage);
  const live = useShellStore((s) => s.deskLive?.threads?.[String(thread)] ?? null);
  const page = read.page;
  const items = page?.items ?? NO_ITEMS;
  // A card past what the page and the snapshot carry is not drawn; its line goes with it.
  const shown = useMemo(() => items.filter((item) => item.kind !== "job" || cards[item.job_id] !== undefined), [items, cards]);
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  // What ↑ calls back into the thread's box: the operator's first post and replies the page holds.
  const sentWords = useMemo(() => threadSent(page, items), [page, items]);
  const liveAnswer = useMemo(() => (live ? { text: live.text, lines: live.lines, cut: live.lines_cut, compactions: live.compactions, mentions: live.mentions, missions: live.missions, automations: live.automations } : null), [live]);
  // The working line stands from the send to the turn's end, while a seat starts too, and goes while a card waits (feedback
  // 1 c3); waiting, it counts from the oldest message that waits, a reply's or a new post's (mission-132).
  const waitingSince = page?.queued[0]?.at_ms ?? (page && row.replies === 0 ? page.head.at_unix_ms : null);
  const turnLine = useMemo(() => threadTurnLine(live, row, asks, waitingSince), [asks, live, row, waitingSince]);
  // The thread's agent opens ahead of the reply being written in its box (mission-132).
  const preparing = useShellStore((s) => s.deskLive?.opening?.threads.includes(thread) ?? false);
  const agent = desk?.agents.find((one) => one.id === (page?.agent ?? row.agent)) ?? null;
  // The bot its replies are written as, and the agent a message that names none ran on.
  const face = rowBotFace(row, desk);
  const writer = useMemo(() => ({ face, name: face.name || t("desk.name"), agent: page?.agent ?? row.agent }), [face, page?.agent, row.agent, t]);
  // An approval card says only Hide answers it while an outside connection can read this bot's threads (PRD external-connections B13).
  const outside = useShellStore((s) => outsideReaches(s.access, rowBot(row)));
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useConversationFoot(scroller, `desk:thread:${thread}`, page === null);
  const threadJobs = useMemo(() => open.sessions.flatMap((one) => (one.card ? [one.card] : [])), [open.sessions]);
  useReadShownCards(scroller, threadJobs, actions.deskJobRead);
  // Opened from 내 차례 to answer it (operator 2026-12-03): the reply box takes the keyboard once it stands, a waiting
  // card staying above it, and the press is spent.
  const wantsReply = useUiStore((s) => s.deskRoom.reply === thread);
  useEffect(() => {
    if (!wantsReply || !box.current) return;
    box.current.focus();
    useUiStore.getState().setDeskRoom((room) => takeReply(room, thread));
  }, [wantsReply, thread, box]);

  // The box's words are read where the box stands (`DraftComposer`), so a key draws the box and not the replies above it.
  const setDraft = useCallback((next: DeskDraft) => useUiStore.getState().setDeskThreadDraft(thread, next), [thread]);
  const tray = useComposerTray(`thread:${thread}`);
  const reply = useThreadSend({ thread, setDraft, tray, agent: agent?.label ?? null, onSent: () => { stick.current = true; } });
  const blocked = row.blocked;
  const quote = useUiStore((s) => s.deskQuotes[thread] ?? null);
  const onNoticeAction = (action: DeskNoticeAction, notice: Extract<DeskItem, { kind: "notice" }>) => {
    switch (action) {
      case "restart":
        return actions.deskRestart(thread);
      case "reinstall": {
        const which = notice.agent ?? page?.agent ?? null;
        if (which) actions.deskInstall(which);
        return;
      }
      case "retry": {
        // 다시 시도 sends the operator's last message of this thread again, with its files (B34): the newest reply
        // they wrote, or the first post, which the page keeps as its head rather than among the items.
        const last = [...items].reverse().find((item) => item.kind === "user");
        if (last?.kind === "user") return reply.again(last);
        if (page) reply.again({ id: page.head.item, text: page.head.text, mentions: page.head.mentions });
        return;
      }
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
    onApproval: (id, option, text) => actions.deskApproval(thread, id, option, text),
    onAsk: reply.answer,
    onNoticeAction,
    onCopy: (text, what) => actions.copyText(text, what),
    onMention: (mention) => threadMention(actions, room, mention),
    // A letter's other side opens at the left, as every session the thread names.
    onHanded: (paneId) => room.pane(paneId),
    onFile: (file, external) => actions.openFileLink(file, external),
  };
  const queued = page?.queued ?? NO_QUEUED;
  const paused = page?.queued_paused ?? false;
  const held = page?.queued_held ?? false;
  const cleared = page?.queued_cleared ?? null;
  // Waiting replies stand where they will go, dimmed (frame ④); a line ■ stopped or a refusal holds keeps the line's own controls.
  const quietLine = !paused && !held;
  const answering = live !== null;
  const lineNotice = blocked ? t(`desk.panel.blocked.${blocked}`, { agent: agent?.label ?? agentProductName(row.agent) ?? "" }) : reply.notice;
  // What the thread asks, read or not, stands over its box until answered or folded (final.html 4), as a session's does,
  // the one value its dot reads (with-hide/hide issue 3838); while a session's stands there, the box says the bot passes the
  // answer on (`desk.panel.replyAsk`).
  const question = page?.question ?? null;
  const holds = (item: number) => page !== null && (item === page.head.item || items.some((one) => one.id === item));
  // A find over this thread's whole record (`DeskFindBar`): a hit on a reply before the held ones reads back to it,
  // and is lit and brought to the middle once held; the conversation stops following its foot.
  const threadFind = useShellStore((s) => s.sessionThreadFind);
  const hit = useMemo(() => (threadFind && threadFind.item !== undefined && threadFind.term !== "" && findsIn(threadFind, { thread }) ? { item: threadFind.item, term: threadFind.term, at: `${threadFind.index}/${threadFind.total}:${threadFind.item}` } : null), [threadFind, thread]);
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
  const earlier = read.earlier;
  // What the thread still runs (`ThreadAsks`' `running`, as a session's conversation has it): its sessions whose turn
  // has not finished, by their rows, then what its agent started in the background, the core's list on its row.
  const agents = useShellStore((s) => s.agents);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const sessionRows = useMemo(() => {
    const rows = agentsByPane(allAgents(agents, remote));
    return open.sessions.flatMap((one) => (one.pane && rows.get(one.pane) ? [rows.get(one.pane)!] : []));
  }, [agents, remote, open.sessions]);
  const work = useMemo(() => threadRunningWork(row, sessionRows), [row, sessionRows]);
  const openRunning = useCallback((item: RunningItem) => { if (item.kind === "session") room.pane(item.child.pane_id); }, [room]);
  // The tray's question and running work, and where a press on one goes, as the phone's thread has them (`useThreadTray`).
  const trayHead = useMemo(() => (page ? { item: page.head.item, at_ms: page.head.at_unix_ms } : null), [page]);
  // The mission its sessions conduct, in the thread (with-hide/hide issue 3802): its question over the box, answered as
  // the operator's own answer to the mission, and the answer and the end at the conversation's foot.
  // Its card and its end open the mission's map, a pull request or a session at the thread's left, as every press in the
  // thread does, never the Workspace (operator, thread #94, 2026-12-11).
  const parts = useDeskPartActions(actions, room, null);
  const threadMission = useThreadMission(thread, row.asking_missions ?? NO_MADE_MISSIONS, row.missions ?? NO_MADE_MISSIONS, items, parts);
  const trayLines = useThreadTray({
    question, folds: page?.question_folds ?? false, held: page?.held_question ?? null, head: trayHead, items, more: page?.more ?? false, earlier, work,
    onSessionAsk: (pane) => room.pane(pane, { answer: true }),
    // The mission's own card stands over the box (`threadMission.ask`), which the tray leaves its question to.
    onMission: null,
    onOpen: openRunning, face: ROW_FACE,
    onMissing: (id) => useShellStore.getState().noteDiagnostic(`desk thread question: ${id} names no item`),
  });
  // A record line's source chip pressed (PRD bot-thread-analysis B10, B15): once the page stands, the replies go to its item
  // as a question's press does, lit once, and the press is spent; the conversation stops following its foot.
  const seek = useUiStore((s) => (s.deskRoom.seek?.thread === thread ? s.deskRoom.seek : null));
  const goItem = trayLines.goItem;
  const pageHeld = page !== null;
  useEffect(() => {
    if (seek === null || !pageHeld) return;
    stick.current = false;
    goItem(seek.item);
    useUiStore.getState().setDeskRoom((room) => takeSeek(room, seek));
  }, [seek, pageHeld]);
  return (
    // A file dropped anywhere on the replies attaches to the thread's box, as on the center column.
    <FileDropZone tray={tray} className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-thread-drop={String(thread)}>
      <div ref={scroller} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto" data-desk-thread-scroll="true">
        {page === null ? <p className="m-auto px-md text-caption text-muted-foreground">{t(read.state === "failed" ? "desk.panel.readFailed" : "desk.panel.reading")}</p> : (
          <>
            <DeskChat
              items={shown}
              first={{ item: page.head.item, text: page.head.text, mentions: page.head.mentions, attachments: page.head.attachments, at_ms: page.head.at_unix_ms, replies: row.replies, author: row.opener }}
              bot={writer}
              earlier={page.more ? <Button variant="text" size="inline" className="text-caption text-muted-foreground" data-desk-thread-earlier="true" onClick={read.earlier}>{t("desk.panel.earlier")}</Button> : null}
              jobs={cards} agents={desk?.agents ?? NO_AGENTS} queued={queued} held={held} live={liveAnswer} working={turnLine} posts={posts} found={hitHeld ? hit : null} goTo={trayLines.goTo} onGoEnd={trayLines.onGoEnd} outsideReaches={outside} {...chatActions} missionAnswer={threadMission.missionAnswer}
            />
            {quietLine && queued.length > 0 ? (
              <ol className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col" data-desk-thread-queue={queued.length}>
                {queued.map((one, index) => (
                  <li key={one.id}>
                    <ThreadMessage face={<AuthorFace author={one.author} />} name={<AuthorName author={one.author} />} at={null} grouped={index > 0 && authorKey(queued[index - 1]!.author) === authorKey(one.author)} ends={index === queued.length - 1} room={JOINED_ROOM} lit={queueHover.lit(0)} onHover={(on) => queueHover.hover(0, on)} data-desk-message={authorKey(one.author)}>
                      <DeskUserMessage text={one.text} mentions={one.mentions} attachments={one.attachments ?? []} queued={{ onCancel: () => actions.deskQueue(thread, "remove", one.id) }} onMention={chatActions.onMention} />
                    </ThreadMessage>
                  </li>
                ))}
              </ol>
            ) : null}
            {threadMission.foot}
          </>
        )}
      </div>
      <div className="mx-auto flex w-full max-w-(--size-editor-measure) shrink-0 flex-col gap-xs px-lg pb-md pt-xs">
        {/* `모두 지우기` ends the pause, so the undo stands here on its own once the line is quiet again (desk-queue D-09). */}
        {!quietLine || cleared ? (
          <QueueGroup
            state={paused ? "paused" : held ? "held" : "waiting"}
            lines={quietLine ? [] : queued.map((one) => ({ id: one.id, text: one.text, files: (one.attachments ?? []).map((file) => file.name), sending: one.once }))}
            cleared={cleared}
            sendable={!answering && deskBoxSends(agent)}
            onAction={(action, id) => actions.deskQueue(thread, action, id)}
          />
        ) : null}
        {quote ? <QuoteBand quote={quote} onRemove={() => useUiStore.getState().setDeskQuote(thread, null)} /> : null}
        <div className="flex min-w-0 flex-col">
          {/* The one tray a session's conversation has too (`ThreadView`), with what the thread still runs. */}
          {threadMission.ask}
          <ThreadAsks asks={trayLines.asks} onGo={trayLines.onGo} onSet={actions.deskAskFold} lit={trayLines.lit} gone={trayLines.gone} views={views} running={trayLines.running} />
          <div className="relative min-w-0">
            <DraftComposer
              thread={thread}
              bot={rowBot(row)}
              typing={{ thread }}
              actions={actions}
              agent={agent}
              opening={row.state === "thinking"}
              face={face}
              inputRef={box}
              label={t("desk.panel.replyLabel", { number: thread })}
              placeholder={question?.ask.kind === "session" && !question.mission_pane ? t("desk.panel.replyAsk") : t("desk.panel.reply")}
              tray={tray}
              kept={reply.kept}
              sent={sentWords}
              notice={lineNotice}
              context={live?.context ?? page?.context ?? null}
              answering={answering}
              preparing={preparing && !answering}
              held={blocked !== null || reply.sending}
              onSend={reply.send}
              onStop={() => actions.deskStop(thread)}
              escapeStops={!asks}
            >
              {blocked ? (
                <Button variant="text-link" size="inline" className="mr-auto text-caption" data-desk-thread-agent-settings="true" onClick={() => actions.openSettings("agents")}>{t("desk.panel.blockedAction")}</Button>
              ) : agent && desk ? (
                <DeskAgentBar fixed agents={desk.agents} selection={{ agent: agent.id, model: page?.model ?? null, effort: page?.effort ?? null, profile: page?.profile ?? null }} choice={page?.choice} usage={usage} onAgent={(_, profile) => actions.deskThreadSelect(thread, null, null, profile)} onModel={(model) => actions.deskThreadSelect(thread, model, null)} onEffort={(effort) => actions.deskThreadSelect(thread, null, effort)} />
              ) : null}
            </DraftComposer>
          </div>
        </div>
      </div>
    </FileDropZone>
  );
}

/**
 * A thread's posts' right-click (PRD Hide Bot 2 B12, B14, drawing ⑥): `글 복사` puts the words on the clipboard,
 * `인용해 답글` sets the post over the thread's box and puts the caret there, and a file opens in its default
 * application, shows in the file manager, or gives its path; the files are on the core's machine.
 */
function usePostMenu(thread: number, bot: string, actions: Actions, box: RefObject<MentionInputHandle | null>): DeskPostMenu & { bot: string } {
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const device = useShellStore((s) => localDeviceId(s.rest));
  return useMemo(() => ({
    bot,
    files: { reveal: revealHost(), device, node: windowDeviceId(devices) },
    onPost: (post, action) => {
      if (action === "copy") return void actions.copyText(namedText(post.text, post.mentions), "thread post");
      useUiStore.getState().setDeskQuote(thread, quoteOf(post.item, post.who, post.at_ms, post.text, post.mentions));
      box.current?.focus();
    },
    onFile: (file, action) => {
      if (action === "copy_path") return void actions.copyText(file.path, "thread file path");
      if (action === "reveal_external") return actions.revealExternal(file.path);
      const bridge = hostBridge();
      if (!bridge) return useShellStore.getState().noteDiagnostic("thread file: no desktop host to open a file");
      bridge.openPath(file.path);
    },
  }), [thread, bot, actions, box, device, devices]);
}

const NO_ITEMS: readonly DeskItem[] = [];
const NO_PARTS: readonly DeskBotPart[] = [];
const NO_AGENTS: readonly DeskAgent[] = [];
const NO_KEPT: readonly DeskAttachment[] = [];
const EMPTY_DRAFT: DeskDraft = { text: "", mentions: [] };
const NO_RECORDS: readonly DeskRecord[] = [];

/** The box's words as the store holds them now: a bot room's new-post box's, or a thread's reply box's. */
function currentDraft(thread: number | null, bot: string | null): DeskDraft {
  const ui = useUiStore.getState();
  return thread === null ? (ui.deskDrafts[bot ?? DEFAULT_BOT] ?? EMPTY_DRAFT) : (ui.deskThreadDrafts[thread] ?? EMPTY_DRAFT);
}

/**
 * 개요 at a bot room's right while no thread or session is open there (PRD Hide Bot 2 D-28, D-47, B21, B50, B51;
 * mission-134): its `⚙` stands the bot's settings at the right, its `최근 7일` line opens the week's detail in its
 * place until `‹ 개요`, a project row is the room's filter and its 📁 the room's own desk's Explorer, `시작 폴더 정하기`
 * saves the bot's start folder as its settings do, a mission row opens its thread with the Conductor's tab in front
 * and the map on the room's desk, and a file row opens it in front of the desk and turns it seen; `▯|`, which folds
 * it whole, is the core's.
 */
function DeskGlance({ actions, room, bot, older }: { actions: Actions; room: RoomActions; bot: string; older: readonly DeskThreadRow[] }) {
  const section = useShellStore((s) => s.deskJobs);
  const threads = useShellStore((s) => s.deskThreads);
  const cards = useMemo(() => laneCards(section), [section]);
  const glance = useMemo(() => (section ? botGlance(section.glance, cards, bot) : null), [section, cards, bot]);
  const automationSection = useShellStore((s) => s.automations);
  const automationItems = automationSection?.items;
  const automations = useMemo(() => botAutomations(automationItems, bot), [automationItems, bot]);
  const desk = useShellStore((s) => s.desk);
  const named = desk?.bots !== undefined;
  const filter = useShellStore((s) => s.desk?.lane.bot_filters?.[bot] ?? null);
  // The bot's outside connections and the codes made for it (PRD external-connections B1, B5); only this machine's own window makes them (B38).
  const access = useShellStore((s) => s.access);
  const reach = useMemo(() => botConnections(access, bot), [access, bot]);
  const ownWindowOnly = useShellStore((s) => ownWindow(s.pairing));
  const rest = useShellStore((s) => s.rest);
  const node = useShellStore((s) => s.usage?.nodes[0]);
  const read = useMemo(() => botWeekRead(node, bot), [node, bot]);
  const weekOpen = useUiStore((s) => s.deskRoom.week);
  const parts = botThreads(threads, bot)?.parts ?? NO_PARTS;
  // 개요's projects (decision 2): the core's parts of the bot, composed from every thread of it, then where its missions
  // and files lie.
  const rows = useMemo(() => {
    if (!glance) return [];
    const fileProject = (file: DeskGlanceFile) => {
      const place = fileCheckout(rest, file);
      if (!place) return null;
      return { id: place.workspace, label: catalogWorkspaces(rest).find((workspace) => workspace.id === place.workspace)?.label ?? place.workspace };
    };
    const lies = [...glance.missions.map((card) => (card.project.workspace_id ? { id: card.project.workspace_id, label: card.project.label } : null)), ...glance.files.map(fileProject)];
    return roomProjects(parts, lies);
  }, [glance, parts, rest]);
  const shown = useUiStore((s) => { const tree = s.deskRoom.left?.tree; return tree != null && "project" in tree ? tree.project : null; });
  const { t } = useInterfaceTranslation();
  const refusal = useRefusalWords();
  // A start folder save the core refused, said under the button until the next pick (M5).
  const [startError, setStartError] = useState<string | null>(null);
  if (!glance) return null;
  const threadLabel = (number: number) => {
    const row = threadRow(number, threads, older);
    return row ? `#${number} ${row.title}` : `#${number}`;
  };
  const own = named ? botOf(desk, bot) : null;
  const device = localDeviceId(rest);
  // The start folder a pick or an added project becomes, saved as the bot settings save it (decisions 8, 9).
  const saveStart = (project: string) => {
    setStartError(null);
    void callDeskThreads({ bot_edit: { id: bot, project } }).then((answer) => {
      if (answer.ok) return;
      useShellStore.getState().noteDiagnostic(`desk bot start folder: ${answer.code}`);
      setStartError(t("desk.glance.startFolder.failed", { reason: refusal(answer.code) }));
    });
  };
  const week = workedWeek(read);
  if (weekOpen && week) {
    return (
      <BotWeekDetail
        week={week}
        failed={read.state === "ready" && read.failed}
        counts={(() => { const runs = automationRuns(automations, Date.now()); return { automationRuns: runs.runs, automationFailed: runs.failed, cut: runs.cut }; })()}
        // A project Hide no longer lists keeps the name the bot's threads recorded it by.
        projectName={(id) => catalogWorkspaces(rest).find((workspace) => workspace.id === id)?.label ?? parts.find((part) => part.project?.id === id)?.project?.label ?? null}
        onThread={(thread) => actions.openDeskThread(thread, bot)}
        onBack={() => actions.deskGlanceBack()}
      />
    );
  }
  return (
    <GlancePanel
      glance={glance}
      now={<GlanceNowLine parts={nowParts(named ? botThreads(threads, bot)?.counts : threads?.counts)} onOpen={() => actions.deskOpenNow()} />}
      week={<BotWeekLine read={read} onOpen={() => actions.deskOpenWeek()} />}
      projects={{
        rows,
        filter,
        shown,
        // A core before many bots keeps no room filter and no room desk.
        opens: (project) => named && projectPlace(rest, project) !== null,
        onFilter: named ? (next) => actions.deskBotFilter(bot, next) : null,
        onFiles: (project) => actions.deskToggleProjectFiles(project),
      }}
      start={own && own.project === null ? (
        <StartFolder
          projects={catalogWorkspaces(rest).filter((workspace) => workspace.device_id === device).map((workspace) => ({ id: workspace.id, label: workspace.label, path: workspace.path }))}
          error={startError}
          onPick={saveStart}
          onAdd={() => actions.openAddProject(device, { purpose: "bot_start_folder", onAdded: (project) => saveStart(project.id) })}
        />
      ) : null}
      connections={own && access ? (
        <GlanceConnections
          bot={{ id: bot, face: own }}
          connections={reach.connections}
          invites={reach.invites}
          machine={coreMachineOwnName(rest?.navigator?.devices, t)}
          own={ownWindowOnly}
          actions={actions}
        />
      ) : null}
      automations={(
        <GlanceAutomations
          automations={automations}
          desk={desk}
          onOpen={(id) => actions.openAutomation(id, null, "bot")}
          newForm={(close) => (automationSection ? <AutomationForm section={automationSection} automation={null} dialog={{ bot, close }} actions={actions} /> : null)}
          onAction={(id, action) => (action === "edit" ? actions.editAutomation(id, "bot") : actions.automation(action, id))}
        />
      )}
      threadLabel={threadLabel}
      settings={named ? () => actions.openBotSettings({ id: bot }) : null}
      onMission={(card, mission) => {
        // A thread's mission opens with its thread at the right and its map at the left; any other, its Conductor at
        // the left, which holds one thing at a time (operator decision 2026-12-09, thread #66), else its map there.
        if (card.thread != null) {
          actions.openDeskThread(card.thread, bot);
          room.mission(mission);
        } else if (card.pane_id) actions.openDeskSession(livePane(section?.moved, card.pane_id));
        else room.mission(mission);
      }}
      onFile={(file) => actions.deskOpen({ kind: "output", output: file })}
      onFold={() => actions.deskGlanceFold(true)}
    />
  );
}

/**
 * `개요 › 지금` (operator decision 2026-12-10, thread #85): the room's bot's threads in 내 차례, 읽을 것 and 작업 중, as the
 * core put them in groups and counted them; a line opens its thread at the right, a 내 차례 or 읽을 것 line with the
 * keyboard in its reply box as the sidebar's line does, and `‹ 개요` brings 개요 back, unfolded.
 */
function DeskNow({ actions, bot, older }: { actions: Actions; bot: string; older: readonly DeskThreadRow[] }) {
  const threads = useShellStore((s) => s.deskThreads);
  const named = useShellStore((s) => s.desk?.bots !== undefined);
  const jobs = useShellStore((s) => s.deskJobs?.jobs ?? NO_JOBS);
  const byId = useMemo(() => Object.fromEntries(jobs.map((job) => [job.id, job])), [jobs]);
  const sections = useMemo(() => nowSections(threads, named ? botThreads(threads, bot)?.counts : threads?.counts, named ? bot : null, older), [threads, named, bot, older]);
  return (
    <GlanceNow
      sections={sections}
      jobs={byId}
      onOpen={(line, section) => actions.openDeskThread(line.thread, bot, { reply: section.group !== "working" })}
      onBack={() => actions.deskGlanceBack()}
    />
  );
}

/**
 * B35: a file Desk's agent puts on the desk this window's room shows shows it
 * while this window shows Desk; on any other screen or another thread nothing
 * moves, and the tab waits on its desk until something next opens there. Only
 * a move of that desk's number after the room came to it shows it.
 */
function useDeskAgentOpens() {
  const thread = useUiStore((s) => deskThread(s.deskRoom));
  const view = useShellStore((s) => deskViewOf(s.rest, thread));
  const seen = useRef<DeskOpenSeen>({ thread, opened: view?.opened ?? null });
  useEffect(() => {
    const before = seen.current;
    seen.current = { thread, opened: view?.opened ?? null };
    // Another thread's desk coming in front, Desk switched on again, or a
    // core that restarted from zero shows nothing (`agentOpenedHere`).
    if (agentOpenedHere(before, thread, view)) useUiStore.getState().setDeskRoom(agentShowDesk);
  }, [thread, view]);
}

/**
 * B6, B18 (operator, thread #94, 2026-12-11): the last tab of the desk this window's room shows closing folds a left
 * opened for what it showed and showing nothing else now (`closeLastTab`). Only a fall to no tab on the desk of the same
 * thread counts: another desk in front, or this thread's not come yet, reads as no desk, never as a desk emptied.
 */
function useDeskLastTab() {
  const thread = useUiStore((s) => deskThread(s.deskRoom));
  const tabs = useShellStore((s) => deskViewOf(s.rest, thread)?.layout.display_count ?? null);
  const seen = useRef({ thread, tabs });
  useEffect(() => {
    const before = seen.current;
    seen.current = { thread, tabs };
    if (before.thread === thread && (before.tabs ?? 0) > 0 && tabs === 0) useUiStore.getState().setDeskRoom(closeLastTab);
  }, [thread, tabs]);
}

/**
 * The left of Hide Bot's room (PRD desk-own-desk D-01, B1-B6, B12, B36, B37; operator decision 2026-12-09, thread
 * #66): the tree column when a `파일` opened it, then one session (`children`) or the View areas of the desk in front,
 * a Workspace's Agent tab's, kept by the core. The keyboard owner names the desk as Desk's (`DESK_SCREEN`), so ⌘W and
 * the area keys act on it, and never while a session stands in its place.
 */
function DeskDeskView({ view, actions, scope, treeHead, column, rail, lane, onColumn, expanded, session, children }: { view: import("./snapshot").DeskViewSnapshot | null; actions: Actions; scope: ExplorerScope | null; /** The tree's head, over it in the column (`ListHead`). */ treeHead: ReactNode; /** A thread's list, in the column while no tree takes it. */ column: ReactNode; /** The list folded to its rail. */ rail: ReactNode; /** The column's width and fold, the core's. */ lane: import("./snapshot").DeskLane; onColumn: (change: ListColumnChange) => void; expanded: boolean; session: DeskLeftSession | null; /** One session, or 볼 것 all; none for the desk's View areas. */ children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const ends = useMemo(() => ({ onClose: () => actions.deskHideDesk(), expanded, onExpand: () => actions.deskToggleExpanded() }), [actions, expanded]);
  // A file the desk already shows reads `열림` in the tree, matched by its machine, checkout and path (`openedFiles`).
  const opened = useMemo(() => openedFiles(view, scope ? { device: scope.device, root: scope.checkout.path } : null), [view, scope]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1" data-workspace-screen={session ? undefined : DESK_SCREEN} data-desk-desk={view?.layout.display_count ?? 0} data-desk-left={session ? "session" : children ? "all_views" : "views"}>
      {scope ? <DeskListColumn tool="explorer" lane={lane} rail={null} onChange={onColumn}>{treeHead}<ExplorerTree actions={actions} scope={scope} hint={t("panes.lane.treeHint")} opened={opened} onOpened={(display) => actions.deskFocusTab(display)} /></DeskListColumn> : column ? <DeskListColumn tool="list" lane={lane} rail={rail} onChange={onColumn}>{column}</DeskListColumn> : null}
      {children && !session ? <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div> : session ? (
        // One place for Escape and ⌘F, as the right side is (`ESCAPE_PLACE`): the ■ standing in the session, its find.
        <div className="flex min-h-0 min-w-0 flex-1 flex-col outline-none" tabIndex={-1} {...{ [ESCAPE_PLACE]: "true" }} data-desk-find-scope="left" data-desk-left-session={session.pane}>{children}</div>
      ) : (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          {view && view.layout.display_count > 0 ? (
            <CardOnDesk.Provider value={true}>
              <DeskViewAreas view={view} ends={ends} actions={actions} />
            </CardOnDesk.Provider>
          ) : (
            // What stands at the left, a tree or the thread's list, is where a file is picked; with neither, the thread opened nothing yet.
            <p className="m-auto px-md text-caption text-muted-foreground" data-desk-panel-empty={scope || column ? "pick" : "none"}>{t(scope || column ? "desk.room.explorerEmpty" : "desk.room.threadEmpty")}</p>
          )}
        </div>
      )}
    </div>
  );
}

const NO_QUEUED: readonly DeskQueuedMessage[] = [];
const NO_OUTPUTS: readonly DeskOutput[] = [];
const NO_PROJECTS: NonNullable<DeskThreadRow["projects"]> = [];
const NO_FOLDERS: readonly ThreadFolder[] = [];
const NO_WIDTHS: import("./snapshot").DeskLane = { view_width: null, session_width: null };

/**
 * The session at the room's left (PRD desk-2-ui D-01, D-09-D-11, D-20, D-28,
 * B2, B6-B15, B27, B30, B34, B43, B47; operator decision 2026-12-09, thread
 * #66): its head as the pane head draws it, its conversation read from its
 * pane, the question it waits on as a card, and its input box, or its terminal
 * (`⌘J`); while it sleeps, its conversation dimmed with the sleep card in its
 * middle and no box (`ThreadPanel`). One whose pane is gone is its record,
 * the snapshot's or the thread page's (`records`).
 */
function DeskSessionPanel({ session, records, expanded, actions, deskActions, room }: { session: DeskLeftSession; records: readonly DeskRecord[]; expanded: boolean; actions: Actions; deskActions: Actions; room: RoomActions }) {
  const paneId = session.pane;
  const row = useShellStore((s) => agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).get(paneId) ?? null);
  const checkoutPath = useShellStore((s) => checkoutOfPane(s.rest, paneId)?.checkout.path ?? null);
  const record = useShellStore((s) => (row ? null : ([...(s.deskJobs?.records ?? []), ...records].find((one) => one.pane_id === paneId) ?? null)));
  // Who the session is, kept while its row is listed: a session that sleeps or whose pane closes loses its row and its
  // card, and the panel still names it and finds it among the sleeping sessions (B6, B43); one opened after its row
  // went is named by the record the core kept of it.
  const known = useRef<SessionIdentity | null>(null);
  if (row && checkoutPath) known.current = { title: row.identity_label, node: row.device_id, checkout: checkoutPath, session: row.session_id ?? null };
  const identity = known.current;
  const asleep = useShellStore((s) => {
    const sessions = s.rest?.navigator?.sleeping_sessions;
    return (identity ? sleepingOf(sessions, identity) : null) ?? (record ? sleepingOfRecord(sessions, record) : null);
  });
  // A session whose sleep closed its pane (Grok, Pi, omp) also has the record the core keeps of a gone pane: asleep,
  // it is a sleeping session to wake, not an ended one to resume.
  return record && !asleep
    ? <DeskRecordPanel record={record} expanded={expanded} actions={actions} deskActions={deskActions} room={room} />
    : <DeskLivePanel paneId={paneId} terminalAsked={session.terminal} expanded={expanded} identity={identity ?? (record && asleep ? { title: asleep.identity_label, node: asleep.node_id, checkout: asleep.checkout_path, session: asleep.session_id ?? null } : null)} asleep={asleep} actions={actions} deskActions={deskActions} room={room} />;
}

/**
 * The strip over the session at the left, level with the thread's head: its agent and its work name as its head names
 * them, then the left's `⤢` and `✕`, which fold the left and leave the thread at the right (operator decision
 * 2026-12-09, thread #66), as the desk's tab strip ends.
 */
function LeftSessionStrip({ title, kind, expanded, actions }: { title: string; kind: string | null; expanded: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-sm pr-xs text-caption" data-desk-left-strip="true">
      {kind ? <AgentMark kind={kind} /> : null}
      <span className="min-w-0 flex-1 truncate text-foreground">{title}</span>
      <DeskWideButton expanded={expanded} onExpand={() => actions.deskToggleExpanded()} />
      <Hint label={t("desk.room.closePanel")}>
        <Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={t("desk.room.closePanel")} data-desk-panel-close="true" onClick={() => actions.deskHideDesk()}><XIcon /></Button>
      </Hint>
    </div>
  );
}

/**
 * A session whose pane is gone, opened beside Desk from Hide's record of it
 * (feedback 2, frame K, 다): its head with `끝남` and no buttons, `‹ 한눈에` above it, its machine
 * and pull requests under it, its conversation read where it ran as any
 * session's, and in the input box's place the session record row's
 * `이어서 하기`, which resumes it as that row does, or the one line the app
 * gives why it cannot.
 */
function DeskRecordPanel({ record, expanded, actions, deskActions, room }: { record: DeskRecord; expanded: boolean; actions: Actions; deskActions: Actions; room: RoomActions }) {
  const { t } = useInterfaceTranslation();
  const job = useMemo(() => recordCard(record), [record]);
  // The bot that handed it its task, by its card; the record's own card names no bot.
  const handedBy = useShellStore((s) => handingCard(record.pane_id, s.deskJobs));
  const node = useShellStore((s) => localDeviceId(s.rest));
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const workspaces = useShellStore((s) => s.rest?.navigator?.workspaces);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const device = record.session.device_id;
  // Only another device is named: this machine goes without saying (Doop H 다).
  const machine = device !== node ? machineName(devices, device, t) : null;
  // Where it resumes and why it cannot, as the session record screen decides it (`SessionRecord.tsx`, `linkPanel.ts`).
  const checkout = resumeCheckout({ device_id: device, cwd: record.cwd }, catalogOf(workspaces, remote), null, node);
  // Where it ran, from its record, since its pane is gone: its machine and its own folder, where its relative paths
  // and the files it opened are read, as its pane's are while it runs.
  const folder = record.cwd ?? record.project;
  const place = useMemo<AnswerPlace>(() => ({ device, cwd: folder }), [device, folder]);
  const filePlace = checkout ? { device, checkout: checkout.path, folder: folder ?? checkout.path } : null;
  const live = useShellStore((s) => s.connection === "live");
  const blocked = resumeBlock({ agent: record.session.agent, file: record.path ? "present" : "missing", device_id: device }, checkout, devices, node);
  const reason = resumeReason(blocked, live, t);
  // The resumed session opens at the left, as any session Desk opens does, not in its own tab.
  const { resume, start } = useSessionResume((pane) => actions.openDeskSession(pane));
  const resumeNow = () => {
    const send = reason ? null : resumeRequest(actions.startAgent, { ...record.session, path: record.path }, checkout, node);
    if (send) start(send);
  };
  // A session with no pane has no tools: both heads draw none for it.
  const recordTools = { paneId: record.pane_id, title: record.title, pane: null, sleeping: false, explorerOpen: false, filesChord: null, terminalChord: null, deskActions, onFiles: () => undefined, onTerminal: () => undefined, onOwnTab: () => undefined };
  const resuming = resume.request !== null && !resume.uncertain;
  const findPlace = useMemo(() => ({ session: record.pane_id }), [record.pane_id]);
  const failure = resumeFailureText(resume, t);
  const button = (
    <>
      {failure ? <span role="alert" className="mr-xs min-w-0 break-words text-warning" data-desk-session-resume-failed="true">{failure}</span> : null}
      <LineButton icon={resuming ? <LoaderCircleIcon aria-hidden="true" className="animate-spin" /> : <PlayIcon aria-hidden="true" />} label={t(resume.uncertain ? "groups.confirm" : resuming ? "links.resuming" : "links.resume")} blocked={null} busy={resuming} onClick={resumeNow} data="resume" id={record.session.session_id} />
    </>
  );
  return (
    <>
    <LeftSessionStrip title={record.title} kind={record.agent_kind} expanded={expanded} actions={actions} />
    <ThreadPanel
      job={job}
      paneId={record.pane_id}
      actions={actions}
      handedBy={handedBy}
      // An ended session's head draws no `뷰 N` chip, so its tray lists nothing to look at.
      views={null}
      head={
        <>
          <SessionHead {...recordTools} job={job} row={null} machine={machine} disconnected={false} ended={{ pulls: record.pull_requests }} />
          <DeskFindBar actions={actions} place={findPlace} />
        </>
      }
      foot={<SessionRecordFoot endedAt={record.ended_at_unix_ms} resume={button} blocked={reason} />}
      outputOf={(output, viewId) => outputOf(undefined, output, filePlace, viewId)}
      onOutput={(output) => actions.deskOpen({ kind: "output", output, project: job?.project.workspace_id ?? null })}
      onMission={room.mission}
      onSession={room.session}
      onCopy={(text, what) => actions.copyText(text, what)}
      onFile={(file, external) => actions.openFileLink(file, external)}
      place={place}
    />
    </>
  );
}

/** The session at the left while its pane is there, or was, with no record to read in its place. */
function DeskLivePanel({ paneId, terminalAsked, expanded, identity, asleep, actions, deskActions, room }: { paneId: string; /** `터미널 ⌘J` asked for its terminal in place of its conversation. */ terminalAsked: boolean; expanded: boolean; identity: SessionIdentity | null; asleep: SleepingSession | null; actions: Actions; deskActions: Actions; room: RoomActions }) {
  const { t } = useInterfaceTranslation();
  const job = useShellStore((s) => (s.deskJobs ? laneCards(s.deskJobs).find((one) => one.pane_id === paneId) ?? null : null));
  const ownJob = useShellStore((s) => s.deskJobs?.jobs.some((one) => one.pane_id === paneId) ?? false);
  const row = useShellStore((s) => agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).get(paneId) ?? null);
  const handedBy = useShellStore((s) => handingCard(paneId, s.deskJobs));
  const pane = useShellStore((s) => paneRowOf(s.rest, paneId));
  const checkoutPath = useShellStore((s) => checkoutOfPane(s.rest, paneId)?.checkout.path ?? null);
  // The session's own folder and machine, where its relative paths are read.
  const place = useShellStore(useShallow((s) => answerPlace(s.rest, paneId)));
  // Only another device is named: this machine goes without saying (Doop H 다).
  const machine = useShellStore((s) => (row && row.device_id !== localDeviceId(s.rest) ? machineName(s.rest?.navigator?.devices, row.device_id, t) : null));
  const pulls = useMemo(() => (row ? rowPulls(row) : []), [row]);
  const explorer = useUiStore((s) => { const tree = s.deskRoom.left?.tree; return tree != null && "pane" in tree && tree.pane === paneId; });
  const answer = useUiStore((s) => s.deskRoom.answer === paneId);
  const filesChord = useShellStore((s) => commandLabel("toggle_lane_explorer", s.rest?.ui_state)) || null;
  const terminalChord = useShellStore((s) => commandLabel("desk_terminal", s.rest?.ui_state)) || null;
  // Most agents sleep in their own pane, which stays (PRD agent-sleep) and wakes there; an agent whose sleep closes
  // its pane (Pi's) is found among the sleeping sessions (`asleep`) and wakes in a new one (B43). `conversationSleep` decides.
  const sleeping = conversationSleep(paneId, { row, job, session: asleep }, actions) !== null;
  // `터미널 ⌘J`: the pane's terminal in place of the conversation, as the head offers it, while the session is awake in a
  // pane that stands; a session that falls asleep, or one opened after its pane went with no record to read in its
  // place, shows its conversation (a pane that goes while shown takes this panel with it).
  const terminal = terminalAsked && !sleeping && (row !== null || pane !== null);
  useEffect(() => {
    if (terminalAsked && !terminal) useUiStore.getState().setDeskRoom(endTerminal);
  }, [terminalAsked, terminal]);
  // A press that asked for the keyboard (`answer`) finds the terminal while it shows; the conversation's box takes it otherwise.
  useEffect(() => {
    if (!terminal || !answer) return;
    focusTerminal(paneId);
    useUiStore.getState().setDeskRoom((now) => takeAnswer(now, paneId));
  }, [terminal, answer, paneId]);
  const title = row?.identity_label ?? job?.title ?? identity?.title ?? "";
  const [waking, setWaking] = useState<SessionIdentity | null>(null);
  useWakeFollow(waking, paneId, () => setWaking(null));
  // Reading the session's card reads its row, as reading it in the chat does.
  const unread = ownJob && job && !job.read ? job.id : null;
  useEffect(() => {
    if (unread) actions.deskJobRead(unread);
  }, [actions, unread]);
  const tools = {
    paneId, title, pane, sleeping, explorerOpen: explorer, terminalOpen: terminal, filesChord, terminalChord, deskActions,
    onFiles: () => actions.deskToggleExplorer(),
    onTerminal: () => actions.deskTerminal(),
    onOwnTab: () => actions.openListedAgent(paneId),
  };
  const openOutput = (output: DeskOutput) => actions.deskOpen({ kind: "output", output, project: job?.project.workspace_id ?? null });
  const findPlace = useMemo(() => ({ session: paneId }), [paneId]);
  const openPull = (pull: SessionPull, external: boolean) => (external ? actions.openLink(pull.url, true) : deskActions.openSessionPullRequest({ workspace_id: null, url: pull.url, number: pull.number, reference: pull.reference }, { pane: paneId }));
  const head = (
    <SessionHead
      {...tools}
      job={job}
      row={row}
      machine={machine}
      disconnected={job?.disconnected ?? false}
      views={<SessionViews outputs={job?.outputs ?? NO_OUTPUTS} more={job?.outputs_more ?? false} onOpen={openOutput} />}
      pr={<SessionPrMark outputs={job?.outputs ?? NO_OUTPUTS} pulls={pulls} row={row} onOpen={openOutput} onPull={openPull} />}
    />
  );
  return (
    <>
    <LeftSessionStrip title={title} kind={row?.agent_kind ?? job?.agent_kind ?? null} expanded={expanded} actions={actions} />
    {terminal ? (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-session-terminal-panel={paneId}>
        {head}
        <SessionTerminal paneId={paneId} actions={actions} />
      </div>
    ) : (
    <ThreadPanel
      job={job}
      paneId={paneId}
      actions={actions}
      handedBy={handedBy}
      answer={answer}
      onAnswered={() => useUiStore.getState().setDeskRoom((now) => takeAnswer(now, paneId))}
      head={<>{head}<DeskFindBar actions={actions} place={findPlace} /></>}
      asks={row?.open_asks?.items}
      onAsk={(id, status) => {
        const asking = row ? askingSession(row) : null;
        if (asking) actions.setMissedStatus(asking, id, status);
      }}
      views={outputTrayViews(job?.outputs ?? NO_OUTPUTS, openOutput)}
      asleep={asleep}
      onSessionWake={() => setWaking(identity)}
      onTerminal={() => actions.deskTerminal()}
      outputOf={(output, viewId) => outputOf(job ?? undefined, output, row && checkoutPath ? { device: row.device_id, checkout: checkoutPath, folder: place?.cwd ?? checkoutPath } : null, viewId)}
      onOutput={(output) => actions.deskOpen({ kind: "output", output })}
      onMission={room.mission}
      onSession={room.session}
      onCopy={(text, what) => actions.copyText(text, what)}
      onFile={(file, external) => actions.openFileLink(file, external)}
      place={place}
    />
    )}
    </>
  );
}

/** A session by what outlives its pane: its work name, its machine and its checkout (O3: a name alone is not one session). */
type SessionIdentity = { title: string; node: string; checkout: string; session: string | null };

/**
 * The sleeping session that is this one: on its machine, the conversation its sleep keeps. A work name, a checkout or
 * an agent kind is no identity (two sessions of one agent can share all three), so nothing matches without the
 * session itself.
 */
function sleepingOf(sessions: SleepingSession[] | undefined, identity: SessionIdentity): SleepingSession | null {
  return identity.session ? sleepingSession(sessions, identity.node, identity.session) : null;
}

/** The sleeping session a gone pane's record names, by the same rule. */
function sleepingOfRecord(sessions: SleepingSession[] | undefined, record: DeskRecord): SleepingSession | null {
  return sleepingSession(sessions, record.session.device_id, record.session.session_id);
}

function sleepingSession(sessions: SleepingSession[] | undefined, node: string, session: string): SleepingSession | null {
  return sessions?.find((one) => one.node_id === node && one.session_id === session) ?? null;
}

/**
 * `에이전트 깨우기` (B43): the session wakes in a new pane, which takes the
 * place of the one that slept beside Desk once the sidebar lists it on the
 * same machine and checkout. The follow ends with the panel, with the next
 * press, or after `WAKE_FOLLOW_MS`.
 */
function useWakeFollow(waking: SessionIdentity | null, oldPane: string, done: () => void) {
  const end = useRef(done);
  end.current = done;
  useEffect(() => {
    if (!waking) return undefined;
    const check = (state: ReturnType<typeof useShellStore.getState>) => {
      const woke = allAgents(state.agents, state.rest?.status?.remote).find(
        (one) => one.pane_id !== oldPane && one.device_id === waking.node && one.identity_label === waking.title && checkoutOfPane(state.rest, one.pane_id)?.checkout.path === waking.checkout,
      );
      if (!woke) return;
      end.current();
      // The woken session opens where the old one stood, on the conversation it was woken from.
      if (leftSession(useUiStore.getState().deskRoom) === oldPane) useUiStore.getState().setDeskRoom((now) => openSession(now, woke.pane_id, { terminal: false }));
    };
    const unsubscribe = useShellStore.subscribe(check);
    const limit = window.setTimeout(() => end.current(), WAKE_FOLLOW_MS);
    return () => {
      unsubscribe();
      window.clearTimeout(limit);
    };
  }, [waking, oldPane]);
}

/** How long a wake is followed before Desk stops looking for its new pane. */
const WAKE_FOLLOW_MS = 60_000;
