// A bot's room on the phone (contract B1, B24, B25; drawing 14-1): its one lasting conversation, each thread started from a message
// a line under it (`ThreadLines`), opened at its newest and left where the operator read, and a box that goes on with it. Its
// head's pill opens the bot's threads (`BotThreadList`). A computer whose bots keep a list of posts still has it read here: each post a
// message with its thread's line under it, and a box whose message starts a thread, as that computer takes it.

import { useCallback, useEffect, useMemo, useRef, type ReactNode } from "react";
import { asksIn, canCallBots } from "../botTalk";
import { DeskChat, DeskEmpty, type DeskChatActions, type MessageLines } from "../components/desk/desk-chat";
import { NowButton } from "../components/desk/glance-now";
import { calledDeviceBots, calledLines, calledPost } from "../components/desk/called-answer";
import { useTalkBots } from "../components/desk/bot-talk";
import type { PostAction, QuotedPost } from "../components/desk/post-menu";
import { ResultHead } from "../components/desk/result-head";
import { calledThread, roomThreads } from "../calledAnswers";
import { quoteOf } from "../deskQuote";
import { ThreadLineReads, ThreadLines, type ThreadLineActions, type ThreadLineSource } from "../components/desk/thread-lines";
import type { RowPulls } from "../components/desk/thread-child-work";
import { Button } from "../components/ui/button";
import { boxStart, startBox } from "../deskBoxes";
import { nowParts } from "../deskNow";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { DeskThreadRow, SessionPull } from "../snapshot";
import { startedByItem, threadTitles } from "../talkLines";
import { EndScroller } from "../components/conversation/end-scroller";
import { BotBoxComposer, useBotBar } from "./BotBox";
import { BotFace } from "./BotFace";
import { BotTalk, useBotPage, useDimmed } from "./BotTalk";
import { ThreadLooksPage } from "./BotThread";
import { deskItemsOf, deskRowOf, postsOf } from "./botDesk";
import { usePhoneChecks } from "./botChecks";
import { usePhoneAutomationCards } from "./botAutomations";
import { boxKey, clearStart, pageItems, readOlderRows, sendBot, startTopic, type BotBox } from "./botThreads";
import { goBack, openPrPage } from "./connection";
import { TALK } from "./TalkRoom";
import { FindRow, rowHeadState, TalkHead, TopicRow } from "./TalkHead";
import { useFinding } from "./FindBar";
import { ConnectionLine } from "./OfflineText";
import { copyOnPhone } from "./parts";
import type { PhoneBot, PhoneThreadRow } from "./protocol";
import { readMoreRows, useRoomRows, type RoomRows } from "./roomRows";
import { useMissionWords } from "./rowMissions";
import { heldRow, openBotThreads, openStart, openThread, outOfReach, setBotDraft, usePhone } from "./store";

const NO_PULLS: readonly SessionPull[] = [];
const NO_JOBS: Readonly<Record<string, never>> = {};
const NO_ARRIVALS = new Set<number>();
const nothing = () => undefined;

/** Where the lines read what their rows do not carry: the phone's frames and its own drafts. */
const PHONE_LINES: ThreadLineSource = {
  size: "phone",
  useFacts: (thread) => ({
    live: usePhone((s) => s.botTurns[thread] ?? null),
    ask: usePhone((s) => s.bots?.asks?.find((one) => asksIn(one, thread)) ?? null),
    resting: usePhone((s) => s.bots?.resting?.find((one) => asksIn(one, thread)) ?? null),
    mission: useMissionWords(usePhone((s) => heldRow(s, thread)?.missions)),
  }),
  useDraft: (start) => {
    const key = startBox(start);
    return { words: usePhone((s) => s.botDrafts[key]?.text ?? ""), files: usePhone((s) => s.files.filter((file) => file.box === key).length) };
  },
  useLogos: () => true,
};

/** What a press on a line does: its thread's page, and a pull request's the phone's PR list holds. A line has no menu and takes nothing back here. */
function useLineActions(bot: string, rows: readonly PhoneThreadRow[]): ThreadLineActions {
  const prs = usePhone((s) => s.prs?.items ?? null);
  return useMemo(() => {
    const held = new Map(rows.map((row) => [row.number, (row.made?.pulls ?? []).filter((pull) => prs?.some((pr) => pr.url === pull.url))]));
    const pulls: RowPulls = {
      of: (row) => held.get(row.number) ?? NO_PULLS,
      onOpen: (pull) => {
        const pr = prs?.find((one) => one.url === pull.url);
        if (!pr) throw new Error(`pull request ${pull.url} is not one the phone holds`);
        openPrPage(pr.key);
      },
    };
    return { onOpen: (thread) => openThread(bot, thread), child: () => { throw new Error("the phone's rows carry no work of their sessions"); }, pulls };
  }, [bot, rows, prs]);
}

/** The lines under message `item`: the threads started from it and its new thread not sent yet. */
function Lines({ rows, draft, actions, onDraft }: { rows: readonly DeskThreadRow[]; draft: ReturnType<typeof boxStart>; actions: ThreadLineActions; onDraft: (item: number) => void }) {
  return (
    <ThreadLines
      rows={rows} draft={draft} open={null} openDraft={false} arrived={NO_ARRIVALS} jobs={NO_JOBS} failure={null} actions={actions}
      onDraft={(start) => onDraft(start.item)} onClearDraft={clearStart}
    />
  );
}

/**
 * The room's head (drawing 14-1): the bot's face and name over where its conversation stands, and at the right the pill of its threads,
 * the one way to them. The name opens the conversation's find and `새 주제로 시작`, once the room holds a conversation, to a computer
 * that takes them (mission-163).
 */
function RoomHead({ bot, row = null, onFind = null }: { bot: PhoneBot; /** Its conversation's row; none before its first message and in a room that keeps none. */ row?: PhoneThreadRow | null; onFind?: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const takes = usePhone((s) => s.switches && !outOfReach(s));
  const topic = takes && (bot.conversation ?? null) !== null;
  return (
    <TalkHead
      back={{ label: t("common.back"), onClick: goBack, tag: "bots" }}
      lead={<BotFace bot={bot} size="line" />}
      title={bot.name}
      state={rowHeadState(t, row)}
      action={<NowButton size="phone" parts={nowParts(bot.counts)} onOpen={() => openBotThreads(bot.id)} />}
      sheet={onFind || topic ? { title: bot.name, rows: (go) => <>{onFind ? <FindRow onPress={go(onFind)} /> : null}{topic ? <TopicRow onPress={go(() => startTopic(bot.id))} /> : null}</> } : null}
    />
  );
}

/** The bot's face with nothing said yet: what to hand it, over four first tasks, a press sending one, or writing it in the box while it cannot go yet. */
function EmptyRoom({ bot, box, sends }: { bot: PhoneBot; box: BotBox; sends: boolean }) {
  const connected = usePhone((s) => s.connected);
  const face = useMemo(() => ({ default: bot.default, name: bot.name, look: bot.look, photo: null }), [bot.default, bot.name, bot.look]);
  // A message from the phone names no project, so it offers the first tasks that need none.
  return <div className="flex py-xl"><DeskEmpty bot={face} project={false} onExample={(text) => (connected && sends ? sendBot(box, text) : setBotDraft(boxKey(box), { text }))} /></div>;
}

/** The held threads could not be read again after one changed. */
function StaleRows({ room }: { room: RoomRows }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  if (!room.retry) return null;
  return (
    <div className="flex items-center gap-sm px-lg pt-lg" role="status">
      <span className="text-caption text-warning">{t("desk.list.readFailed")}</span>
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target)" disabled={away} data-phone-bot-room-retry onClick={room.retry}>{t("common.retry")}</Button>
    </div>
  );
}

export function BotRoom({ bot }: { bot: PhoneBot }) {
  return (
    <ThreadLineReads.Provider value={PHONE_LINES}>
      {bot.conversation === undefined ? <PostsRoom bot={bot} /> : <TalkRoom bot={bot} conversation={bot.conversation} />}
    </ThreadLineReads.Provider>
  );
}

function TalkRoom({ bot, conversation }: { bot: PhoneBot; conversation: NonNullable<PhoneBot["conversation"]> | null }) {
  const { t } = useInterfaceTranslation();
  const host = usePhone((s) => s.room);
  const frame = usePhone((s) => s.bots);
  const number = conversation?.number ?? null;
  const live = conversation?.row ?? null;
  // A frame with no room for the conversation's row says nothing of its state, so its page is read with each frame instead.
  const page = useBotPage(number, conversation?.rev ?? null, live ? null : frame, (live ?? null)?.unread === true, true);
  const room = useRoomRows(bot);
  const actions = useLineActions(bot.id, room.rows);
  // A page whose lines did not all fit leaves the rest to the list.
  const cut = page?.page?.threads_more === true;
  const unlisted = usePhone((s) => s.botRoomOlder?.bot !== bot.id || s.botRoomOlder.cursor === null);
  useEffect(() => {
    if (cut && unlisted) readOlderRows(bot.id);
  }, [cut, unlisted, bot.id]);
  const messages = useMemo(() => (page ? deskItemsOf(pageItems(page)).items : []), [page]);
  const checks = usePhoneChecks(bot, number);
  const started = useMemo(() => startedByItem(room.rows.filter((row) => row.origin?.conversation === number).map(deskRowOf), number), [room.rows, number]);
  const titles = useMemo(() => threadTitles(room.rows), [room.rows]);
  // Which messages hold a new thread not sent yet, as one string, so a key in its box redraws its line alone.
  const written = usePhone((s) => [...Object.entries(s.botDrafts).flatMap(([key, draft]) => (draft.text.trim() === "" ? [] : [key])), ...s.files.map((file) => file.box)].flatMap((key) => {
    const start = boxStart(key);
    return start?.conversation === number ? [start.item] : [];
  }).join(" "));
  const drafts = useMemo(() => new Set(written.split(" ").filter(Boolean).map(Number)), [written]);
  const onStart = useCallback((item: number) => openStart(bot.id, item), [bot.id]);
  const cards = usePhoneAutomationCards(bot.id, number, messages);
  const held = page?.page ?? null;
  const more = (page?.olderMore ?? held?.more) === true;
  const threads = useMemo(() => roomThreads(started, messages, held?.newer === true), [started, messages, held?.newer]);
  const bots = useTalkBots(useMemo(() => ({ device_bots: [...calledDeviceBots(started)] }), [started]));
  const lines = useMemo<MessageLines>(() => {
    const called = calledLines({ threads, items: messages, head: more ? null : (held?.head.item ?? null), jobs: NO_JOBS, names: (_, one) => bots.find((face) => face.id === one)?.name ?? "", size: "phone", line: (row) => <Lines rows={[row]} draft={null} actions={actions} onDraft={onStart} /> });
    const draw = (item: number): ReactNode => {
      const rows = threads.under.get(item) ?? [];
      const draft = number !== null && drafts.has(item) ? { conversation: number, item } : null;
      const own = cards(item);
      const answered = called.under(item);
      return <>{own}{answered}{rows.length === 0 && draft === null ? null : <Lines rows={rows} draft={draft} actions={actions} onDraft={onStart} />}</>;
    };
    // A line of a message the page does not hold yet, the answer still being written, stands under that answer.
    const last = held ? held.items.at(-1)?.id ?? held.head.item : null;
    const coming = last === null || held?.newer ? [] : [...threads.under.keys()].filter((item) => item > last).sort((a, b) => a - b);
    const over = (item: number): ReactNode => {
      const reply = messages.find((one) => one.id === item);
      if (calledThread(reply) !== null) return called.over(item);
      return reply?.kind === "reply" && reply.automation_threads ? <ResultHead threads={reply.automation_threads} titles={titles} onOpen={actions.onOpen} size="phone" /> : null;
    };
    return { over, under: draw, after: called.after, tail: coming.length > 0 ? coming.map((item) => <div key={item}>{draw(item)}</div>) : null, bots: calledDeviceBots(started) };
  }, [started, threads, bots, titles, messages, drafts, number, actions, onStart, held, more, cards]);
  // Talk with a called bot goes on in its thread, so a press on its answer goes there, as the desktop's does.
  const onCalled = useCallback((post: QuotedPost, action: PostAction): boolean => {
    const called = action === "copy" ? null : calledPost(threads, messages, post.item);
    if (!called) return false;
    const key = boxKey({ kind: "reply", thread: called.thread });
    if (action === "quote" && called.reply !== null) setBotDraft(key, { quote: quoteOf(called.reply, post.who, post.at_ms, post.text, post.mentions) });
    openThread(bot.id, called.thread);
    return true;
  }, [threads, messages, bot.id]);
  const calls = usePhone((s) => canCallBots({ bots: s.bots?.bots, device_bots: s.bots?.device_bots, bot_talk: s.botTalks }, bot.id));
  const box = useMemo(() => ({ kind: "talk" as const, bot: bot.id }), [bot.id]);
  const finds = usePhone((s) => s.finds) && number !== null;
  const [finding, setFinding] = useFinding();
  const { sends } = useBotBar({ bot });
  const looksUp = usePhone((s) => number !== null && s.threadLooks?.thread === number);
  if (looksUp && number !== null) return <ThreadLooksPage thread={number} back={bot.name} />;
  return (
    <main className="flex h-full flex-col" data-phone-bot-room={bot.id}>
      <RoomHead bot={bot} row={live ?? page?.page?.row ?? null} onFind={finds ? () => setFinding(true) : null} />
      <StaleRows room={room} />
      <BotTalk
        onFindClose={finds && finding ? () => setFinding(false) : null}
        bot={bot} thread={number} row={live ?? page?.page?.row ?? null} page={page} box={box} lasting scrollKey={`phone:${host ?? ""}:talk:${bot.id}`}
        lines={lines} foot={checks.answered} main={bot.checks !== undefined} checks={checks.tray} asked={checks.own} onStart={onStart} onCalled={onCalled} empty={<EmptyRoom bot={bot} box={box} sends={sends} />}
        placeholder={t(calls ? "desk.talk.toOrCall" : "desk.talk.to", { name: bot.name })} label={t("desk.composer.labelOf", { name: bot.name })}
      />
    </main>
  );
}

/** What a post of an older computer's room does when a part of it is pressed: nothing but its line, whose thread holds the words. */
const POST_ACTIONS: DeskChatActions = { onAsk: () => Promise.resolve(false), onCopy: copyOnPhone, onMention: nothing, onMission: nothing, onOpen: nothing, onAnswer: nothing, onCancel: nothing, onRequeue: nothing, onRetry: nothing };

/**
 * The room of a computer whose bots keep a list of posts (contract B25): the posts it sends, oldest first under their day, each a
 * message with its thread's line; the rest read on a press. Its hotkey's conversation stands with the bot's threads.
 */
function PostsRoom({ bot }: { bot: PhoneBot }) {
  const { t } = useInterfaceTranslation();
  const host = usePhone((s) => s.room);
  const connected = usePhone((s) => s.connected);
  const dim = useDimmed();
  const room = useRoomRows(bot);
  const posts = useMemo(() => room.rows.filter((row) => !row.source), [room.rows]);
  const actions = useLineActions(bot.id, posts);
  const items = useMemo(() => postsOf(posts, (count) => t("desk.list.files", { count })), [posts, t]);
  const lines = useMemo<MessageLines>(() => {
    const rows = new Map(posts.map((row) => [row.number, deskRowOf(row)]));
    return { under: (item) => <Lines rows={[rows.get(item)!]} draft={null} actions={actions} onDraft={nothing} />, tail: null };
  }, [posts, actions]);
  // A bot none of whose threads the frame carries reads its newest ones itself, so its room is never an empty page with more.
  const unread = posts.length === 0 && room.more && !room.reading && !room.failed && connected;
  useEffect(() => {
    if (unread) readMoreRows(bot);
  }, [unread, bot.id]);
  const scroller = useRef<HTMLDivElement>(null);
  const box = useMemo(() => ({ kind: "post" as const, bot: bot.id }), [bot.id]);
  const bar = useBotBar({ bot });
  const writer = useMemo(() => ({ face: { default: bot.default, name: bot.name, look: bot.look, photo: null }, name: bot.name, agent: bot.agent }), [bot.default, bot.name, bot.look, bot.agent]);
  return (
    <main className="flex h-full flex-col" data-phone-bot-room={bot.id}>
      <RoomHead bot={bot} />
      <ConnectionLine />
      <EndScroller box={scroller} scrollKey={`phone:${host ?? ""}:threads:${bot.id}`} {...TALK} className={cn("min-h-0 flex-1", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        <StaleRows room={room} />
        {posts.length === 0 && room.reading ? (
          <p role="status" className="px-lg py-lg text-body text-muted-foreground" data-phone-bot-room-reading="true">{t("mobile.bots.reading")}</p>
        ) : posts.length === 0 && !room.more ? <EmptyRoom bot={bot} box={box} sends={bar.sends} /> : (
          <DeskChat size="phone" items={items} jobs={NO_JOBS} agents={[]} bot={writer} days lines={lines} earlier={room.more ? <MoreRows room={room} bot={bot} /> : null} {...POST_ACTIONS} />
        )}
      </EndScroller>
      <BotBoxComposer box={box} placeholder={t("mobile.bots.ask", { name: bot.name })} label={t("mobile.bots.askLabel", { name: bot.name })} bar={bar.bar} pickFirst={bar.pickFirst} sends={bar.sends} />
    </main>
  );
}

/** `이전 스레드 더 보기`, with why the last read brought none. */
export function MoreRows({ room, bot }: { room: RoomRows; bot: PhoneBot }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  return (
    <span className="flex flex-col items-center gap-xs">
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target) rounded-full" disabled={room.reading || away} data-phone-bot-more="true" onClick={() => readMoreRows(bot)}>{t("desk.list.more")}</Button>
      {room.failed ? <span className="text-caption text-warning" role="status" data-phone-bot-more-failed="true">{t("desk.list.readFailed")}</span> : null}
    </span>
  );
}
