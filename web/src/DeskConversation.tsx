// The room's centre: a bot's one lasting conversation (contract B1; drawings 01 to 08). Its messages and its box are
// `DeskTalk`'s, as a thread's are; what is the centre's own is the threads started from its messages, each a line under
// the one it started from (`ThreadLines`), and a bot never talked to, which offers first tasks in its place.

import { useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { LinkOpenContext, type LinkOpener } from "./linkOpen";
import type { Actions } from "./actions";
import { AnswerFolders } from "./components/desk/file-path-chip";
import { DeskAgentBar } from "./components/desk/desk-composer";
import { DeskEmpty, GoneThreads, type MessageLines } from "./components/desk/desk-chat";
import type { MentionInputHandle } from "./components/desk/mention-input";
import { ResultHead } from "./components/desk/result-head";
import { ThreadLines, type ThreadLineActions } from "./components/desk/thread-lines";
import { DeskFindBar } from "./Overlays";
import { botBox, EMPTY_BOX, startBox, threadBox, unsentDraft, type ThreadStart } from "./deskBoxes";
import { canCallBots } from "./botTalk";
import { calledThread, roomThreads, type RoomThreads } from "./calledAnswers";
import { quoteOf } from "./deskQuote";
import { calledDeviceBots, calledLines, calledPost } from "./components/desk/called-answer";
import type { PostAction, QuotedPost } from "./components/desk/post-menu";
import { deskChosenAgent, deskSendRefusal } from "./deskBox";
import { letGoTrays, useTrayStarts } from "./deskComposer";
import { examplePost, exampleProject } from "./deskExamples";
import { conversationRow, type StartedThreads } from "./talkLines";
import { DeskTalk, useTalkPage, type BoxLook, type TalkOpens } from "./DeskTalk";
import type { DeskItem, DeskJob, DeskMention } from "./desk";
import { useInterfaceTranslation } from "./i18n/client";
import { catalogWorkspaces, type DeskAgent, type DeskBot, type DeskThreadRow } from "./snapshot";
import { botThreads, HIDE_FACE } from "./deskBots";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { usePostMenu } from "./usePostMenu";
import { useStartedThreads } from "./useStartedThreads";
import { answeredIn } from "./answeredHere";
import { checkItem, checkQuote, checkThread, checkWords, type Check } from "./checks";
import { newestCards, replyCards } from "./autoCard";
import { AutomationForm } from "./AutomationForm";
import type { DraftValues } from "./automationDraft";
import { callAutomations } from "./automationCall";
import { ReplyAutomationCards, type DraftRegistration } from "./components/desk/auto-card";
import { AnsweredHereMessages } from "./components/desk/answered-here";
import { useChecksTray, type CheckAnswer, type CheckPresses } from "./components/desk/checks-tray";
import { MissionCheckCard } from "./components/desk/thread-mission";
import { talkMore, useTalkBots } from "./components/desk/bot-talk";
import { AutomationDialog, botAutomations, useRemoveConfirm } from "./components/desk/glance-automations";
import { draftAddCall } from "./automationDraft";
import { callDeskThreads } from "./deskThreadCall";
import type { AutomationOrigin } from "./snapshot";
import { useAutomationPresses } from "./useAutomationPresses";
import { useThreadPresses } from "./useThreadPresses";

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

export function DeskConversation({ bot, botId, look, actions, room }: { bot: DeskBot | null; botId: string; look: BoxLook; actions: Actions; room: ConversationOpens }) {
  const { t } = useInterfaceTranslation();
  const desk = useShellStore((s) => s.desk);
  const usage = useShellStore((s) => s.usage);
  const face = bot ?? HIDE_FACE;
  const conversation = useShellStore((s) => conversationRow(s.deskThreads, botId)?.number ?? null);
  const unreadable = useShellStore((s) => s.deskThreads?.unreadable ?? false);
  const talk = useTalkPage(conversation, undefined, actions, "room");
  // A web address pressed in the conversation opens where `tabFor` puts the room's presses: in 파일, a thread in 스레드 kept.
  const roomLinks = useContext(LinkOpenContext);
  const links = useMemo<LinkOpener | null>(() => (roomLinks ? { ...roomLinks, open: (url, modifier) => actions.openClickedLink(url, modifier, undefined, "room") } : null), [roomLinks, actions]);
  const page = talk.read.page;
  const { started, titles } = useStartedThreads(botId, conversation, page);
  const box = useRef<MentionInputHandle>(null);
  const onStart = useCallback((item: number) => {
    if (conversation !== null) actions.openDeskStart({ conversation, item });
  }, [actions, conversation]);
  const roomPosts = usePostMenu(botBox(botId), face.name, actions, onStart);
  const automationCards = useAutomationCards(botId, conversation, page?.items ?? NO_ITEMS, actions);
  const checks = useChecks(botId, conversation, page?.items.at(-1)?.id ?? null, actions, room);
  const items = page?.items ?? NO_ITEMS;
  const newer = page?.newer ?? false;
  const threads = useMemo(() => roomThreads(started, items, newer), [started, items, newer]);
  // Talk with a called bot goes on in its thread, so a press on its answer goes there: the room's box always speaks to the room's bot.
  const posts = useMemo(() => ({
    ...roomPosts,
    onPost: (post: QuotedPost, action: PostAction) => {
      const called = action === "copy" ? null : calledPost(threads, items, post.item);
      if (!called) return roomPosts.onPost(post, action);
      if (action === "quote" && called.reply !== null) useUiStore.getState().setDeskBox(threadBox(called.thread), { quote: quoteOf(called.reply, post.who, post.at_ms, post.text, post.mentions) });
      actions.openDeskThread(called.thread, botId);
    },
  }), [roomPosts, threads, items, actions, botId]);
  const { lines, dialog } = useMessageLines({ botId, conversation, started, threads, titles, items, head: page?.head.item ?? null, more: page?.more ?? false, newer, actions, line: room.line, held: automationCards.under });

  // Before the first message the box picks what the conversation starts on: the bot's own choice.
  const selection = bot?.selection ?? desk?.selection ?? NO_SELECTION;
  const sends = unreadable ? null : (deskChosenAgent(selection, desk?.agents ?? NO_AGENTS) ?? null);
  const bar = desk ? <DeskAgentBar agents={desk.agents} onLoadModels={(agent, profile) => actions.deskModels(agent, profile, botId)} selection={selection} usage={usage} pickFirst={sends === null} onAgent={(id, profile) => actions.deskSelect(id, null, null, botId, profile)} onModel={(model) => actions.deskSelect(null, model, null, botId)} onEffort={(effort) => actions.deskSelect(null, null, effort, botId)} /> : null;
  // Which first tasks a bot never talked to offers: about a project once Hide lists one (`deskExamples.ts`).
  const hasProject = useShellStore((s) => catalogWorkspaces(s.rest).length > 0);
  const findPlace = useMemo(() => ({ bot: conversation === null ? { room: botId } : { thread: conversation } }), [botId, conversation]);
  const calls = useShellStore((s) => canCallBots(s.desk, botId));
  const to = t(calls ? "desk.talk.toOrCall" : "desk.talk.to", { name: face.name });
  return (
    <LinkOpenContext.Provider value={links}>
    <AnswerFolders.Provider value={talk.folders}>
      <GoneThreads.Provider value={talk.gone}>
        <DeskTalk
          target={{ kind: "conversation", bot: botId, thread: conversation }}
          side="centre"
          talk={talk}
          bot={botId}
          face={face}
          look={look}
          words={{ label: t("desk.composer.labelOf", { name: face.name }), to }}
          sends={sends}
          head={<DeskFindBar actions={actions} place={findPlace} />}
          empty={(send) => <DeskEmpty bot={face} project={hasProject} onExample={(words) => send(examplePost(words, exampleProject(useShellStore.getState().rest, bot)))} />}
          lines={lines}
          foot={checks.answered}
          main
          checks={checks.tray}
          asked={checks.own}
          posts={posts}
          box={box}
          actions={actions}
          room={room}
          bar={bar}
        />
        {dialog}
        {automationCards.dialog}
      </GoneThreads.Provider>
    </AnswerFolders.Provider>
    </LinkOpenContext.Provider>
  );
}

/**
 * What stands around the conversation's messages: over a message that tells threads' results their names, and under each the
 * lines of the threads started from it and its new thread not sent yet. A line of a
 * message the window does not hold yet, the answer still being written, stands under that answer.
 */
function useMessageLines({ botId, conversation, started, threads, titles, items, head, more, newer, actions, line, held: heldCards }: { botId: string; conversation: number | null; started: StartedThreads; threads: RoomThreads; titles: ReadonlyMap<number, string>; items: readonly DeskItem[]; head: number | null; more: boolean; newer: boolean; actions: Actions; line: ConversationOpens["line"]; held: (item: DeskItem) => ReactNode }): { lines: MessageLines; dialog: ReactNode } {
  const open = useUiStore((s) => s.deskRoom.thread);
  const start = useUiStore((s) => s.deskRoom.start);
  const cards = useShellStore((s) => s.deskJobs?.jobs ?? NO_JOBS);
  const jobs = useMemo(() => Object.fromEntries(cards.map((job) => [job.id, job])), [cards]);
  // Which messages have a new thread written and not sent, as one string, so a key in its box redraws its line alone.
  const written = useUiStore((s) => (conversation === null ? "" : Object.entries(s.deskBoxes).flatMap(([key, box]) => (key.startsWith(`start:${conversation}:`) && (unsentDraft(box).text.trim() !== "" || box.kept.length > 0) ? [key.slice(key.lastIndexOf(":") + 1)] : [])).join(" ")));
  const attached = useTrayStarts(conversation);
  const drafts = useMemo(() => new Set(`${written} ${attached}`.split(" ").filter(Boolean).map(Number)), [written, attached]);
  const arrived = useArrivals(conversation, started, items, head);

  const presses = useThreadPresses(actions, (thread) => [...started.values()].flat().find((one) => one.number === thread) ?? null);
  const { onCancel, onRetry, onMenu, failure } = presses;
  const lineActions = useMemo<ThreadLineActions>(() => ({ ...line, onOpen: (thread) => actions.openDeskThread(thread, botId), onCancel, onRetry, onMenu }), [line, actions, botId, onCancel, onRetry, onMenu]);

  const bots = useTalkBots(useMemo(() => ({ device_bots: [...calledDeviceBots(started)] }), [started]));
  const lines = useMemo<MessageLines>(() => {
    const linesOf = (rows: readonly DeskThreadRow[], draft: ThreadStart | null) => (
      <ThreadLines
        rows={rows} draft={draft} open={open} openDraft={draft !== null && start !== null && start.item === draft.item && start.conversation === conversation} arrived={arrived} jobs={jobs} failure={failure} actions={lineActions}
        onDraft={(one) => actions.openDeskStart(one)} onClearDraft={(one) => clearStart(one, actions)}
      />
    );
    const called = calledLines({ threads, items, head: more ? null : head, jobs, names: (_, bot) => bots.find((one) => one.id === bot)?.name ?? "", size: "desktop", line: (row) => linesOf([row], null) });
    const draw = (item: number) => {
      const rows = threads.under.get(item) ?? [];
      const draft = conversation !== null && drafts.has(item) ? { conversation, item } : null;
      const message = items.find((one) => one.id === item);
      const held = message ? heldCards(message) : null;
      const answered = called.under(item);
      if (rows.length === 0 && draft === null && answered === null) return held;
      return <>{held}{answered}{rows.length > 0 || draft !== null ? linesOf(rows, draft) : null}</>;
    };
    const last = items.at(-1)?.id ?? head;
    const coming = newer || last === null ? [] : [...threads.under.keys()].filter((item) => item > last && !items.some((one) => one.id === item)).sort((a, b) => a - b);
    const over = (item: number) => {
      const message = items.find((one) => one.id === item);
      if (calledThread(message) !== null) return called.over(item);
      const told = message?.kind === "reply" ? (message.automation_threads ?? []) : [];
      return told.length > 0 ? <ResultHead threads={told} titles={titles} onOpen={lineActions.onOpen} /> : null;
    };
    return { over, under: draw, after: called.after, tail: coming.length > 0 ? coming.map((item) => <div key={item}>{draw(item)}</div>) : null, bots: calledDeviceBots(started) };
  }, [started, threads, bots, titles, drafts, conversation, open, start, arrived, jobs, failure, lineActions, actions, items, head, more, newer, heldCards]);
  return { lines, dialog: presses.dialog };
}

/**
 * A bot's automations in its conversation (round-3, decision 13, 26; 정한 것 1, 3, 19): the cards under the reply that made or
 * named them, a draft until it is registered, an older card folded under a newer one. A draft's `고치기` opens the new automation's window over the bot,
 * filled with its lines, whose make registers it.
 */
function useAutomationCards(botId: string, conversation: number | null, items: readonly DeskItem[], actions: Actions): { under: (item: DeskItem) => ReactNode; dialog: ReactNode } {
  const section = useShellStore((s) => s.automations);
  const zone = section?.zone;
  const automations = useMemo(() => botAutomations(section?.items, botId), [section?.items, botId]);
  // 삭제 on a card under a reply asks first, as it does in the 자동화 tab.
  const confirm = useRemoveConfirm(automations, useAutomationPresses(actions, botId));
  const presses = confirm.presses;
  const newest = useMemo(() => (conversation === null ? new Map<string, number>() : newestCards(items, automations, conversation)), [items, automations, conversation]);
  const [drafting, setDrafting] = useState<{ values: DraftValues; origin: AutomationOrigin } | null>(null);
  const under = useCallback((item: DeskItem) => {
    if (conversation === null || item.kind !== "reply") return null;
    const cards = replyCards(item, automations, conversation, newest);
    return <ReplyAutomationCards cards={cards} zone={zone} presses={presses} onRegister={(draft, registration) => registerDraft(registration, { thread: conversation, item: item.id, draft })} onEditDraft={(draft, values) => setDrafting({ values, origin: { thread: conversation, item: item.id, draft } })} />;
  }, [automations, conversation, zone, presses, newest]);
  const draftDialog = (
    <AutomationDialog open={drafting !== null && section !== null} onClose={() => setDrafting(null)}>
      {drafting && section ? <AutomationForm key={`${drafting.origin.item}:${drafting.origin.draft}`} section={section} automation={null} dialog={{ bot: botId, close: () => setDrafting(null), draft: drafting, task: true }} actions={actions} /> : null}
    </AutomationDialog>
  );
  return { under, dialog: <>{confirm.dialog}{draftDialog}</> };
}

const NO_CHECKS: readonly Check[] = [];

/**
 * `확인할 것` over the main box: what the core lists as waiting on the operator, answered from here wherever it was asked
 * (`useChecksTray`), and the answers written here that went to another thread, which stand at the conversation's foot until it
 * goes on. `own` is the conversation's own question cards standing over the box, null while nothing waits.
 */
function useChecks(botId: string, conversation: number | null, last: number | null, actions: Actions, room: ConversationOpens): { tray: ReactNode; answered: ReactNode; own: ReadonlySet<number> } {
  const { t, i18n } = useInterfaceTranslation();
  const checks = useShellStore((s) => botThreads(s.deskThreads, botId)?.checks ?? NO_CHECKS);
  const folded = useShellStore((s) => s.desk?.lane.bot_sides?.[botId]?.checks_folded ?? false);
  const agents = useShellStore((s) => s.desk?.agents ?? NO_AGENTS);
  const key = botBox(botId);
  const answering = useUiStore((state) => state.deskBoxes[key]?.quote?.asks ?? null);
  const sent = useUiStore((state) => state.answeredHere);
  const answered = useMemo(() => answeredIn(sent, key, last), [sent, key, last]);
  const own = useMemo(() => new Set(checks.flatMap((check) => (check.thread === conversation && check.what.kind === "question" && check.what.item !== undefined ? [check.what.item] : []))), [checks, conversation]);
  const taken = (answer: { ok: true } | { ok: false; code: string }): CheckAnswer => (answer.ok ? { ok: true } : { ok: false, why: deskSendRefusal(answer.code, null, t) });
  const presses: CheckPresses = {
    onAnswer: async (check, choice) => taken(await answerCheck(check, choice)),
    onWrite: (check) => useUiStore.getState().setDeskBox(key, { quote: checkQuote(check, conversation, checkWords(check, t, i18n.language).line) }),
    onOpen: (check) => {
      if (check.what.kind === "automation_stopped" && checkThread(check) === null) return actions.openAutomation(check.what.id, null, "bot");
      const thread = checkThread(check);
      const item = checkItem(check);
      if (thread !== null) actions.openDeskThread(thread, botId, item === null ? {} : { item, exact: true });
    },
    onSession: (pane) => room.pane(pane, { answer: true }),
    onMission: room.mission,
    onRetry: async (check) => {
      if (check.thread === undefined) throw new Error(`check ${check.id} has no thread to go on`);
      return taken(await callDeskThreads({ retry: { thread: check.thread, since: check.since_unix_ms } }));
    },
    onContinue: async (check, agent) => {
      if (check.thread === undefined) throw new Error(`check ${check.id} has no thread to go on`);
      return taken(await callDeskThreads({ send: { thread: check.thread, text: "", mentions: [], intent: `limit:${check.since_unix_ms}:${agent}`, continue_with: agent } }));
    },
    onResume: (id) => actions.automation("resume", id),
    onMore: async (thread) => taken(await talkMore(thread)),
    onFold: (ids, status) => {
      if (status === "dismissed" && answering !== null && ids.includes(answering)) useUiStore.getState().setDeskBox(key, { quote: null });
      actions.deskAskFold(ids, status);
    },
  };
  const tray = useChecksTray({
    checks, conversation, folded, onToggle: () => actions.deskChecksFold(botId, !folded), answering, agents, presses,
    missionCard: (mission, thread, line) => <MissionCheckCard id={mission} thread={thread} actions={room.parts} line={line} />,
  });
  return {
    own,
    tray,
    answered: answered.length > 0 ? <AnsweredHereMessages answered={answered} onThread={(thread) => actions.openDeskThread(thread, botId)} /> : null,
  };
}

/** `choice` of check `check` sent to the thread that asks, as its own card's choice is, but said here, so what it leads to is told here. */
function answerCheck(check: Check, choice: string) {
  if (check.thread === undefined || check.what.kind !== "question") throw new Error(`check ${check.id} takes no choice`);
  const { item } = check.what;
  return callDeskThreads({ send: { thread: check.thread, text: choice, mentions: [], from_conversation: true, ...(item !== undefined ? { ask: item, way: "choice" as const } : {}) } });
}

/** A draft card registered (round-3 카드): one `add` naming the card, which a second press answers with the same automation. */
async function registerDraft(registration: DraftRegistration, origin: AutomationOrigin): Promise<boolean> {
  const answer = await callAutomations(draftAddCall(registration, origin));
  if (!answer.ok) useShellStore.getState().noteDiagnostic(`automation draft register: ${answer.code}`);
  return answer.ok;
}

/** `지우기` on a new thread not sent yet: its words, quote and files go, and its side closes if it stands open. */
function clearStart(start: ThreadStart, actions: Actions): void {
  const key = startBox(start);
  const { deskRoom, setDeskBox } = useUiStore.getState();
  setDeskBox(key, EMPTY_BOX);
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
