// Hide Bot's room on screen, the code's Desk (PRD hide-bot-threads; PRD
// desk-2-ui, desk-own-desk; mission-168): the bot's one conversation at its
// centre (`DeskConversation`), at the right one panel of named tabs
// (`RoomPanel`): 개요 (`DeskGlance`), 스레드 (`ThreadsTab`: a thread read with
// `desk_thread_call` and written live through `desk_live.threads`, or the
// list), 파일 (the conversation's own desk beside its explorer, `RoomFiles`) and 자동화
// (`DeskAutomations`); and a thread's desk or a session floating at the
// panel's left edge (`DeskRoom`). The core
// decides every state, the desk's tabs included; this screen keeps what the
// operator is writing in each box, where the `@` menu is, the pages it read,
// and the room's window state (`deskRoom.ts`), which the core keeps only the
// widths of.

import { ChevronDownIcon, ChevronLeftIcon, FolderOpenIcon, LoaderCircleIcon, PlayIcon, XIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useShallow } from "zustand/react/shallow";
import type { Actions } from "./actions";
import { answerPlace, type AnswerPlace, type ThreadProject } from "./answerPaths";
import { threadPost, threadTabPlace } from "./threadTabs";
import { tabSurface } from "./recent";
import { deskOn, ENDED_JOB_STATES, laneCards, livePane, recordCard, type DeskRecord, type DeskJob, type DeskOutput, type DeskSessionRef } from "./desk";
import { ImagePreview, RoutePictures, type OpenPicture } from "./components/conversation/image-preview";
import { useFileSource, useImageFile } from "./imageFile";
import { agentShowDesk, closeLastTab, DEFAULT_BOT, deskShown, endTerminal, filesProject, filesShown, followMoved, leftSession, openSession, panelFolded, activeBox, outputNamed, rightSide, sideTalks, takeAnswer, threadFilesPress, threadPick, type DeskLeftSession, type DeskRoomWindow, type DeskTree, type RoomPicture, type TalkSide, type ThreadsListPlace } from "./deskRoom";
import { DeskFindBar } from "./Overlays";
import { botOf, botThreads, handingCard, HIDE_FACE, roomProjects, rowBot, rowBotFace, threadCount } from "./deskBots";
import { conversationUnseen, madeFiles, madeMarks, roomLooks, type RoomLook } from "./filesTab";
import { FilesExplorer, FilesRail } from "./components/desk/files-explorer";
import { botNowParts, nowSections } from "./deskNow";
import { threadRow } from "./deskThreads";
import { ThreadMark } from "./components/desk/thread-mark";
import { callDeskThreads } from "./deskThreadCall";
import { standingSessions, StartHead, ThreadFilesButton, ThreadFolderPick, ThreadHead, ThreadMoreMenu, ThreadPanelToggle, useThreadFilesRequest, type ThreadFolder, type ThreadSession, type ThreadSessionLine } from "./components/desk/desk-thread-panel";
import { ListFoldButton, ListHead } from "./components/desk/list-head";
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
import { agentOpenedHere, deskViewOf, pullRequestCard, DESK_SCREEN, type DeskOpenOptions, type DeskOpenSeen, type DeskPicture } from "./deskDesk";
import { CardOnDesk, useDeskThread } from "./deskFront";
import { DeskConversation, type ConversationOpens } from "./DeskConversation";
import { DeskTalk, useTalkPage, type BoxLook } from "./DeskTalk";
import { usePostMenu } from "./usePostMenu";
import { useArrivalRing } from "./useArrivalRing";
import { conversationRow } from "./talkLines";
import { botBox, EMPTY_BOX, startBox, threadBox, type ThreadStart } from "./deskBoxes";
import { useTalkStore } from "./voice/talk";
import { OpeningWords, OriginQuote, useStartMessage } from "./components/desk/origin-quote";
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
import { outputTrayViews, SessionPrMark, SessionViews } from "./components/desk/output-shelf";
import { ThreadsList, type ThreadsListPages } from "./components/desk/threads-list";
import { GlanceCrumb, GlancePanel } from "./components/desk/glance-panel";
import { PeekContinueLine } from "./components/desk/peek-continue";
import { NowList, RECENT_THREADS, RecentThreads } from "./components/desk/glance-now";
import { laterFirst } from "./activityPages";
import { AutomationForm } from "./AutomationForm";
import { automationOfThread } from "./autoCard";
import { AutomationThreadBand } from "./components/desk/auto-card";
import { AutomationDialog, AutomationsTab, botAutomations, NextAutomationPart, type NewAutomationForm } from "./components/desk/glance-automations";
import { useAutomationPresses } from "./useAutomationPresses";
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
import { deskChosenAgent } from "./deskBox";
import { GoneThreads } from "./components/desk/desk-chat";
import { botConnections } from "./externalTools";
import { OutsideSources, outsideRows } from "./components/desk/glance-connections";
import { ownWindow } from "./pairing";
import { DeskAgentBar } from "./components/desk/desk-composer";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import type { MentionInputHandle } from "./components/desk/mention-input";
import { DeskChatHead, DeskRoom, DeskRoomHead } from "./components/desk/desk-room";
import { PANEL_TAB_WORDS, RoomPanel } from "./components/desk/room-panel";
import { DeskSettingsTab } from "./components/desk/desk-settings";
import { useEscapeLayer } from "./components/ui/layer";
import { useInterfaceTranslation } from "./i18n/client";
import { machineName } from "./screenMachine";
import type { TFunction } from "i18next";
import { catalogOf, catalogWorkspaces, checkoutAtRoot, checkoutOfPane, localDeviceId, paneRowOf, type AgentRow, type DeskJobsSection, type DetailItem, type ViewDisplaySnapshot, type DeskBotPart, type DeskGlanceFile, type DeskMention, type DeskThreadMade, type DeskThreadRow, type SessionPull, type SleepingSession, type SnapshotRest } from "./snapshot";
import { askingSession } from "./sessionWork";
import { taskListWord } from "./agentRow";
import { jobStateWords } from "./components/desk/desk-job-card";
import { useShellStore } from "./store";
import { useThreadPages } from "./useThreadPages";
import { useThreadPresses } from "./useThreadPresses";
import { focusTerminal } from "./terminals";
import { useUiStore } from "./ui";
import { AgentMark } from "./AgentMark";
import { withActions } from "./actionOverrides";
import { DeskWideButton } from "./DeskPairControls";
import { Hint } from "./components/ui/tooltip";
import { ESCAPE_PLACE } from "./escapeStops";

const NO_JOBS: DeskJob[] = [];
const NO_GLANCE_FILES: readonly DeskGlanceFile[] = [];

/** Settings › 봇 (B4, B19, B21; hide-bot-threads B27; external-connections B43). */
export function DeskSettingsPage({ actions }: { actions: Actions }) {
  const desk = useShellStore((s) => s.desk);
  if (!desk) return null;
  return <DeskSettingsTab settings={desk.settings} onChange={(settings) => actions.deskSettings(settings)} />;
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

export function DeskScreen({ actions }: { actions: Actions }) {
  const desk = useShellStore((s) => s.desk);
  // Switched off while in front, the room goes and the panel before it comes back (B41).
  const off = desk !== null && !deskOn(desk);
  useEffect(() => {
    if (off) leaveDesk(actions);
  }, [off, actions]);
  // The room in front is one bot's (PRD Hide Bot 2 D-06, B7): its conversation and its threads.
  const place = useUiStore((s) => s.deskRoom);
  const narrow = useUiStore((s) => s.deskNarrow);
  const bot = botOf(desk, place.bot);
  const botId = bot?.id ?? DEFAULT_BOT;
  const threadsNow = useShellStore((s) => s.deskThreads);
  const now = useMemo(() => botNowParts(threadsNow, bot ? botId : null), [threadsNow, bot === null, botId]);
  useFollowMoved();
  useAnswerEndsWithItsPane();
  useDeskAgentOpens();
  useDeskLastTab();

  const room = useRoomActions(actions);
  // What the conversation's own words, chips and lines open goes to the conversation's side, a thread standing at the
  // right giving way as a file chip there makes it (operator decision 2026-12-18).
  const talk = useMemo(() => roomActions(actions, CONVERSATION), [actions]);
  const parts = useDeskPartActions(actions, talk, null);
  // The lines under a message's threads press as the same things do inside the thread, at that thread's left, which comes
  // to the right first (operator, thread #94, 2026-12-11): a session opens with the keyboard in its box while it asks, a
  // mission chip opens the map on the thread's desk (operator 2026-12-10), and a pull request its card there.
  const opens = useMemo<ConversationOpens>(() => ({
    pane: talk.pane,
    mission: talk.mission,
    mention: (mention) => threadMention(actions, talk, mention),
    parts,
    line: {
      child: (thread) => {
        const at = roomActions(actions, { thread, bot: botId });
        return { onSession: (pane, answer) => at.pane(pane, { answer }), parts: deskPartActions(actions, at, null) };
      },
      pulls: { of: (row) => row.made?.pulls ?? NO_MADE_PULLS, onOpen: (pull, thread) => roomActions(actions, { thread, bot: botId }).pull(pull) },
    },
  }), [actions, talk, parts, botId]);
  const openSessionPane = useUiStore((s) => leftSession(s.deskRoom));
  const chipSource = useSessionChipSource(room.session, openSessionPane);
  const talkChips = useSessionChipSource(talk.session, openSessionPane);
  // The panel folded away (`▯`, the core's per bot), or put away in a narrow room: the head carries the way to unfold it.
  const kept = useShellStore((s) => s.desk?.lane.bot_sides?.[place.bot]?.glance_folded ?? false);
  const folded = panelFolded(place, kept, narrow);
  // Which of the two boxes the cursor is in, the other dimmed (contract B21); a box whose agent is blocked keeps its own form.
  // One with another agent picked to go on with sends again, so it dims as any other (`goOn` in `talkSend.ts`).
  const goesOn = useUiStore(useShallow((s) => ({ centre: (s.deskBoxes[botBox(botId)]?.next ?? null) !== null, side: place.thread !== null && (s.deskBoxes[threadBox(place.thread)]?.next ?? null) !== null })));
  const blocked = useShellStore((s) => `${conversationRow(s.deskThreads, botId)?.blocked && !goesOn.centre ? "centre" : ""}${place.thread !== null && threadRow(place.thread, s.deskThreads)?.blocked && !goesOn.side ? "side" : ""}`);
  const active = activeBox(place, narrow, { centre: blocked.startsWith("centre"), side: blocked.endsWith("side") }, folded);
  const hasConversation = useShellStore((s) => conversationRow(s.deskThreads, botId) !== null);
  // The room's own box talks (its conversation's, `targetBox`).
  const talking = useTalkStore((s) => s.talk?.box === botBox(botId));

  if (!desk) return null;
  const head = (
    <DeskChatHead
      bot={bot}
      now={now}
      // `⚙` stands in the head whatever the right shows, and pressed while the settings stand there closes them (operator 2026-12-13).
      settings={bot ? { open: place.settings !== null, onToggle: () => (place.settings ? actions.closeBotSettings(place.settings) : actions.openBotSettings({ id: botId })) } : null}
      // `⋯ › 새 주제로 시작` once the room holds a conversation (mission-163).
      onTopic={hasConversation ? () => actions.deskNewTopic(botId) : null}
      onNow={() => actions.deskGlanceTop()}
      onUnfold={folded ? () => actions.deskPanelFold(false) : null}
      talking={talking}
    />
  );
  return (
    <SessionChipProvider source={chipSource}>
      <div className="flex min-h-0 min-w-0 flex-1" data-desk-screen="true">
        <DeskRoomView
          actions={actions}
          room={room}
          active={active}
          folded={folded}
          head={<DeskRoomHead>{head}</DeskRoomHead>}
          // Another bot's room is another conversation, its scroll, its unfolded lines and its box its own.
          chat={<SessionChipProvider source={talkChips}><DeskConversation key={botId} bot={bot} botId={botId} look={!sideTalks(place) || folded ? "only" : narrow ? "covered" : active === "centre" ? "open" : "dimmed"} actions={actions} room={opens} /></SessionChipProvider>}
        />
      </div>
    </SessionChipProvider>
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
 * `deskRoom.ts`); `CONVERSATION` for a press in the bot's conversation, whose opens stand in 파일, the 스레드 tab keeping
 * its thread (operator decision 2026-12-18; design.md rule 2); null for a press inside the thread in front, or in 파일.
 */
type PressedIn = { thread: number; bot: string } | typeof CONVERSATION | null;

const CONVERSATION = "conversation";

function useRoomActions(actions: Actions): RoomActions {
  return useMemo(() => roomActions(actions, null), [actions]);
}

function roomActions(actions: Actions, at: PressedIn): RoomActions {
  const front = () => {
    if (at === CONVERSATION) return actions.deskConversationPress();
    // What the press opens at the left takes the cursor, not the thread it comes with.
    if (at) actions.openDeskThread(at.thread, at.bot, { reply: false });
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
  return withActions(actions, {
    ...(scope ? actions.explorerIn(scope.device, scope.checkout.path) : {}),
    openMission: (missionId: string) => room.mission(missionId),
    openSessionPullRequest: (pull: Parameters<Actions["openSessionPullRequest"]>[0]) => room.pull(pull),
    openPrCard: (projectId: string, number: number) => room.card({ kind: "pull_request", workspace_id: projectId, number }),
    followRelation: (_source: string, target: string) => room.pane(target),
    openSessionBeside: (_source: string | null, target: string) => room.pane(target),
    openAgent: (pane: string) => room.pane(pane),
    // An HTML file opens as its page unless the Explorer asks for its source, as the Workspace's does.
    openFile: (path: string, preview: boolean, source = false) => openExplorerFile(actions, scope, path, { preview, source }),
    openFileBeside: (path: string) => openExplorerFile(actions, scope, path, { beside: true, source: true }),
  });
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
function DeskRoomView({ actions, room, head, chat, active, folded }: { actions: Actions; room: RoomActions; /** The room's head, across the conversation and the panel. */ head: ReactNode; chat: React.ReactNode; /** Which of the room's two boxes the cursor is in, the other dimmed (`activeBox`). */ active: TalkSide; /** The panel folded away (`panelFolded`). */ folded: boolean }) {
  const { t } = useInterfaceTranslation();
  const place = useUiStore((s) => s.deskRoom);
  const lane = useShellStore((s) => s.desk?.lane ?? NO_WIDTHS);
  const deskOf = useDeskThread();
  const view = useShellStore((s) => deskViewOf(s.rest, deskOf));
  // What the left's tree lists (B37; Doop 12-04 ⑨, 3): a session's checkout or a project's folder; with no tree, the
  // checkout of the session at the left, where its Explorer's opens land.
  // The conversation's own desk is the panel's 파일 tab rather than a left over the conversation (operator decisions
  // 2026-12-17 and 2026-12-18; mission-168): it shows whatever the desk holds, its tabs or a session, beside its explorer.
  const inFiles = filesShown(place);
  // 파일's explorer lists the bot's projects with one unfolded (frame 22, P1), its start folder until the operator picks.
  const start = useShellStore((s) => (inFiles ? (botOf(s.desk, place.bot)?.project?.id ?? null) : null));
  const unfolded = inFiles ? filesProject(place, start) : null;
  const kept = place.left?.tree ?? null;
  const tree: DeskTree | null = inFiles && (kept === null || "project" in kept) ? (unfolded === null ? null : { project: unfolded }) : kept;
  const leftPane = place.left?.session?.pane ?? null;
  const scopePlace = (rest: SnapshotRest | null) => (tree ? ("pane" in tree ? checkoutOfPane(rest, tree.pane) : projectPlace(rest, tree.project)) : leftPane ? checkoutOfPane(rest, leftPane) : null);
  const scopeCheckout = useShellStore((s) => scopePlace(s.rest)?.checkout ?? null);
  const scopeDevice = useShellStore((s) => scopePlace(s.rest)?.device ?? null);
  const scope = useMemo<ExplorerScope | null>(() => (scopeCheckout && scopeDevice ? { device: scopeDevice, checkout: scopeCheckout } : null), [scopeCheckout, scopeDevice]);
  const deskActions = useDeskPartActions(actions, room, scope);
  const tabs = view?.layout.display_count ?? 0;
  const shown = inFiles || deskShown(place, tabs);
  const floating = shown && !inFiles;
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
  const headFiles = <ThreadFilesButton folders={folders} shown={files.shown} remembered={files.remembered} chord={files.chord} picking={picking} onPicking={onPicking} onPress={files.press} onPick={files.pick} data-desk-list-files="true" />;
  const thisThread = t("desk.room.thisThread");
  const column = listed ? <><ListHead name={thisThread} label={thisThread} files={headFiles} fold={<ListFoldButton folded={false} onClick={() => actions.deskListColumn({ list_folded: true })} />} data-desk-list-head="list" /><ThreadList model={here.list} views={listViews} picked={picked} actions={listActions} /></> : null;
  // The list folded to its rail, which the operator alone folds and unfolds (operator decision 2026-12-10); its head is
  // the unfold, standing where the head's fold stood (operator, 2026-12-19), and under it the folder, which unfolds the
  // column on the tree, the column folding back as the tree closes (mission-152).
  const rail = listed ? <><ListHead compact name={thisThread} label={thisThread} files={headFiles} fold={<ListFoldButton folded onClick={() => actions.deskListColumn({ list_folded: false })} />} data-desk-list-head="rail" /><ThreadListRail model={here.list} views={listViews} picked={picked} actions={listActions} onUnfold={() => actions.deskListColumn({ list_folded: false })} /></> : null;
  // The tree's head: its open folder and what it lists, a project the thread touched (its name the pick of another when
  // the thread touched several) or the checkout of the session at the left, and the list icon that turns it back.
  const treeLabel = useShellStore((s) => (tree && scope ? ("project" in tree ? (catalogWorkspaces(s.rest).find((row) => row.id === tree.project)?.label ?? scope.checkout.label) : (scope.checkout.branch ?? scope.checkout.label)) : ""));
  // The conversation's project tree has no list to turn back to, so its head has no list button.
  const treeBack = tree && "pane" in tree
    ? <Hint label={t("panes.lane.toList")} shortcut={files.chord ?? undefined}><FilesButton back open data-desk-list-files="true" onClick={() => actions.deskToggleExplorer()} /></Hint>
    : place.thread === null ? null : headFiles;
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
  const treeHead = tree && scope ? <ListHead mark={<FolderOpenIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />} name={treeName} label={`${treeLabel} · ${scope.checkout.path}`} files={treeBack} fold={<ListFoldButton folded={false} onClick={() => actions.deskFoldTree()} />} data-desk-list-head="tree" /> : null;
  const views = here && place.left?.views ? <ThreadViews outputs={here.list.views?.all ?? NO_OUTPUTS} more={here.list.views?.more ?? false} origin={origin} onOpen={here.openOutput} /> : null;
  const narrow = useUiStore((s) => s.deskNarrow);
  const side = rightSide(place, folded);
  const sideLook: BoxLook = narrow ? "only" : active === "side" ? "open" : "dimmed";
  const threads = useShellStore((s) => threadCount(botThreads(s.deskThreads, place.bot)));
  // The conversation opened something not looked at yet: 파일's tab says so while another tab stands (operator 2026-12-20).
  const filesUnseen = conversationUnseen(useRoomLooks(place.bot));
  // A session at the left keeps Escape for itself (its ■, its terminal), so it is no Escape layer and Escape never folds
  // it (keyboard.ts); its `✕`, the dim and ⌘E do. A thread's desk dims the rest and Escape hides it first; it is where
  // the operator works, so it covers nothing for the close chords, and ⌘W closes a tab (B6). 파일 is a tab, which Escape
  // never steps back from (B17).
  useEscapeLayer(floating && session === null, () => actions.deskHideDesk(), false, true);
  // The keyboard goes back to the card or chip in the thread that opened its desk, when the desk folds with the thread
  // still standing (Escape, ⌘E, ✕). Only what is inside the thread is kept: a panel tab, the head or the conversation
  // holding the keyboard as the left opened is not its opener, and a tab switch or the settings take the thread and
  // so the chip away, leaving the keyboard where that press put it (mission-168 scenario S13).
  const opener = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    if (floating) {
      const held = document.activeElement;
      if (!opener.current) opener.current = held instanceof HTMLElement && held.closest("[data-hide-bot-thread]") ? held : null;
      return;
    }
    const back = opener.current;
    opener.current = null;
    if (back?.isConnected) back.focus();
  }, [floating]);
  const filesColumn = inFiles && (tree === null || "project" in tree) ? <RoomFiles bot={place.bot} start={start} unfolded={unfolded} scope={scope} view={view} actions={actions} deskActions={deskActions} /> : null;
  const desk = shown ? (
    <DeskDeskView view={view} actions={deskActions} scope={tree && !filesColumn ? scope : null} treeHead={treeHead} column={filesColumn ?? column} tool={filesColumn ? "explorer" : "list"} rail={filesColumn ? <RoomFilesRail bot={place.bot} actions={actions} /> : rail} lane={lane} onColumn={(change) => actions.deskListColumn(change)} expanded={place.left?.expanded ?? false} session={session} panel={inFiles}>
      {session ? <DeskSessionPanel key={session.pane} session={session} records={records} expanded={place.left?.expanded ?? false} panel={inFiles} actions={actions} deskActions={deskActions} room={room} /> : views}
    </DeskDeskView>
  ) : null;
  const roomPictures = useCallback<OpenPicture>((images, at) => actions.deskShowPictures(images, at, "room"), [actions]);
  const threadPictures = useCallback<OpenPicture>((images, at) => actions.deskShowPictures(images, at, "thread"), [actions]);
  // A picture pressed in the conversation stands in the panel's place, one pressed in a thread at the thread's left (rule 1).
  const picture = place.picture ? <RoomPictureView key={pictureKey(place.picture)} picture={place.picture} actions={actions} /> : null;
  const tab = side === "glance" ? <DeskGlance key={place.bot} actions={actions} bot={place.bot} />
    : side === "thread" || side === "start" || side === "threads" ? <RoutePictures open={threadPictures}><ThreadsTab place={place} look={sideLook} actions={actions} room={room} onThread={onThread} /></RoutePictures>
    : side === "files" ? <div className="flex min-h-0 min-w-0 flex-1" data-desk-tab-panel="right">{desk}</div>
    : side === "automations" ? <DeskAutomations key={place.bot} bot={place.bot} automation={place.automation} actions={actions} />
    : null;
  return (
    <>
    <DeskRoom
      head={head}
      chat={<RoutePictures open={roomPictures}>{chat}</RoutePictures>}
      widths={lane}
      expanded={place.left?.expanded ?? false}
      wide={place.wide}
      side={side === null ? null : side === "settings" && place.settings && place.picture?.from !== "room" ? (
        <BotSettingsPanel key={place.settings.id} open={place.settings} actions={actions} onClose={() => actions.closeBotSettings(place.settings!)} standing={() => useUiStore.getState().deskRoom.settings === place.settings} back={t(PANEL_TAB_WORDS[place.tab])} />
      ) : (
        <RoomPanel tab={place.tab} threads={threads} filesUnseen={filesUnseen} wide={place.wide} narrow={narrow} onTab={(next) => actions.deskSelectTab(next)} onWide={() => actions.deskToggleWide()} onFold={() => actions.deskPanelFold(true)}>{picture !== null && place.picture?.from === "room" ? <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-room-picture="panel">{picture}</div> : tab}</RoomPanel>
      )}
      panel={picture !== null && place.picture?.from === "thread" && place.thread !== null ? <ThreadLeft thread={place.thread}>{picture}</ThreadLeft> : floating && place.thread !== null ? <ThreadLeft thread={place.thread}>{desk}</ThreadLeft> : null}
      strip={side === "thread" ? <ThreadStrip onBack={() => actions.deskHideDesk()} /> : null}
      onDim={() => (place.picture?.from === "thread" ? actions.deskClosePicture() : actions.deskHideDesk())}
      onWidth={(panel, width) => actions.deskLaneWidth(panel, width)}
      onNarrow={(now) => useUiStore.getState().setDeskNarrow(now)}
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

/**
 * What a thread opened, at the left over the conversation beside the thread (design.md, Where a press opens, rule 2;
 * Settled 1; frame 15): the thread's own desk as it stands, under one line naming the thread it was opened in
 * (`#30 첫 장면 정하기에서 연 것`), so the left never reads as the conversation's.
 */
function ThreadLeft({ thread, children }: { thread: number; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const row = useShellStore((s) => threadRow(thread, s.deskThreads));
  const name = row ? `#${thread} ${row.title}` : `#${thread}`;
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-thread-left={thread}>
      {/* As tall as the panel's head beside it (`RoomPanel`), so the line under both runs straight across. */}
      <div className="flex shrink-0 items-center border-b border-border py-sm pr-sm pl-md text-caption text-muted-foreground" data-desk-thread-left-head={thread}>
        <span className="flex h-(--size-control) min-w-0 items-center gap-xs">
          {row ? <ThreadMark row={row} /> : null}
          <span className="min-w-0 truncate">{t("desk.room.openedIn", { thread: name })}</span>
        </span>
      </div>
      {children}
    </div>
  );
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
 * A picture pressed anywhere in the room, opened beside where it was pressed (design.md, Where a press opens, rule 1;
 * operator 2026-12-22): the conversation's picture view (`ImagePreview`, `docked`), a checkout's file read from its machine
 * under its checkout, a message's pictures as it drew them with ‹ › round them; Esc and ✕ close it.
 */
function RoomPictureView({ picture, actions }: { picture: RoomPicture; actions: Actions }) {
  const close = (at: number | null) => (at === null ? actions.deskClosePicture() : "images" in picture ? actions.deskShowPictures(picture.images, at, picture.from) : undefined);
  if ("images" in picture) return <ImagePreview docked images={picture.images} at={picture.at} onAt={close} />;
  return <RoomFilePicture picture={picture.file} onAt={close} />;
}

function RoomFilePicture({ picture, onAt }: { picture: DeskPicture; onAt: (at: number | null) => void }) {
  const read = useImageFile(picture.path, useFileSource(picture.device, picture.root));
  useEffect(() => {
    if (read === "failed") useShellStore.getState().noteDiagnostic("desk picture: the file could not be read");
  }, [read]);
  const images = useMemo(() => [read === "failed" ? { src: null, name: picture.name, failed: true as const } : { src: read, name: picture.name }], [read, picture.name]);
  return <ImagePreview docked images={images} at={0} onAt={onAt} />;
}

/** One picture's view per what it shows, so another picture opens fresh. */
function pictureKey(picture: RoomPicture): string {
  return "file" in picture ? `file:${picture.file.device}:${picture.file.path}` : `images:${picture.images.map((image) => image.name).join("|")}`;
}

/**
 * `편집` pressed inside the room (mission-135 bot-side-automation): the automation screen's form in the dialog `＋ 새
 * 자동화` opens over the bot; a save or a cancel puts it away, and so does the automation going, or leaving this bot.
 */
function DeskAutomationEdit({ bot, editing, actions }: { bot: string; editing: DeskRoomWindow["editing"]; actions: Actions }) {
  const section = useShellStore((s) => s.automations);
  const automation = editing === null ? null : (section?.items.find((one) => one.id === editing.id) ?? null);
  const stays = automation !== null && automation.bot?.id === bot;
  useEffect(() => {
    if (editing !== null && section !== null && !stays) actions.closeAutomationEdit();
  }, [editing, section, stays, actions]);
  return (
    <AutomationDialog open={stays} onClose={() => actions.closeAutomationEdit()}>
      {stays && section ? <AutomationForm key={automation.id} section={section} automation={automation} dialog={{ bot, close: () => actions.closeAutomationEdit(), task: editing?.task === true }} actions={actions} /> : null}
    </AutomationDialog>
  );
}

/**
 * A Hide Bot thread at the room's right (PRD hide-bot-threads D-15, B11-B16; final.html ⑥⑦): its head, the message of the
 * conversation it started from with who opened it (contract B5, B23), then its messages with its own box. A session it
 * names opens at the room's left, the thread staying here, and its head leads to the Workspace (operator decision
 * 2026-12-09, thread #66). A thread the core no longer keeps closes, and 개요 stands there again (B45).
 */
function DeskThreadView({ thread, look, actions, room, onThread }: { thread: number; look: BoxLook; actions: Actions; room: RoomActions; /** Hears what the left draws of the thread: its list, and the gone sessions its page knows, which the left opens their records from. */ onThread: (known: ThreadKnown) => void }) {
  const { t } = useInterfaceTranslation();
  const talk = useTalkPage(thread, undefined, actions);
  const { read, row, sessions, records, outputs, openOutput } = talk;
  const hasTab = useShellStore((s) => threadTabPlace(s.rest, thread) !== null);
  const desk = useShellStore((s) => s.desk);
  const face = row ? rowBotFace(row, desk) : HIDE_FACE;
  const box = useRef<MentionInputHandle>(null);
  // Its messages start no thread of their own: threads go one level deep (contract B5).
  const posts = usePostMenu(threadBox(thread), face.name, actions);
  const ring = useArrivalRing(threadBox(thread));
  const gone = read.state === "gone";
  useEffect(() => {
    if (!gone) return;
    actions.deskDropSide(thread);
    // A swept thread takes no more replies, so its unsent words go with it.
    useUiStore.getState().setDeskBox(threadBox(thread), { ...EMPTY_BOX });
  }, [gone, actions, thread]);
  const treeFolders = useThreadTreeFolders(talk.projects);
  const findPlace = useMemo(() => ({ bot: { thread } }), [thread]);
  const lines = useThreadSessionLines(sessions);
  const list = useThreadListModel(thread, row, sessions);
  // A cleared View that changed since (opened again, or looked at) is let go, so it does not leave the list again once read.
  const cleared = useUiStore((s) => s.deskRoom.left?.cleared ?? NO_PANES);
  const viewKey = list.viewKey;
  useEffect(() => {
    const stale = staleListKeys(cleared, outputs, viewKey);
    if (stale.length > 0) actions.deskListForget(stale);
  }, [cleared, outputs, viewKey, actions]);
  useEffect(() => onThread({ thread, records, list, openOutput, folders: treeFolders }), [onThread, thread, records, list, openOutput, treeFolders]);
  // Open while the left is drawn, as ⌘E and the toggle read it (`toggleLeft`).
  const deskTabs = useShellStore((s) => deskViewOf(s.rest, thread)?.layout.display_count ?? 0);
  const leftOpen = useUiStore((s) => deskShown(s.deskRoom, deskTabs));
  const listChord = useShellStore((s) => commandLabel("toggle_lane", s.rest?.ui_state)) || null;
  // Its chips read the gone sessions its page keeps past the snapshot's caps too, so an ended one still opens (D-28).
  const chips = useSessionChipSource(room.session, null, records);
  const opens = useSideOpens(actions, room);
  const origin = row?.origin ?? null;
  const onStart = useMemo(() => (origin ? () => actions.showDeskStart({ conversation: origin.conversation, item: origin.item }) : null), [actions, origin?.conversation, origin?.item]);
  // `작업공간 ↗` while the thread has a tab or a session standing anywhere, a device's included.
  const workspace = hasTab || lines.length > 0 ? { lines, onOpen: () => openThreadWorkspace(actions, thread, lines), onSession: (session: ThreadSession) => room.pane(session.pane) } : null;
  const title = row?.title ?? "";
  const page = read.page;
  return (
    <AnswerFolders.Provider value={talk.folders}>
    <GoneThreads.Provider value={talk.gone}>
    <SessionChipProvider source={chips}>
    <div className="relative flex min-h-0 min-w-0 flex-1 flex-col bg-background" data-hide-bot-thread={thread}>
      {ring}
      <ThreadMade made={row?.made} row={row} folders={treeFolders} actions={actions} room={room}>
        {(made, more) => (
          <ThreadHead
            thread={thread}
            title={title}
            row={row}
            post={threadPost(row)}
            onStart={onStart}
            panel={<ThreadPanelToggle open={leftOpen} count={list.count} chord={listChord} asks={row?.mark === "turn" && !row.mark_read} unseen={outputs.some((output) => !output.seen)} onToggle={() => actions.deskToggleList()} />}
            workspace={workspace}
            chips={made}
            more={more}
            onBack={() => actions.deskCloseSession()}
          />
        )}
      </ThreadMade>
      <ThreadAutomationBand thread={thread} actions={actions} />
      <DeskTalk
        target={{ kind: "thread", thread }}
        side="side"
        talk={talk}
        bot={row ? rowBot(row) : DEFAULT_BOT}
        face={face}
        look={look}
        words={{ label: t("desk.panel.replyLabel", { number: thread }), to: t("desk.talk.toThread", { number: thread, title }) }}
        sends={null}
        head={<DeskFindBar actions={actions} place={findPlace} />}
        top={origin && page ? (
          <>
            <OriginQuote message={page.start ?? null} opened={origin.opened_by} bot={face.name} onShow={() => onStart?.()} />
            {page.head.author?.kind === "bot" && page.head.text && !row?.talk ? <OpeningWords head={page.head} bot={face.name} /> : null}
          </>
        ) : row?.source === "hotkey" ? <PeekContinueLine row={row} /> : null}
        replies={origin === null}
        posts={posts}
        box={box}
        actions={actions}
        room={opens}
        bar={null}
      />
    </div>
    </SessionChipProvider>
    </GoneThreads.Provider>
    </AnswerFolders.Provider>
  );
}

/** What a press in a conversation at the right opens: a session at the left, a mission's map and a mention as anywhere in the room. */
function useSideOpens(actions: Actions, room: RoomActions) {
  const parts = useDeskPartActions(actions, room, null);
  return useMemo(() => ({ pane: room.pane, mission: room.mission, mention: (mention: DeskMention) => threadMention(actions, room, mention), parts }), [actions, room, parts]);
}

/**
 * A new thread not sent yet, at the room's right (contract B6; drawing 07): the message it starts from, what it will start
 * knowing, and its box, whose bar picks the agent until the first message goes. Nothing of it stands anywhere until words
 * or files are in the box.
 */
function DeskStartView({ start, botId, look, actions, room }: { start: ThreadStart; botId: string; look: BoxLook; actions: Actions; room: RoomActions }) {
  const { t } = useInterfaceTranslation();
  const desk = useShellStore((s) => s.desk);
  const usage = useShellStore((s) => s.usage);
  const bot = botOf(desk, botId);
  const face = bot ?? HIDE_FACE;
  const talk = useTalkPage(null, undefined, actions);
  const box = useRef<MentionInputHandle>(null);
  const posts = usePostMenu(startBox(start), face.name, actions);
  const message = useStartMessage(start, face);
  const opens = useSideOpens(actions, room);
  const selection = bot?.selection ?? desk?.selection ?? NO_SELECTION;
  const sends = deskChosenAgent(selection, desk?.agents ?? []) ?? null;
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-background" data-hide-bot-start={start.item}>
      <StartHead onBack={() => actions.deskCloseSession()} />
      <DeskTalk
        target={{ kind: "start", bot: botId, start }}
        side="side"
        talk={talk}
        bot={botId}
        face={face}
        look={look}
        words={{ label: t("desk.talk.toNew"), to: t("desk.talk.toNew") }}
        sends={sends}
        head={null}
        top={<OriginQuote message={message} opened={null} bot={face.name} onShow={() => actions.showDeskStart(start)} />}
        posts={posts}
        box={box}
        actions={actions}
        room={opens}
        bar={desk ? <DeskAgentBar agents={desk.agents} selection={selection} usage={usage} pickFirst={sends === null} onAgent={(id, profile) => actions.deskSelect(id, null, null, botId, profile)} onModel={(model) => actions.deskSelect(null, model, null, botId)} onEffort={(effort) => actions.deskSelect(null, null, effort, botId)} /> : null}
      />
    </div>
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
function ThreadMade({ made, row, folders, actions, room, children }: { made: DeskThreadMade | undefined; row: DeskThreadRow | null; folders: readonly ThreadFolder[]; actions: Actions; room: RoomActions; children: (chips: ReactNode, more: ReactNode) => ReactNode }) {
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
  // `⋯` holds the thread's `파일` and its row's menu (design.md settled 2).
  const { finds: { onMenu }, dialog } = useRoomThreadPresses(actions, row ? rowBot(row) : DEFAULT_BOT);
  // An automation's thread offers its automation first (round-3, automation and thread both ways).
  const automation = useThreadAutomation(row?.number ?? null);
  const more = <>{dialog}<ThreadMoreMenu row={row} folders={folders} chord={files.chord} picking={picking} onPicking={onPicking} onFiles={() => { if (files.press()) onPicking(true); }} onPick={files.pick} onMenu={(action) => row && onMenu(row, action)} onAutomation={automation ? () => actions.openAutomation(automation.id, null, "bot") : null} /></>;
  return children(chips, more);
}

/** The automation whose one thread `thread` is (`automationOfThread`), none for any other thread. */
function useThreadAutomation(thread: number | null) {
  const items = useShellStore((s) => s.automations?.items);
  return useMemo(() => (thread === null || !items ? null : automationOfThread(thread, items)), [thread, items]);
}

/** The band under an automation's thread's head, to its automation (round-3, automation and thread both ways). */
function ThreadAutomationBand({ thread, actions }: { thread: number; actions: Actions }) {
  const automation = useThreadAutomation(thread);
  const zone = useShellStore((s) => s.automations?.zone);
  return automation ? <AutomationThreadBand automation={automation} zone={zone} onOpen={() => actions.openAutomation(automation.id, null, "bot")} /> : null;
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

const NO_PARTS: readonly DeskBotPart[] = [];
const NO_RECORDS: readonly DeskRecord[] = [];

/** The threads `› n개 더` under 읽을 것 adds. */
const GLANCE_READS = 50;

/** What a press on a bot's thread does in its room's lists: open it in 스레드, its menu, `취소` and `다시 시도`. */
function useRoomThreadPresses(actions: Actions, bot: string) {
  const threads = useShellStore((s) => s.deskThreads);
  const { onCancel, onRetry, onMenu, failure, dialog } = useThreadPresses(actions, (thread) => threadRow(thread, threads));
  // A list that only finds a thread offers no `취소` or `다시 시도` of its own (drawing 10); its menu and the thread do.
  const finds = useMemo(() => ({ onOpen: (thread: number) => actions.openDeskThread(thread, bot), onMenu }), [actions, bot, onMenu]);
  const presses = useMemo(() => ({ ...finds, onCancel, onRetry, failure }), [finds, onCancel, onRetry, failure]);
  return { finds, presses, dialog };
}

/** Desk's cards by id, which a reply that is a session's card names. */
function useDeskJobs(): Readonly<Record<string, DeskJob>> {
  const section = useShellStore((s) => s.deskJobs);
  return useMemo(() => Object.fromEntries((section?.jobs ?? NO_JOBS).map((job) => [job.id, job])), [section]);
}

/**
 * 개요, the panel's first tab (PRD Hide Bot 2 D-28; contract B19; mission-168 frame 17), or its `최근 7일` page
 * (`deskRoom.page`) until its `‹`: the bot's threads that go on now as one list under `지금 n`, or the last ones while none does, each pressed open in 스레드;
 * `다음 자동화`, the next automation's card with `자동화 n ›` to the 자동화 tab; `바깥에서 온 대화`, one row per place, which
 * lists that talk in 스레드; and the week's row at its foot.
 */
function DeskGlance({ actions, bot }: { actions: Actions; bot: string }) {
  const threads = useShellStore((s) => s.deskThreads);
  const jobs = useDeskJobs();
  const automationSection = useShellStore((s) => s.automations);
  const automationItems = automationSection?.items;
  const automations = useMemo(() => botAutomations(automationItems, bot), [automationItems, bot]);
  const desk = useShellStore((s) => s.desk);
  const named = desk?.bots !== undefined;
  // The bot's outside connections and the codes made for it (PRD external-connections B1, B5); only this machine's own window makes them (B38).
  const access = useShellStore((s) => s.access);
  const reach = useMemo(() => botConnections(access, bot), [access, bot]);
  const ownWindowOnly = useShellStore((s) => ownWindow(s.pairing));
  const rest = useShellStore((s) => s.rest);
  const node = useShellStore((s) => s.usage?.nodes[0]);
  const read = useMemo(() => botWeekRead(node, bot), [node, bot]);
  const page = useUiStore((s) => s.deskRoom.page);
  const top = useUiStore((s) => s.deskRoom.top);
  const held = botThreads(threads, bot);
  const parts = held?.parts ?? NO_PARTS;
  const conversation = held?.conversation?.number ?? null;
  const outside = useMemo(() => outsideRows(threads, bot), [threads, bot]);
  // 읽을 것 past the rows the window was sent, read as far as `› n개 더` asked.
  const [asked, setAsked] = useState(0);
  const unread = useThreadPages({ bot, unread: true, on: named && asked > 0 });
  const sections = useMemo(() => nowSections(threads, named ? bot : null, asked > 0 ? unread.rows : NO_ROWS), [threads, named, bot, asked, unread.rows]);
  const reads = sections.find((one) => one.group === "done")?.lines.length ?? 0;
  useEffect(() => { if (reads < asked && unread.more && unread.state === "ready") unread.onMore(); }, [reads, asked, unread]);
  // With nothing going on, the threads that moved last stand in 지금's place (operator 2026-12-22).
  const idle = named && sections.length === 0;
  const over = useThreadPages({ bot, ongoing: false, on: idle });
  const recent = useMemo(() => (idle ? [...over.rows].sort(laterFirst).slice(0, RECENT_THREADS) : NO_ROWS), [idle, over.rows]);
  const { presses, dialog } = useRoomThreadPresses(actions, bot);
  const automationPresses = useAutomationPresses(actions, bot);
  const own = named ? botOf(desk, bot) : null;
  const week = workedWeek(read);
  if (page === "week" && week) {
    return (
      <BotWeekDetail
        week={week}
        failed={read.state === "ready" && read.failed}
        counts={(() => { const runs = automationRuns(automations, Date.now()); return { automationRuns: runs.runs, automationFailed: runs.failed, cut: runs.cut }; })()}
        // A project Hide no longer lists keeps the name the bot's threads recorded it by.
        projectName={(id) => catalogWorkspaces(rest).find((workspace) => workspace.id === id)?.label ?? parts.find((part) => part.project?.id === id)?.project?.label ?? null}
        conversation={conversation}
        onThread={(thread) => actions.openDeskThread(thread, bot)}
        onBack={() => actions.deskPageBack()}
      />
    );
  }
  return (
    <>
      {dialog}
      <GlancePanel
        top={top}
        now={idle ? <RecentThreads rows={recent} total={threadCount(held)} jobs={jobs} presses={presses} onAll={() => actions.deskSelectTab("threads")} /> : <NowList sections={sections} rest={{ pages: unread, whole: asked > 0 && unread.state === "ready" && !unread.more, onMore: () => setAsked(reads + GLANCE_READS) }} conversation={conversation} jobs={jobs} presses={presses} />}
        automation={<NextAutomationPart automations={automations} zone={automationSection?.zone} presses={automationPresses} onAll={() => actions.deskSelectTab("automations")} newForm={newAutomationForm(automationSection, bot, actions)} />}
        outside={own ? <OutsideSources bot={{ id: bot, face: own }} rows={outside} connections={reach.connections} invites={reach.invites} own={ownWindowOnly} connectable={access !== null && access !== undefined} actions={actions} onOpen={(opened) => actions.deskOpenOutside(bot, opened)} /> : null}
        week={<BotWeekLine read={read} onOpen={() => actions.deskOpenPage("week")} />}
      />
    </>
  );
}

/**
 * The 스레드 tab (mission-168, frames 11, 20): the thread or the new thread open in it, else its list (`ThreadsList`),
 * which comes back where it was left (`deskRoom.threadsList`) when the thread's `‹` closes it.
 */
function ThreadsTab({ place, look, actions, room, onThread }: { place: DeskRoomWindow; look: BoxLook; actions: Actions; room: RoomActions; onThread: (known: ThreadKnown) => void }) {
  // What the list had read, kept while a thread stands over it, so `‹` finds its rows and scroll past the first page.
  const pages = useRef<ThreadsListPages>({ going: { current: null }, over: { current: null } });
  if (place.thread !== null) return <DeskThreadView key={place.thread} thread={place.thread} look={look} actions={actions} room={room} onThread={onThread} />;
  if (place.start !== null) return <DeskStartView key={startBox(place.start)} start={place.start} botId={place.bot} look={look} actions={actions} room={room} />;
  return <ThreadsTabList key={place.bot} bot={place.bot} kept={place.threadsList} pages={pages.current} actions={actions} />;
}

/** The 스레드 tab's list with its rows' presses and the delete question they can raise. */
function ThreadsTabList({ bot, kept, pages, actions }: { bot: string; kept: ThreadsListPlace; pages: ThreadsListPages; actions: Actions }) {
  const jobs = useDeskJobs();
  const { finds, dialog } = useRoomThreadPresses(actions, bot);
  return <>{dialog}<ThreadsList bot={bot} jobs={jobs} presses={finds} actions={actions} kept={kept} pages={pages} onLeave={(left) => actions.deskThreadsListLeave(bot, left)} /></>;
}

/**
 * 파일's explorer column (mission-168, frames 3 and 22, P1; design.md, 파일 tab): every project of the bot in one tree,
 * the start folder first and unfolded until the operator picks another (`filesProject`), the unfolded one's tree under
 * its row, and what the bot's threads opened, each with its thread's `#n` there and in the tree; a press opens it in
 * 파일 (`tabFor`), a picture in the picture viewer. With no project, `시작 폴더 정하기` stands in the tree's place.
 */
function RoomFiles({ bot, start, unfolded, scope, view, actions, deskActions }: { bot: string; start: string | null; unfolded: string | null; scope: ExplorerScope | null; view: import("./snapshot").DeskViewSnapshot | null; actions: Actions; deskActions: Actions }) {
  const parts = useShellStore((s) => botThreads(s.deskThreads, bot)?.parts ?? NO_PARTS);
  const conversation = useShellStore((s) => botThreads(s.deskThreads, bot)?.conversation?.number ?? null);
  const jobs = useShellStore((s) => s.deskJobs);
  const made = useMemo(() => madeFiles(jobs?.glance.files ?? NO_GLANCE_FILES, bot, conversation, jobs), [jobs, bot, conversation]);
  const looks = useRoomLooks(bot);
  const rest = useShellStore((s) => s.rest);
  // A project only a made file, or the tree the operator unfolded (one just added), lies in stands too, after the core's.
  const projects = useMemo(() => {
    const listed = catalogWorkspaces(rest);
    // A made file's project is the one whose checkout (a worktree too) holds it, as the core names its root.
    const of = (file: RoomLook) => (file.checkout === null || file.device_id === null ? null : checkoutAtRoot(rest, file.device_id, file.checkout)?.workspace ?? null);
    const lies = [...looks.map(of), unfolded].flatMap((id) => (id === null ? [] : (listed.find((one) => one.id === id) ?? [])));
    return roomProjects(parts, lies);
  }, [parts, looks, unfolded, rest]);
  const marks = useMemo(() => (scope ? madeMarks(made, scope.device, scope.checkout.path) : undefined), [made, scope]);
  const opened = useMemo(() => openedFiles(view, scope ? { device: scope.device, root: scope.checkout.path } : null), [view, scope]);
  const device = localDeviceId(rest);
  return (
    <FilesExplorer
      projects={projects}
      unfolded={unfolded}
      tree={scope ? <ExplorerTree inline actions={deskActions} scope={scope} opened={opened} marks={marks} /> : null}
      looks={looks}
      start={<FilesStart bot={bot} actions={actions} />}
      onProject={(project) => actions.deskFilesProject(project, start)}
      onAdd={() => actions.openAddProject(device, { purpose: null, onAdded: (project) => actions.deskFilesProject(project.id, start) })}
      onLook={(file) => actions.deskOpen({ kind: "output", output: file })}
      onSearch={() => actions.openFilePalette()}
      onFold={() => actions.deskListColumn({ list_folded: true })}
    />
  );
}

/** The 파일 tab's `볼 것` of bot `bot`: what it, its threads and their sessions opened, its own conversation's too (`roomLooks`). */
function useRoomLooks(bot: string): RoomLook[] {
  const conversation = useShellStore((s) => botThreads(s.deskThreads, bot)?.conversation?.number ?? null);
  const jobs = useShellStore((s) => s.deskJobs);
  return useMemo(() => roomLooks(jobs?.glance.files ?? NO_GLANCE_FILES, bot, conversation, jobs), [jobs, bot, conversation]);
}

/** The 파일 explorer folded to its rail (`FilesRail`), which unfolds it. */
function RoomFilesRail({ bot, actions }: { bot: string; actions: Actions }) {
  const looks = useRoomLooks(bot);
  return <FilesRail looks={looks} onUnfold={() => actions.deskListColumn({ list_folded: false })} />;
}

/**
 * 파일 with no project (design.md, 파일 tab: no project): `시작 폴더 정하기`, which saves the bot's start folder as its
 * settings do (mission-134 decisions 8, 9); a bot that has one shows nothing here.
 */
function FilesStart({ bot, actions }: { bot: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const refusal = useRefusalWords();
  const own = useShellStore((s) => (s.desk?.bots === undefined ? null : botOf(s.desk, bot)));
  const rest = useShellStore((s) => s.rest);
  // A start folder save the core refused, said under the button until the next pick (M5).
  const [startError, setStartError] = useState<string | null>(null);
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
  if (!own || own.project !== null) return null;
  return (
    <StartFolder
      projects={catalogWorkspaces(rest).filter((workspace) => workspace.device_id === device).map((workspace) => ({ id: workspace.id, label: workspace.label, path: workspace.path }))}
      error={startError}
      onPick={saveStart}
      onAdd={() => actions.openAddProject(device, { purpose: "bot_start_folder", onAdded: (project) => saveStart(project.id) })}
    />
  );
}

/** `＋ 새 자동화`'s form over bot `bot`, in 개요 and the 자동화 tab alike: the automation form in a dialog, its bot fixed. */
function newAutomationForm(section: import("./snapshot").AutomationsSection | null, bot: string, actions: Actions): NewAutomationForm {
  return (close) => (section ? <AutomationForm section={section} automation={null} dialog={{ bot, close }} actions={actions} /> : null);
}

/**
 * The 자동화 tab (mission-168 frame 8; B71-B73): a card per automation that writes to the bot, or the detail of the one
 * pressed (`automation`) under `‹ 자동화 › <name>`, a run row there opening its thread in 스레드 and `편집` standing the
 * form in a dialog over the bot. Once the automation is gone, removed here or anywhere, its cards stand again.
 */
function DeskAutomations({ bot, automation: id, actions }: { bot: string; automation: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const section = useShellStore((s) => s.automations);
  const automations = useMemo(() => botAutomations(section?.items, bot), [section?.items, bot]);
  const presses = useAutomationPresses(actions, bot);
  const botName = useShellStore((s) => botOf(s.desk, bot)?.name ?? "");
  const automation = id === null ? null : (section?.items.find((one) => one.id === id) ?? null);
  const gone = id !== null && section !== null && automation === null;
  useEffect(() => {
    if (gone && useUiStore.getState().deskRoom.automation === id) actions.deskAutomationBack();
  }, [gone, id, actions]);
  // Removed here, the cards stand again once the section no longer holds it (above).
  const place = useMemo(() => ({ onBack: null, onEdit: () => (id === null ? undefined : actions.editAutomation(id, "bot")), onRemoved: () => undefined }), [actions, id]);
  if (id === null) {
    return <AutomationsTab automations={automations} bot={botName} zone={section?.zone} presses={presses} onThread={(thread) => actions.openDeskThread(thread, bot)} />;
  }
  // The way back stands whatever the section holds, so a detail whose automation has not come yet still leads back.
  return (
    <section className="@container/missions flex min-h-0 flex-1 flex-col" aria-label={automation?.name ?? t("automationScreen.title")} data-desk-automation-side={id}>
      <GlanceCrumb title={automation?.name ?? t("automationScreen.title")} back={t("desk.roomPanel.tab.automations")} onBack={() => actions.deskAutomationBack()} />
      {automation ? <AutomationDetail automation={automation} run={null} actions={actions} place={place} /> : null}
    </section>
  );
}

/**
 * B35: a file Desk's agent puts on the desk this window's room shows shows it
 * while this window shows Desk; on any other screen or another thread nothing
 * moves, and the tab waits on its desk until something next opens there. Only
 * a move of that desk's number after the room came to it shows it.
 */
function useDeskAgentOpens() {
  const thread = useDeskThread();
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
  const thread = useDeskThread();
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
function DeskDeskView({ view, actions, scope, treeHead, column, tool = "list", rail, lane, onColumn, expanded, session, panel, children }: { view: import("./snapshot").DeskViewSnapshot | null; actions: Actions; scope: ExplorerScope | null; /** The tree's head, over it in the column (`ListHead`). */ treeHead: ReactNode; /** A thread's list, or 파일's explorer (`tool`), in the column while no tree takes it. */ column: ReactNode; tool?: "list" | "explorer"; /** The column folded to its rail: a thread's list's, or 파일's explorer's (`FilesRail`). */ rail: ReactNode; /** The column's width and fold, the core's. */ lane: import("./snapshot").DeskLane; onColumn: (change: ListColumnChange) => void; expanded: boolean; session: DeskLeftSession | null; /** The desk is 파일 in the panel, whose head widens it and whose tabs replace its `✕`. */ panel: boolean; /** One session, or 볼 것 all; none for the desk's View areas. */ children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const ends = useMemo(() => ({ onClose: () => actions.deskHideDesk(), expanded, onExpand: () => actions.deskToggleExpanded(), panel }), [actions, expanded, panel]);
  // A file the desk already shows reads `열림` in the tree, matched by its machine, checkout and path (`openedFiles`).
  const opened = useMemo(() => openedFiles(view, scope ? { device: scope.device, root: scope.checkout.path } : null), [view, scope]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1" data-workspace-screen={session ? undefined : DESK_SCREEN} data-desk-desk={view?.layout.display_count ?? 0} data-desk-left={session ? "session" : children ? "all_views" : "views"}>
      {scope ? <DeskListColumn tool="explorer" lane={lane} rail={null} onChange={onColumn}>{treeHead}<ExplorerTree actions={actions} scope={scope} opened={opened} /></DeskListColumn> : column ? <DeskListColumn tool={tool} first={tool === "explorer" ? "tree" : "floor"} lane={lane} rail={rail} onChange={onColumn}>{column}</DeskListColumn> : null}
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

const NO_OUTPUTS: readonly DeskOutput[] = [];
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
function DeskSessionPanel({ session, records, expanded, panel, actions, deskActions, room }: { session: DeskLeftSession; records: readonly DeskRecord[]; expanded: boolean; /** It stands in 파일, whose head widens it. */ panel: boolean; actions: Actions; deskActions: Actions; room: RoomActions }) {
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
    ? <DeskRecordPanel record={record} expanded={expanded} panel={panel} actions={actions} deskActions={deskActions} room={room} />
    : <DeskLivePanel paneId={paneId} terminalAsked={session.terminal} expanded={expanded} panel={panel} identity={identity ?? (record && asleep ? { title: asleep.identity_label, node: asleep.node_id, checkout: asleep.checkout_path, session: asleep.session_id ?? null } : null)} asleep={asleep} actions={actions} deskActions={deskActions} room={room} />;
}

/**
 * The strip over the session at the left, level with the thread's head: its agent and its work name as its head names
 * them, then the left's `⤢` and `✕`, which fold the left and leave the thread at the right (operator decision
 * 2026-12-09, thread #66), as the desk's tab strip ends; in 파일 (`panel`) the panel's head widens it, so `⤢` is not
 * drawn, and `✕` gives 파일 back to what it showed.
 */
function LeftSessionStrip({ title, kind, expanded, panel, actions }: { title: string; kind: string | null; expanded: boolean; panel: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pr-xs pl-sm text-caption" data-desk-left-strip="true">
      {kind ? <AgentMark kind={kind} /> : null}
      <span className="min-w-0 flex-1 truncate text-foreground">{title}</span>
      {panel ? null : <DeskWideButton expanded={expanded} onExpand={() => actions.deskToggleExpanded()} />}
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
function DeskRecordPanel({ record, expanded, panel, actions, deskActions, room }: { record: DeskRecord; expanded: boolean; panel: boolean; actions: Actions; deskActions: Actions; room: RoomActions }) {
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
    <LeftSessionStrip title={record.title} kind={record.agent_kind} expanded={expanded} panel={panel} actions={actions} />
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
function DeskLivePanel({ paneId, terminalAsked, expanded, panel, identity, asleep, actions, deskActions, room }: { paneId: string; /** `터미널 ⌘J` asked for its terminal in place of its conversation. */ terminalAsked: boolean; expanded: boolean; panel: boolean; identity: SessionIdentity | null; asleep: SleepingSession | null; actions: Actions; deskActions: Actions; room: RoomActions }) {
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
    <LeftSessionStrip title={title} kind={row?.agent_kind ?? job?.agent_kind ?? null} expanded={expanded} panel={panel} actions={actions} />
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
