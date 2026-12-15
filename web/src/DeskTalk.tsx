// One conversation with a bot and its box, the same in the room's centre (the bot's lasting conversation, contract B1) and
// at its right (a thread, or a new one not sent yet, B6): its messages drawn by `DeskChat` from the page read with
// `desk_thread_call`, the answer being written live through `desk_live.threads`, what waits for its turn, and the box
// under it, folded to one line while the cursor is in the room's other box (B21). The room (`DeskScreen.tsx`) says which
// conversation stands where; the core decides every state.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ComponentProps, type ReactNode, type RefObject } from "react";
import type { Actions } from "./actions";
import { threadFolders, threadFoldersKey } from "./answerPaths";
import { agentProductName, agentSignIn } from "./agentAdapters";
import { signInStart } from "./agentProfiles";
import { AuthorFace, AuthorName, authorKey } from "./components/desk/post-author";
import { QuoteBand, type DeskPostMenu } from "./components/desk/post-menu";
import { useComposerMenus } from "./components/desk/composer-menus";
import { contextPercent, CONTEXT_WARN_PERCENT } from "./components/desk/context-meter";
import { DeskChat, DeskUserMessage, type DeskChatActions, type DeskNoticeAction, type MessageLines } from "./components/desk/desk-chat";
import { DeskAgentBar, DeskComposer, type FoldedBox } from "./components/desk/desk-composer";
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
import { AgentItemLabel } from "./components/agent-picker";
import { JOINED_ROOM, ThreadMessage, useMessageHover } from "./components/conversation/thread-message";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { threadTurnLine, type DeskItem, type DeskJob, type DeskMention, type DeskOutput, type DeskQueuedMessage, type DeskRecord } from "./desk";
import { deskBoxSends } from "./deskBox";
import { EMPTY_BOX, type DeskDraft } from "./deskBoxes";
import type { HIDE_FACE } from "./deskBots";
import { pickCommand, pickMention, useComposerTray, useTrayNames, type ComposerTray } from "./deskComposer";
import { namedText } from "./deskQuote";
import { findsIn, takeKeyboard, takeSeek, unfoldBox, type TalkSide } from "./deskRoom";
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
export function useTalkPage(thread: number | null, older: readonly DeskThreadRow[] = NO_OLDER, actions: Actions) {
  const section = useShellStore((s) => s.deskThreads);
  const listed = useMemo(() => (thread === null ? null : threadRow(thread, section, older)), [thread, section, older]);
  const read = useDeskThreadPage(thread, listed?.rev ?? null, section?.sweep_rev ?? null);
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
    actions.deskOpen({ kind: "output", ...madeView(one) });
  }, [actions, outputs]);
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

type DraftComposerProps = Omit<ComponentProps<typeof DeskComposer>, "value" | "draft" | "inputRef" | "textRef" | "focused" | "menu" | "menuOpen" | "menuEmpty" | "menuIds" | "onMenuOpenChange" | "onChange" | "onCaret" | "onKeyDown" | "onSend" | "onSendApart" | "onRecall" | "folded"> & {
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
  inputRef: RefObject<MentionInputHandle | null>;
  /**
   * The box has no agent to send to (`deskChosenAgent`): the line under it says to pick one before anything is
   * sent, as the phone's box does, and its agent menu stands out (operator 2026-12-07, mission-135).
   */
  pickFirst?: boolean;
  /** The box is folded: whose it is and where its words would go (contract B21). */
  folded: Pick<FoldedBox, "lead" | "words" | "label" | "onUnfold"> | null;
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
function DraftComposer({ boxKey, typing, actions, agent, opening, face, inputRef, pickFirst = false, notice, hint, tray, folded, takes, onTaken, onSend, onSendApart, children, ...composer }: DraftComposerProps) {
  const { t } = useInterfaceTranslation();
  const held = useUiStore((s) => s.deskBoxes[boxKey] ?? EMPTY_BOX);
  const draft = held.draft;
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
    if (!takes || folded) return;
    inputRef.current?.focus(at.current);
    if (inputRef.current?.focused()) onTaken();
  }, [takes, folded === null, layers]);
  const mentions = useShellStore((s) => s.deskMentions);
  const commandSection = useShellStore((s) => s.deskCommands);
  // Written in, the box opens the agent its next message goes to (mission-132), `준비 중` until it opened.
  const typed = useDeskTyping(typing, draft.text, actions.deskTyping, !folded);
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
    onCommand: (where, command) => writeDraft(pickCommand(draft, where, command)),
    onMention: (where, mention) => writeDraft(pickMention(draft, where, mention)),
  });
  const files = useTrayNames(boxKey);
  const count = (files === "" ? 0 : files.split("\n").length) + held.kept.length;
  const words = namedText(draft.text, draft.mentions).replace(/\s+/gu, " ").trim();
  const line = folded ? { ...folded, words: words || (count > 0 ? t("desk.list.files", { count }) : folded.words), written: words !== "" || count > 0 } : null;
  return (
    <DeskComposer
      {...composer}
      folded={line}
      value={draft.text}
      draft={draft}
      inputRef={inputRef}
      tray={tray}
      notice={line ? null : notice}
      hint={line ? null : hint ?? (pickFirst ? t("desk.composer.pickAgent") : null)}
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

/** How a conversation's box stands: the only one on screen, one of two unfolded or folded, or covered with its side and not drawn. */
export type BoxLook = "only" | "open" | "folded" | "covered";

/** The words a box is named by: where its words go, the line of it once folded, and what it reads while empty beside another box. */
export type BoxWords = { label: string; to: string; lead: ReactNode; folded: string };

/**
 * A conversation and its box. `head` stands over it; `top` leads its messages (a thread's quote of the message it started
 * from), `empty` fills a bot never talked to, `lines` stand under its messages. `posts` is its messages' menu.
 */
export function DeskTalk({ target, side, talk, bot, face, look, words, sends, head, top = null, empty, lines, posts, replies = false, box, actions, room, bar, onSent }: {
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
  // A card past what the page and the snapshot carry is not drawn; its line goes with it.
  const shown = useMemo(() => items.filter((item) => item.kind !== "job" || cards[item.job_id] !== undefined), [items, cards]);
  const asks = items.some((item) => item.kind === "approval" && item.state === "waiting");
  // What ↑ calls back into the box: the operator's messages the page holds.
  const sentWords = useMemo(() => threadSent(page, items), [page, items]);
  const liveAnswer = useMemo(() => (live ? { text: live.text, lines: live.lines, cut: live.lines_cut, compactions: live.compactions, mentions: live.mentions, missions: live.missions, automations: live.automations } : null), [live]);
  // The working line stands from the send to the turn's end, while a seat starts too, and goes while a card waits (feedback
  // 1 c3); waiting, it counts from the oldest message that waits, a reply's or a first one's (mission-132).
  const waitingSince = page?.queued[0]?.at_ms ?? (page && row?.replies === 0 ? page.head.at_unix_ms : null);
  const turnLine = useMemo(() => (row ? threadTurnLine(live, row, asks, waitingSince) : null), [asks, live, row, waitingSince]);
  // The agent opens ahead of the message being written (mission-132).
  const preparing = useShellStore((s) => (thread !== null && (s.deskLive?.opening?.threads.includes(thread) ?? false)) || (target.kind !== "thread" && (s.deskLive?.opening?.bots.includes(target.bot) ?? false)));
  const started = page?.agent ?? row?.agent ?? null;
  const agent = row ? (desk?.agents.find((one) => one.id === started) ?? null) : sends;
  // The bot its replies are written as, and the agent a message that names none ran on.
  const writer = useMemo(() => ({ face, name: face.name || t("desk.name"), agent: started }), [face, started, t]);
  // An approval card says only Hide answers it while an outside connection can read this bot's threads (PRD external-connections B13).
  const outside = useShellStore((s) => outsideReaches(s.access, bot));
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useConversationFoot(scroller, centre ? `desk:talk:${bot}` : `desk:thread:${thread ?? "start"}`, true);
  useThreadEdges(scroller, stick, items, page?.more, page?.newer, read.earlier, read.later);
  const jobs = useMemo(() => sessions.flatMap((one) => (one.card ? [one.card] : [])), [sessions]);
  useReadShownCards(scroller, jobs, actions.deskJobRead);

  const key = targetBox(target);
  const set = useUiStore.getState().setDeskBox;
  const tray = useComposerTray(key);
  const unfold = useCallback(() => useUiStore.getState().setDeskRoom((now) => unfoldBox(now, side)), [side]);
  // Files dropped on the column of a folded box go to that box, which unfolds and takes the cursor (contract, Q-27).
  const dropTray = useMemo<ComposerTray>(() => ({ ...tray, add: (files) => { tray.add(files); if (look === "folded") unfold(); } }), [tray, look, unfold]);
  const send = useTalkSend({ target, tray, agent: agent?.label ?? null, onSent: (way) => { if (!way.apart) stick.current = true; onSent?.(); } });
  const blocked = row?.blocked ?? null;
  // The agent picked to go on with while nothing was there to send: the next message goes with it, unless its own came back first.
  const picked = useUiStore((s) => s.deskBoxes[key]?.next ?? null);
  const next = blocked !== null && CONTINUES.has(blocked) ? picked : null;
  // A box held up with no agent to go on with; with one it writes and sends as any other.
  const stuck = blocked !== null && next === null;
  useEffect(() => {
    if (picked !== null && row && !row.blocked) set(key, { next: null });
  }, [picked, row, key, set]);
  const sendExample = (words: DeskDraft) => {
    if (deskBoxSends(sends)) return send.send(words);
    set(key, { draft: words });
    unfold();
  };
  const quote = useUiStore((s) => s.deskBoxes[key]?.quote ?? null);
  // A quote picked gives the box the keyboard; one it held when it came back does not.
  const quoted = useRef(quote);
  useEffect(() => {
    if (quote && quoted.current !== quote) unfold();
    quoted.current = quote;
  }, [quote, unfold]);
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
      case "retry": {
        // 다시 시도 sends the operator's last message before it again, with its files (B34): the newest they wrote here, or
        // the first one, which the page keeps as its head rather than among the items. One that went straight into a
        // thread of its own is not this conversation's to send.
        const at = items.findIndex((item) => item.id === notice.id);
        const last = items.slice(0, at < 0 ? undefined : at).reverse().find((item) => item.kind === "user" && item.author?.kind !== "automation" && !ownThread(page.threads, item));
        if (last?.kind === "user") return send.again(last);
        return send.again({ id: page.head.item, text: page.head.text, mentions: page.head.mentions });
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
    onApproval: (id, option, text) => { if (thread !== null) actions.deskApproval(thread, id, option, text); },
    onAsk: send.answer,
    onNoticeAction,
    onCopy: (text, what) => actions.copyText(text, what),
    onMention: room.mention,
    // A letter's other side opens at the left, as every session the conversation names.
    onHanded: (paneId) => room.pane(paneId),
    onFile: (file, external) => actions.openFileLink(file, external),
  };
  const queued = page?.queued ?? NO_QUEUED;
  const paused = page?.queued_paused ?? false;
  const held = page?.queued_held ?? false;
  const cleared = page?.queued_cleared ?? null;
  // Waiting messages stand where they will go, dimmed (frame ④); a line ■ stopped or a refusal holds keeps the line's own controls.
  const quietLine = !paused && !held;
  const answering = live !== null;
  // A conversation the core cannot read until it is restored says so where a send would, and keeps the words (core, desk_conversation_unreadable).
  const unreadable = page === null && read.code === "desk_conversation_unreadable";
  const nextLabel = next === null ? null : (desk?.agents.find((one) => one.id === next)?.label ?? agentProductName(next) ?? next);
  // A refused send says why first, then the agent the next message goes with, then what holds the box up.
  const hint = nextLabel === null ? null : t("desk.talk.continuesNext", { agent: withParticle(nextLabel, "toward", i18n.language) });
  const lineNotice = unreadable ? t("desk.send.desk_conversation_unreadable") : send.notice ?? (blocked && !hint ? t(`desk.talk.blocked.${blocked}`, { agent: agent?.label ?? agentProductName(started) ?? "" }) : null);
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
    question, folds: page?.question_folds ?? false, held: page?.held_question ?? null, head: trayHead, items, more: page?.more ?? false, earlier: read.earlier, reach, work,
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
  const pageHeld = page !== null;
  useEffect(() => {
    if (seek === null || !pageHeld) return;
    stick.current = false;
    goItem(seek.item, seek.exact ?? false);
    useUiStore.getState().setDeskRoom((now) => takeSeek(now, seek));
  }, [seek, pageHeld]);
  // A bot's lasting conversation holds its first message only once no earlier page remains; a thread always heads with its own.
  // One whose older posts were moved into it (the core's `rooms.rs`) starts with no words of its own.
  const first = page && (!centre || !page.more) && !page.head.is_start && page.head.author?.kind !== "bot" && (page.head.text !== "" || page.head.attachments.length > 0)
    ? { item: page.head.item, text: page.head.text, mentions: page.head.mentions, attachments: page.head.attachments, at_ms: page.head.at_unix_ms, replies: replies ? (row?.replies ?? 0) : 0, author: page.head.author ?? row?.opener }
    : null;
  const paired = look === "open" || look === "folded";
  const placeholder = stuck ? t("desk.talk.blockedWrite") : question?.ask.kind === "session" ? t("desk.panel.replyAsk")
    : !paired || stuck ? words.to
      : answering || turnLine ? t("desk.talk.whileWorking")
        : t(target.kind === "thread" ? "desk.talk.goOn" : "desk.talk.easy");
  return (
    // A file dropped anywhere on the conversation attaches to its box.
    <FileDropZone tray={look === "covered" ? null : dropTray} className="flex min-h-0 min-w-0 flex-1 flex-col" {...(centre ? { "data-desk-chat-drop": "true", "data-desk-find-scope": "room", "data-desk-conversation": thread ?? "none" } : { "data-desk-thread-drop": String(thread ?? "start") })}>
      {head}
      <div ref={scroller} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto" {...(centre ? { "data-desk-chat-scroll": "true" } : { "data-desk-thread-scroll": "true" })}>
        {top}
        {page === null ? (thread === null ? empty?.(sendExample) : <p className="m-auto px-md text-caption text-muted-foreground" data-desk-talk-unread={read.code ?? read.state}>{t(unreadable ? "desk.send.desk_conversation_unreadable" : read.state === "failed" ? "desk.panel.readFailed" : "desk.panel.reading")}</p>) : (
          <>
            <DeskChat
              items={shown}
              first={first}
              bot={writer}
              days={centre}
              lines={lines}
              earlier={page.more ? <Button variant="text" size="inline" className="text-caption text-muted-foreground" data-desk-thread-earlier="true" onClick={read.earlier}>{t(centre ? "desk.talk.earlier" : "desk.panel.earlier")}</Button> : null}
              jobs={cards} agents={desk?.agents ?? NO_AGENTS} queued={queued} held={held} live={liveAnswer} working={turnLine} posts={posts} found={hitHeld ? hit : null} goTo={trayLines.goTo} onGoEnd={trayLines.onGoEnd} outsideReaches={outside} {...chatActions} missionAnswer={mission.missionAnswer}
            />
            {quietLine && queued.length > 0 ? (
              <ol className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col" data-desk-thread-queue={queued.length}>
                {queued.map((one, index) => (
                  <li key={one.id}>
                    <ThreadMessage face={<AuthorFace author={one.author} bot={face} />} name={<AuthorName author={one.author} />} at={null} grouped={index > 0 && authorKey(queued[index - 1]!.author) === authorKey(one.author)} ends={index === queued.length - 1} room={JOINED_ROOM} lit={queueHover.lit(0)} onHover={(on) => queueHover.hover(0, on)} data-desk-message={authorKey(one.author)}>
                      <DeskUserMessage text={one.text} mentions={one.mentions} attachments={one.attachments ?? []} queued={{ onCancel: () => actions.deskQueue(thread!, "remove", one.id) }} onMention={chatActions.onMention} />
                    </ThreadMessage>
                  </li>
                ))}
              </ol>
            ) : null}
            {mission.foot}
          </>
        )}
      </div>
      {look === "covered" ? null : (
      <div className="mx-auto flex w-full max-w-(--size-editor-measure) shrink-0 flex-col gap-xs px-lg pb-md pt-xs">
        {/* `모두 지우기` ends the pause, so the undo stands here on its own once the line is quiet again (desk-queue D-09). */}
        {thread !== null && (!quietLine || cleared) ? (
          <QueueGroup
            state={paused ? "paused" : held ? "held" : "waiting"}
            lines={quietLine ? [] : queued.map((one) => ({ id: one.id, text: one.text, files: (one.attachments ?? []).map((file) => file.name), sending: one.once }))}
            cleared={cleared}
            sendable={!answering && deskBoxSends(agent)}
            onAction={(action, id) => actions.deskQueue(thread, action, id)}
          />
        ) : null}
        {quote && look !== "folded" ? <QuoteBand quote={quote} onRemove={() => set(key, { quote: null })} /> : null}
        <div className="flex min-w-0 flex-col">
          {/* The one tray a session's conversation has too (`ThreadView`), with what the thread still runs. */}
          {mission.ask}
          <ThreadAsks asks={trayLines.asks} onGo={trayLines.onGo} onSet={actions.deskAskFold} lit={trayLines.lit} gone={trayLines.gone} views={views} running={trayLines.running} />
          <div className="relative min-w-0">
            <DraftComposer
              boxKey={key}
              typing={thread !== null ? { thread } : { bot }}
              actions={actions}
              agent={agent}
              opening={row?.state === "thinking"}
              face={face}
              inputRef={box}
              pickFirst={target.kind !== "thread" && !row && sends === null}
              label={words.label}
              placeholder={placeholder}
              to={look === "open" && !stuck ? words.to : null}
              folded={look === "folded" && !stuck ? { lead: words.lead, words: words.folded, label: words.to, onUnfold: unfold } : null}
              takes={takes}
              onTaken={onTaken}
              tray={tray}
              kept={send.kept}
              sent={sentWords}
              notice={lineNotice}
              hint={hint}
              context={contextShown(live?.context ?? page?.context ?? null, centre)}
              answering={answering}
              preparing={preparing && !answering}
              // A blocked box still takes words, which wait and go once by whichever way the operator takes (contract, Q-5).
              held={send.sending || (!row && !deskBoxSends(sends))}
              waits={stuck ? t("desk.talk.sendWaits") : null}
              onSend={(draft) => send.send(draft, next === null ? {} : { agent: next })}
              onSendApart={centre ? (draft) => send.send(draft, { apart: true }) : undefined}
              onStop={thread === null ? undefined : () => actions.deskStop(thread)}
              escapeStops={!asks}
            >
              {blocked ? (
                <span className="mr-auto flex min-w-0 flex-wrap items-center gap-md">
                  <BlockedFix blocked={blocked} agent={started} profile={page?.profile ?? null} actions={actions} />
                  {CONTINUES.has(blocked) ? <ContinueWith agents={desk?.agents ?? NO_AGENTS} current={started} onPick={(id) => { send.goOn(id, queued.length > 0); unfold(); }} /> : null}
                </span>
              ) : !row ? bar : agent && desk && thread !== null ? (
                <DeskAgentBar fixed fixedHint={centre ? t("desk.talk.agentFixed") : undefined} agents={desk.agents} selection={{ agent: agent.id, model: page?.model ?? null, effort: page?.effort ?? null, profile: page?.profile ?? null }} choice={page?.choice} usage={usage} onAgent={(_, profile) => actions.deskThreadSelect(thread, null, null, profile)} onModel={(model) => actions.deskThreadSelect(thread, model, null)} onEffort={(effort) => actions.deskThreadSelect(thread, null, effort)} />
              ) : null}
            </DraftComposer>
          </div>
        </div>
      </div>
      )}
    </FileDropZone>
  );
}

/** Whether the operator's message `item` went straight into a thread of its own (⌘↵): the thread's first post is that message. */
function ownThread(threads: readonly DeskThreadRow[] | undefined, item: Extract<DeskItem, { kind: "user" }>): boolean {
  return (threads ?? []).some((row) => row.origin?.item === item.id && row.origin.opened_by === "operator" && row.origin.asked_in === "conversation");
}

/**
 * How full the session's context is, as its box draws it: always for a thread; for a bot's lasting conversation, which
 * never starts over, only from the share its agent is near to shortening it at (contract, Q-8).
 */
function contextShown<U extends Parameters<typeof contextPercent>[0]>(usage: U | null, lasting: boolean): U | null {
  return usage && lasting && contextPercent(usage) < CONTEXT_WARN_PERCENT ? null : usage;
}

/**
 * The fix for what holds a box up, first in its row (contract, Q-5 widened: never a dead end): signed out, `로그인` starts
 * the agent in a tab of this machine's project with the box's profile, as Settings' sign-in does, and the agent shows its
 * own sign-in, the waiting words going once it reports signed in; with no project to start it in, its sign-in command to
 * copy. Any other cause is Settings › Agents.
 */
function BlockedFix({ blocked, agent, profile, actions }: { blocked: DeskThreadBlocked; agent: DeskAgentId | null; profile: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const settings = <Button variant="text-link" size="inline" className="text-caption" data-desk-thread-agent-settings="true" onClick={() => actions.openSettings("agents")}>{t("desk.panel.blockedAction")}</Button>;
  if (blocked !== "signed_out" || agent === null) return settings;
  const rest = useShellStore.getState().rest;
  const device = localDeviceId(rest);
  const start = signInStart(startTargets(rest, useUiStore.getState().screen, t, true), device, agent);
  if (start) {
    return (
      <Button variant="text-link" size="inline" className="text-caption" data-desk-talk-sign-in={agent}
        onClick={() => actions.startAgent({ target: { checkoutPath: start.checkoutPath }, deviceId: device, provider: start.provider, ...(profile ? { profile } : {}), requestId: startRequestId() })}>
        {t("desk.talk.signIn")}
      </Button>
    );
  }
  const command = agentSignIn(agent);
  return command ? <FixCommand command={command} what={`${agent} sign-in command`} actions={actions} data-desk-talk-sign-in-command={agent} /> : settings;
}

/** Why a conversation's or a thread's agent cannot go on that another agent can take over from (contract, Q-5). */
const CONTINUES: ReadonlySet<string> = new Set(["signed_out", "agent_off", "not_installed"]);

/**
 * `다른 에이전트로 이어 가기` in a blocked conversation's or thread's box (contract, Q-5): the agents that can start now; a pick goes on with
 * that one, which reads the conversation so far, and sends what waited and the words in the box. Nothing is switched by
 * itself, and with no agent to pick it is not offered.
 */
function ContinueWith({ agents, current, onPick }: { agents: readonly DeskAgent[]; current: string | null; onPick: (agent: DeskAgent["id"]) => void }) {
  const { t } = useInterfaceTranslation();
  const ready = agents.filter((one) => one.id !== current && one.state === "ready" && one.signed_in !== false);
  if (ready.length === 0) return null;
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button variant="text-link" size="inline" className="min-w-0 truncate text-caption" data-desk-talk-continue="true">{t("desk.talk.continueWith")}</Button>
      </DropdownMenuTrigger>
      {/* The box takes the cursor for the words that go with the pick, not the menu's button. */}
      <DropdownMenuContent align="start" side="top" className="min-w-(--size-tab-preferred)" onCloseAutoFocus={(event) => event.preventDefault()}>
        {ready.map((one) => <DropdownMenuItem key={one.id} onSelect={() => onPick(one.id)} data-desk-talk-continue-with={one.id}><AgentItemLabel kind={one.id} label={one.label} profile={null} className="truncate" /></DropdownMenuItem>)}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
