// One conversation with a bot on the phone, the same for its lasting conversation and for a thread (contract B1, B5; drawing
// 14): the desktop's `DeskChat` at the phone's size over the page the computer sends (`botDesk.ts`), opened at its newest line and
// left where the operator read (`EndScroller`), the messages that wait, what it asks over its box, and the box. A message
// held by a finger opens its tools (`MessageSheet`). The room (`BotRoom`) and the thread (`BotThread`) say what stands over it and
// under its messages; a mission, an automation and a thread its words name open their phone pages while the phone holds them.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { questionFoldOf, type DeskBotAsk } from "../components/desk/bot-ask-card";
import { contextShown } from "../components/desk/context-meter";
import { DeskChat, DeskUserMessage, ReplyChips, TalkSpeakingTurn, type DeskChatActions, type DeskFound, type DeskLiveAnswer, type MessageHold, type MessageLines, type ReplyChipSource } from "../components/desk/desk-chat";
import type { MentionedAutomation } from "../components/desk/glance-automations";
import { outputTrayViews } from "../components/desk/output-shelf";
import { AuthorFace, authorKey, authorMine, postName } from "../components/desk/post-author";
import type { PostAction, QuotedPost } from "../components/desk/post-menu";
import { threadRunningWork } from "../components/desk/running-work";
import { ROW_FACE, ThreadAsks } from "../components/desk/thread-asks";
import { useThreadTray } from "../components/desk/thread-tray";
import { JOINED_ROOM, ThreadMessage } from "../components/conversation/thread-message";
import { EndScroller } from "../components/conversation/end-scroller";
import { LatestButton } from "../components/conversation/latest-button";
import { MissionMergeCard } from "../components/conversation/mission-merge-card";
import { Button } from "../components/ui/button";
import { threadFindCount } from "../threadView";
import { threadTurnLine, type DeskItem, type DeskMention } from "../desk";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { answerView, NO_ANSWER_SOURCE, usePressedAnswer } from "../missionAnswer";
import { missionListed } from "../notices";
import { answerLineSent } from "../threadMission";
import { goToEnd } from "../conversationScroll";
import type { AskLine } from "../components/open-asks";
import { questionQuote } from "../deskQuote";
import { BotBoxComposer, botRefusalText, focusBotBox, phoneVoiceKey, useBotBar } from "./BotBox";
import { useTalkAnswers } from "../voice/talk";
import { deskItemsOf, deskRowOf, firstPostOf, newerRow, openerOf } from "./botDesk";
import { TalkBar, useBotWords, useChatTalk, useTalkBots } from "../components/desk/bot-talk";
import { deskAskItem } from "../ownAsks";
import { askedOnDevice, deviceStops, waitsForAnswer, workUnheard } from "../deviceBots";
import { answerApproval, answerBot, boxKey, deliverFromPhone, findInThread, foldAsks, talkMoreFromPhone, openThreadPage, pageItems, readLater, readNewest, readThread, seeThread, sendKeptToBot, stopBot, takeKeptFromBot, viewThread, type BotBox } from "./botThreads";
import { answerMission, answerMissionNow, askTalkLooks, noTalkLooks, openFoldedSession, openThreadLook, pressThreadLook, settleMissionAnswer } from "./connection";
import { FindBar } from "./FindBar";
import { LookCards, lookOutputs } from "./Looks";
import { drawnItems } from "./keptTalk";
import { firstNewItem } from "./newWords";
import { bringsResult } from "../talkLines";
import { looksByReply } from "./talkLooks";
import { MessageSheet } from "./MessageSheet";
import { TALK, TALK_SHARE } from "./TalkRoom";
import { foldOverBox, useOverBoxFold } from "./viewport";
import { ConnectionLine } from "./OfflineText";
import { copyOnPhone } from "./parts";
import { noticeText, type PhoneBot, type PhoneThreadRow } from "./protocol";
import type { SentChoice } from "../components/conversation/sending-ring";
import { useSending } from "./later";
import { drawnSent, sentItem, type SentMessage } from "./sentWords";
import { answerSentFor, heldRow, openAutomation, openMission, openThread, outOfReach, patch, setBotDraft, usePhone, type BotPage } from "./store";

const NO_SESSIONS: never[] = [];
const NO_AGENTS: never[] = [];
const NO_ITEMS: never[] = [];
const NO_NOTICES = { items: [] };
const NO_JOBS: Readonly<Record<string, never>> = {};
const nothing = () => undefined;
/** What the messages said before the page is there answer to: their words are copied, nothing else. */
const NO_ACTIONS: DeskChatActions = { onAsk: async () => false, onCopy: copyOnPhone, onMention: nothing, onMission: nothing, onOpen: nothing, onAnswer: nothing, onCancel: nothing, onRequeue: nothing, onRetry: nothing };

/** What stands by each message said here, by the item it is drawn as. */
function useOnItsWay(said: readonly SentMessage[]): ReadonlyMap<number, boolean | SentChoice> {
  const sending = useSending(sendKeptToBot, takeKeptFromBot);
  return useMemo(() => new Map(said.map((one) => [-one.id, sending(one)])), [said, sending]);
}

/** Whether the page is dimmed under the line: its computer is out of reach (`outOfReach`). */
export function useDimmed(): boolean {
  return usePhone(outOfReach);
}

/**
 * The page of thread `thread` while a screen shows it: read when it opens and each time `rev` moves, and told to the computer as
 * looked at, as it reads an open agent. `watch` is what else moves the page: a thread outside the frame's rows has no revision
 * there, so it follows its bot's. `talk`: the bot's lasting conversation, whose page stays held under the thread opened from it.
 */
export function useBotPage(thread: number | null, rev: number | null, watch: unknown, unread: boolean, talk = false): BotPage | null {
  const held = usePhone((s) => (talk ? s.botTalk : s.botPage));
  const page = held?.thread === thread ? held : null;
  const connected = usePhone((s) => s.connected);
  useEffect(() => {
    if (connected && thread !== null) openThreadPage(thread, rev, watch !== null, talk);
  }, [connected, thread, rev, watch, talk]);
  const looks = usePhone((s) => s.threadLook);
  useEffect(() => {
    if (!connected || !looks || thread === null) return;
    viewThread(thread);
    return () => viewThread(null);
  }, [connected, looks, thread]);
  // A computer that reads no open thread is told the replies shown here.
  const through = page?.page ? Math.max(page.page.head.item, ...pageItems(page).map((item) => (item.kind === "notice" && item.notice === "history_gap" ? 0 : item.id))) : null;
  useEffect(() => {
    if (connected && !looks && thread !== null && through !== null && unread) seeThread(thread, through);
  }, [connected, looks, thread, through, unread]);
  return page;
}

/**
 * Where a reply's chips read their values on the phone (mission-135): the missions, the notice list, the automations and the rows
 * this phone holds, drawn in the desktop's chips at the phone's size (their cells and schedule left out, operator 2026-12-07); a `@`
 * chip opens only another thread whose row the phone holds, and a session opens nothing on the phone (B40).
 */
const PHONE_REPLY_CHIPS: ReplyChipSource = {
  size: "phone",
  useHeld: (ids) => usePhone((s) => ids.filter((id) => s.missions?.some((one) => one.id === id)).join(" ")),
  useMission: (id) => usePhone((s) => s.missions?.find((one) => one.id === id) ?? null),
  useMissionListed: (id) => usePhone((s) => missionListed(s.notices ?? NO_NOTICES, id)),
  useAutomation: (id) => {
    const held = usePhone((s) => s.automations?.find((one) => one.id === id) ?? null);
    return useMemo<MentionedAutomation | null>(() => (held ? { id: held.id, name: held.name, paused: held.paused, next_run_at_unix_ms: held.next_run_at_unix_ms, reads_as: held.schedule } : null), [held]);
  },
  useZone: () => usePhone((s) => s.automationsZone),
  useOpens: () => {
    const rows = usePhone((s) => s.bots?.rows);
    const older = usePhone((s) => s.botRoomOlder?.rows);
    return useCallback((mention) => mention.kind === "thread" && [...(rows ?? []), ...(older ?? [])].some((row) => row.number === Number(mention.id)), [rows, older]);
  },
  useThread: (thread) => {
    const conversationOf = usePhone((s) => s.bots?.bots.find((bot) => bot.conversation?.number === thread)?.name ?? null);
    const title = usePhone((s) => heldRow(s, thread)?.title ?? null);
    return useMemo(() => (conversationOf === null && title === null ? null : { title: title ?? conversationOf!, conversationOf }), [conversationOf, title]);
  },
};

/** A running turn that has written nothing yet, which the working line stands under. */
const NO_WORDS_YET: DeskLiveAnswer = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/**
 * A conversation and its box. `page` is what the phone holds of it, null before its first message, when `empty` stands in its place;
 * `row` its row as the computer's frames carry it, whose state moves without a page read. `lasting`: the bot's one conversation,
 * whose days are named, and whose messages start threads (`onStart`, contract B6).
 */
export function BotTalk({ bot, thread, row, page, box, lasting = false, scrollKey, lead = null, empty = null, lines, foot = null, main = false, checks = null, asked, placeholder, label, onStart, onCalled, onFindClose }: {
  bot: PhoneBot;
  thread: number | null;
  row: PhoneThreadRow | null;
  page: BotPage | null;
  box: BotBox;
  lasting?: boolean;
  scrollKey: string;
  /** What heads the messages: a thread's quote of the message it started from. */
  lead?: ReactNode;
  empty?: ReactNode;
  lines?: MessageLines;
  /** What Hide places after every message: the answers written here for another thread. */
  foot?: ReactNode;
  /** A bot's main box, over which `checks` (`확인할 것`) stands for its own questions too. */
  main?: boolean;
  checks?: ReactNode;
  /** The conversation's own question cards that stand in `checks`, each a line where it was asked. */
  asked?: ReadonlySet<number>;
  placeholder: string;
  label: string;
  onStart?: (item: number) => void;
  /** A message's action taken where the message's own talk goes on, as a called bot's answer's is in its thread; whether it was. */
  onCalled?: (post: QuotedPost, action: PostAction) => boolean;
  /** Closes the find bar over its messages, which stands while this is given. */
  onFindClose?: (() => void) | null;
}) {
  const { t } = useInterfaceTranslation();
  const dim = useDimmed();
  const agents = usePhone((s) => s.bots?.agents);
  const paged = useMemo(() => (page ? drawnItems(page) : NO_ITEMS), [page]);
  // The main conversation draws no line for the letter a thread's result came by, as the desktop's.
  const items = useMemo(() => (lasting ? paged.filter((item) => !bringsResult(item)) : paged), [paged, lasting]);
  const desk = useMemo(() => deskItemsOf(items), [items]);
  const held = page?.page ?? null;
  const olderMore = page?.olderMore ?? held?.more ?? false;
  const first = useMemo(() => (held ? firstPostOf(held, olderMore, lasting) : null), [held, olderMore, lasting]);
  const scroller = useRef<HTMLDivElement>(null);
  const firstItem = paged[0]?.id ?? null;
  // A copy goes on from the computer's own page once that is here.
  const copy = page?.copy === true;
  const earlier = useCallback(() => { if (thread !== null && firstItem !== null && !copy) readThread(thread, firstItem); }, [thread, firstItem, copy]);
  const newWords = useMemo(() => firstNewItem(items, page?.fresh, olderMore), [items, page?.fresh, olderMore]);
  const lastItem = paged.at(-1)?.id;
  const later = useCallback(() => { if (thread !== null && lastItem !== undefined) readLater(thread, lastItem); }, [thread, lastItem]);

  // What was said in this box and the page does not show yet (`sentWords.ts`). It brings the conversation to its end, where it stands.
  const key = boxKey(box);
  const sent = usePhone((s) => s.sent);
  const said = useMemo(() => drawnSent(sent, key, false), [sent, key]);
  const waits = useMemo(() => drawnSent(sent, key, true), [sent, key]);
  const connected = usePhone((s) => s.connected);
  const sending = useOnItsWay(said);
  const atFoot = thread !== null && page?.state !== "failed" && said.length > 0 && !said.some((one) => one.to.kind === "bot" && one.to.begins);
  const newest = Math.max(0, ...[...said, ...waits].map((one) => one.id));
  const beyond = held?.newer === true;
  useLayoutEffect(() => {
    if (newest === 0) return;
    goToEnd(scroller.current);
    if (beyond && thread !== null) readNewest(thread);
  }, [newest]);

  // The tray over the box, the desktop room's own (`useThreadTray`): what the thread asks, the Views its sessions made not
  // looked at yet, opening full screen, and what its agent runs in the background; a session it started opens nothing here
  // (B40) but a mission's session it started, whose own ask the thread's line is, opens to be answered (mission-147), and a
  // mission's question opens its mission page, which has no card over the phone's box.
  const trayHead = useMemo(() => (held ? { item: held.head.item, at_ms: held.head.at_unix_ms } : null), [held]);
  const work = useMemo(() => threadRunningWork(copy ? null : row, NO_SESSIONS), [row, copy]);
  const question = useMemo(() => {
    const asked = held?.question ?? null;
    if (asked && asked.pane_id && asked.ask.kind === "session") return { ...asked, ask: { ...asked.ask, pane_id: asked.pane_id } };
    return asked && { ...asked, ...askedOnDevice(deskAskItem(asked.id), desk.items, row) };
  }, [held?.question, desk.items, row]);
  const tray = useThreadTray({ question: main ? null : question, folds: held?.question_folds ?? false, held: main ? null : (held?.held_question ?? null), head: trayHead, items: desk.items, more: olderMore, earlier, work, onSessionAsk: (pane) => openFoldedSession(pane, question?.device_id, question?.ask.kind === "session" ? question.ask.name : ""), onMission: openMission, onOpen: nothing, face: ROW_FACE });
  // `답하기` quotes the question in the box, whose next message answers it; one put away is answered no more.
  const askFolds = usePhone((s) => s.askFolds);
  const answered = usePhone((s) => s.botDrafts[key]?.quote?.asks ?? null);
  const fold = useOverBoxFold();
  const answerQuestion = (ask: AskLine) => { setBotDraft(key, { quote: questionQuote(ask) ?? undefined }); foldOverBox(); focusBotBox(key); };
  // A thread's card is answered over the box as `확인할 것`'s question is, naming the card it answers.
  const writeAnswer = (card: DeskBotAsk) => {
    const quote = questionQuote({ id: `desk:${thread}:${card.id}`, text: card.question, at_unix_ms: card.at_ms });
    setBotDraft(key, { quote: quote ? { ...quote, card: card.id } : undefined });
    focusBotBox(key);
  };
  const foldQuestion = (id: string, status: "open" | "dismissed") => {
    if (status === "dismissed" && answered === id) setBotDraft(key, { quote: undefined });
    foldAsks([id], status);
  };
  const outputs = row?.made?.outputs;
  const views = useMemo(() => outputTrayViews(lookOutputs(outputs ?? []), (output) => {
    const view = outputs?.find((one) => one.id === output.id);
    if (!view || thread === null) throw new Error(`View ${output.id} is not one the conversation lists`);
    openThreadLook(thread, view);
  }), [outputs, thread]);

  // The Views of its 볼 것 stand under the replies whose turns opened them, from that same list, which is read as the page opens and
  // again when its row says they moved or the connection came back.
  const madeKey = outputs?.length ? outputs.map((output) => `${output.id}:${Number(output.seen)}`).join(" ") : null;
  const known = row !== null;
  useEffect(() => {
    if (!connected || thread === null || !known) return;
    if (madeKey !== null) askTalkLooks(thread);
    else noTalkLooks(thread);
  }, [connected, thread, known, madeKey]);
  const listed = usePhone((s) => (s.talkLooks?.thread === thread ? (s.talkLooks.looks?.rows ?? null) : null));
  const underReply = useMemo(() => (listed && madeKey !== null ? looksByReply(items, listed, olderMore) : null), [items, listed, olderMore, madeKey]);
  const withLooks = useMemo<MessageLines | undefined>(() => {
    if (!underReply?.size || thread === null) return lines;
    const drawn = [...underReply.values()].flat().map((row) => row.id);
    return {
      ...(lines?.over ? { over: lines.over } : {}),
      under: (item) => {
        const own = lines?.under(item) ?? null;
        const opened = underReply.get(item);
        return opened ? <><LookCards rows={opened} onPress={(row) => pressThreadLook(thread, row, drawn)} />{own}</> : own;
      },
      tail: lines?.tail ?? null,
      ...(lines?.after ? { after: lines.after } : {}),
      ...(lines?.bots ? { bots: lines.bots } : {}),
    };
  }, [underReply, lines, thread]);

  // `대화에서 보기` and a found word: once the page stands it goes to the message, lit once, and the press is spent.
  const seek = usePhone((s) => (s.talkSeek?.thread === thread ? s.talkSeek : null));
  const { goItem } = tray;
  useEffect(() => {
    if (seek === null || held === null) return;
    goItem(seek.item, true);
    patch({ talkSeek: null });
  }, [seek, held === null]);

  // A find's hit the page does not hold yet is paged back to as a pressed question is; then it is lit where it stands.
  const find = usePhone((s) => (s.botFind?.thread === thread ? s.botFind : null));
  const hit = find ? (find.hits[find.section.index - 1] ?? null) : null;
  const holdsHit = hit !== null && held !== null && (hit === held.head.item || items.some((item) => item.id === hit));
  useEffect(() => {
    if (hit !== null && !holdsHit) goItem(hit, true);
  }, [hit, find?.press]);
  const found = useMemo(() => (find && hit !== null && holdsHit ? { item: hit, term: find.section.term, at: `${hit}:${find.press}` } : null), [find, hit, holdsHit]);

  const [raised, setRaised] = useState<QuotedPost | null>(null);
  const [lift, setLift] = useState(0);
  const hold = useMemo<MessageHold>(() => ({ item: raised?.item ?? null, lift, onHold: (post) => { setLift(0); setRaised(post); } }), [raised, lift]);
  // A computer whose bots keep a list of posts holds no message for a blocked agent and takes no other agent for one, so its box
  // says a refusal as it comes (contract B25).
  const blocked = bot.conversation === undefined ? null : (row?.blocked ?? null);
  // Talk mode reads the answers that land while it is on, and says 답하는 중 while the conversation answers.
  const voiceKey = phoneVoiceKey(box);
  useTalkAnswers(voiceKey, desk.items);
  const answering = row?.state === "working" || row?.state === "thinking" || (held?.queued.length ?? 0) > 0;
  // The newer of the frame's and the page's copy of its row (`newerRow`).
  const fresh = newerRow(row, held?.row);
  // ■ stands when the desktop's box has it (`DeskTalk`): its own turn runs, or a bot of another device has work to stop there.
  const stops = usePhone((s) => s.botStops);
  const stopping = usePhone((s) => s.botStopping === thread);
  const turns = fresh !== null && (fresh.answering === true || deviceStops(fresh, desk.items.some((item) => item.kind === "approval" && item.state === "waiting")));
  // A thread a bot of another device leads runs on that bot's own agent there (PRD bot-other-device).
  const talkBots = useTalkBots(fresh);
  const away = fresh?.lead ? talkBots.find((one) => one.id === fresh.lead && one.device) : undefined;
  const bar = useBotBar(away && held ? { away, agent: held.selection?.agent ?? row?.agent ?? null, selection: held.selection ?? null } : thread === null || !held ? { bot } : { thread, agent: row?.agent ?? null, selection: held.selection ?? null, choice: held.choice, ...(held.switch ? { switch: held.switch } : {}) });
  return (
    <>
      <ConnectionLine />
      {onFindClose && thread !== null ? <ThreadFindBar thread={thread} onClose={onFindClose} /> : null}
      {/* A talk's bar stands over its messages as they scroll (Doop frames 3, 5). */}
      {!lasting && fresh?.talk ? <div className="shrink-0 pb-xs"><TalkBar talk={fresh.talk} size="phone" /></div> : null}
      <EndScroller box={scroller} scrollKey={scrollKey} follows={!beyond} low={atFoot && !held} onNearTop={olderMore ? (reading) => { if (reading && !page?.olderFailed) earlier(); } : undefined} onNearEnd={beyond ? later : undefined} {...TALK} className={cn(TALK_SHARE, dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {thread === null || !page || page.state === "reading" || page.state === "failed" || !held ? (
          // Words said while a conversation is read stand at the foot, where its last message will be, and those it begins with at its top.
          <div key="reading" className="flex flex-col" data-phone-bot-said={said.length > 0 ? (atFoot ? "foot" : "top") : undefined}>
            {lead}
            {/* The first words said to a bot stand where its first tasks did; a new thread's keep the message they start from. */}
            {thread === null ? (said.length > 0 && box.kind !== "start" ? null : empty) : page?.state === "failed" ? (
              <ReadFailed text={t("desk.panel.readFailed")} tag="failed" thread={thread} />
            ) : said.length > 0 ? null : (
              <p role="status" className="px-lg py-lg text-body text-muted-foreground" data-phone-bot-page="reading">{t("desk.panel.reading")}</p>
            )}
            {said.length > 0 ? <DeskChat size="phone" items={said.map(sentItem)} sending={sending} jobs={NO_JOBS} agents={NO_AGENTS} days={lasting} {...NO_ACTIONS} /> : null}
          </div>
        ) : (
          <div key="page" data-phone-bot-page="ok">
            {page.stale ? <ReadFailed text={t("mobile.bots.stale")} tag="stale" thread={thread} /> : null}
            {lead}
            <Messages said={said} waits={waits} bot={bot} thread={thread} row={fresh ?? held.row} page={page} items={desk.items} jobs={desk.jobs} first={first} lasting={lasting} newWords={newWords} lines={withLooks} asked={asked} hold={hold} onWrite={writeAnswer} goTo={tray.goTo} onGoEnd={tray.onGoEnd} found={found} />
            {foot}
            {voiceKey ? <TalkSpeakingTurn box={voiceKey} /> : null}
          </div>
        )}
      </EndScroller>
      <LatestButton box={scroller} beyond={beyond} onLatest={beyond && thread !== null ? () => readNewest(thread) : undefined} />
      {thread !== null ? <AskRefusal thread={thread} /> : null}
      <BotBoxComposer
        tray={<ThreadAsks over={checks} tucked={false} fold={fold} asks={tray.asks} onGo={tray.onGo} onSet={askFolds ? foldQuestion : undefined} onAnswer={main ? undefined : answerQuestion} answering={answered} lit={tray.lit} gone={tray.gone} views={views} running={tray.running} />}
        box={box} placeholder={placeholder} label={label} agent={held?.switch?.agent ?? row?.agent ?? null} bar={bar.bar} pickFirst={bar.pickFirst} sends={bar.sends} takesOver={bar.next}
        context={contextShown(held?.context ?? null, lasting)} blocked={blocked} limit={blocked === null && bot.conversation !== undefined ? fresh?.limit : undefined} agents={agents} waiting={(held?.queued.length ?? 0) > 0} busy={answering}
        onStop={stops && turns && thread !== null ? () => stopBot(thread) : undefined} stopping={thread !== null && stopping}
      />
      <MessageSheet post={raised} box={key} onStart={onStart} onCalled={onCalled} onLift={setLift} onClose={() => setRaised(null)} />
    </>
  );
}

/** The find bar over a conversation or a thread, which ends its find as it goes. */
function ThreadFindBar({ thread, onClose }: { thread: number; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const find = usePhone((s) => (s.botFind?.thread === thread ? s.botFind.section : null));
  useEffect(() => () => patch({ botFind: null }), [thread]);
  return <FindBar count={(term) => threadFindCount(find, () => true, term, t)} onStep={(term, by) => findInThread(thread, term, by)} onClose={onClose} />;
}

/**
 * A read of the open page that failed, with a press to read it again: in place of the page when none was shown, else above
 * the page it left as it was.
 */
function ReadFailed({ text, tag, thread }: { text: string; tag: "failed" | "stale"; thread: number }) {
  const { t } = useInterfaceTranslation();
  const away = usePhone(outOfReach);
  return (
    <div className={cn("flex items-center justify-between gap-md px-lg", tag === "failed" ? "py-lg" : "py-md")} data-phone-bot-page-failed={tag}>
      <p className="min-w-0 text-body text-warning">{text}</p>
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target) shrink-0 rounded-full" disabled={away} data-phone-bot-read-again="true" onClick={() => readThread(thread)}>
        {t("mobile.bots.readAgain")}
      </Button>
    </div>
  );
}

/** Why the core did not take an answer to the bot's card, under the conversation until the card is answered again. */
function AskRefusal({ thread }: { thread: number }) {
  const { t } = useInterfaceTranslation();
  const refusal = usePhone((s) => (s.botRefusal?.box.startsWith(`ask:${thread}:`) ? s.botRefusal.code : null));
  if (!refusal) return null;
  return <p role="alert" className="shrink-0 px-lg pb-xs text-body text-destructive" data-phone-bot-card-refusal={refusal}>{botRefusalText(refusal, null, t)}</p>;
}

/** A press on a `@` chip or a letter's other side: the conversation or thread it names, while the phone lists its bot. */
function openMention(mention: DeskMention): void {
  if (mention.kind !== "thread") return;
  const state = usePhone.getState();
  const number = Number(mention.id);
  const owner = state.bots?.bots.find((bot) => bot.conversation?.number === number)?.id ?? heldRow(state, number)?.bot;
  if (owner && state.bots?.bots.some((bot) => bot.id === owner)) openThread(owner, number);
}

/** The messages, the desktop's `DeskChat` over the page the phone holds, the waiting ones under them. */
function Messages({ said, waits, bot, thread, row, page, items: paged, jobs, first, lasting, newWords, lines, asked, hold, onWrite, goTo, onGoEnd, found }: { /** What was said here that the page does not show yet, at the conversation's end and among what waits. */ said: readonly SentMessage[]; waits: readonly SentMessage[]; onWrite: (card: DeskBotAsk) => void; found: DeskFound | null; bot: PhoneBot; thread: number; row: PhoneThreadRow; page: BotPage; items: DeskItem[]; jobs: ReturnType<typeof deskItemsOf>["jobs"]; first: ReturnType<typeof firstPostOf>; lasting: boolean; newWords: number | null; lines?: MessageLines; asked?: ReadonlySet<number>; hold: MessageHold; goTo: { item: number; press: number } | null; onGoEnd: () => void }) {
  const { t } = useInterfaceTranslation();
  const items = useMemo(() => (said.length > 0 ? [...paged, ...said.map(sentItem)] : paged), [paged, said]);
  const sending = useOnItsWay(said);
  const away = usePhone(outOfReach);
  const missions = usePhone((s) => s.missions);
  const sentAnswer = usePhone((s) => s.missionAnswer);
  const answerError = usePhone((s) => s.missionAnswerError);
  // A resend pressed on an answer's line shows as sending until the core's state stands for it, as on the mission's
  // page, which runs the same cleanup (`usePressedAnswer`); the thread runs it for the mission it was pressed on.
  const pressedMission = (sentAnswer && missions?.find((one) => one.id === sentAnswer.mission)) || null;
  const pressedSource = pressedMission ?? NO_ANSWER_SOURCE;
  const pressedAnswer = pressedMission ? sentAnswer!.pressed : null;
  usePressedAnswer(pressedSource, pressedAnswer, answerView(pressedSource, pressedMission?.device_label ?? null, pressedAnswer), settleMissionAnswer);
  const automations = usePhone((s) => s.automations);
  const agent = page.page!.row.agent;
  // Its replies wear the bot that leads it, another bot where one does (PRD bot-to-bot-talk 3).
  const bots = useTalkBots(row);
  const led = row.lead ? bots.find((one) => one.id === row.lead) : undefined;
  const leader = led ?? bot;
  const face = useMemo(() => ({ default: leader.default, name: leader.name, look: leader.look, photo: null }), [leader.default, leader.name, leader.look]);
  const device = led?.device;
  const writer = useMemo(() => ({ face, name: leader.name, agent, ...(device ? { device } : {}) }), [face, leader.name, agent, device]);
  // The desktop thread's working line at the foot, from the row as the computer's frames carry it, as the desktop
  // draws it from its live row: what its agent does now (`bot_turns`), Hide AI's line for the turn once it came (PRD
  // bot-thread-analysis B6, B22). The page's own row is as old as its last read, and a row's state moves without its
  // revision, so it would keep the state the reply was read in. The phone is sent no running turn's words (Q-35), so the
  // turn it stands under is the desktop's before its first word (`NO_WORDS_YET`).
  const turn = usePhone((s) => s.botTurns[thread] ?? null);
  // Under a copy nothing runs that the computer has not said.
  const working = useMemo(() => (workUnheard(row) || page.copy ? null : threadTurnLine(turn, row, row.state === "asking", null)), [row, turn, page.copy]);
  const askFolds = usePhone((s) => s.askFolds);
  const approvals = usePhone((s) => s.botApprovals);
  const approvalsCut = useMemo(() => new Set(pageItems(page).flatMap((item) => (item.kind === "approval" && item.truncated ? [item.id] : []))), [page]);
  // Bots talking to bots (PRD bot-to-bot-talk 3), as the desktop's thread reads them; `3번 더` to a computer that takes it.
  const talkOn = usePhone((s) => s.botTalks);
  const deskRow = useMemo(() => deskRowOf(row), [row]);
  // The answers of bots called in a room wear the faces their threads name them by, as on the desktop.
  const calledBots = lines?.bots;
  const talkRow = useMemo(() => (calledBots?.length ? { ...deskRow, device_bots: [...(deskRow.device_bots ?? []), ...calledBots] } : deskRow), [deskRow, calledBots]);
  const talk = useChatTalk(talkRow, items, thread, talkOn ? talkMoreFromPhone : null);
  const botWords = useBotWords(talkOn, row);
  const actions: DeskChatActions = {
    // A computer before `ask_fold` keeps no fold, so its cards show no `×`.
    questionFold: askFolds && page.page ? questionFoldOf(thread, page.page, (id, status) => foldAsks([id], status)) : undefined,
    onAsk: (card, text, way) => answerBot(thread, card, text, way === "choice" ? "choice" : "direct"),
    onAskWrite: onWrite,
    // The desktop's card with the agent's own options, to a computer that takes the answer; its words cut on the way, it is read whole on the desktop.
    onApproval: approvals ? (id, option, text) => answerApproval(thread, id, option, text) : undefined,
    approvalsCut,
    onCopy: copyOnPhone,
    onMention: openMention,
    onMission: (id) => (missions?.some((one) => one.id === id) ? openMission(id) : undefined),
    // The operator's answer to a mission, where it was given (mission-149): where it stands while the mission holds it,
    // as the mission's page says, and a press opens that page, which the phone has in place of the desktop's map.
    missionAnswer: (item) => {
      const mission = missions?.find((one) => one.id === item.mission);
      if (!mission) return null;
      const view = answerView(mission, mission.device_label, answerSentFor(sentAnswer, mission.id)?.pressed ?? null);
      const sent = answerLineSent(item.key, view);
      // A refusal of the last resend or 지금 보내기 pressed here is told on the line it was pressed on (review round 2, F6).
      const failure = answerError?.mission === mission.id ? noticeText(t, answerError.notice) : null;
      return { sent, unreachable: view.unreachable || away, onOpen: () => openMission(mission.id), onResend: () => void answerMission(mission, { resend: true }, sent?.text ?? item.answer), onNow: () => void answerMissionNow(mission, item.key), failure };
    },
    onAutomation: (id) => (automations?.some((one) => one.id === id) ? openAutomation(id) : undefined),
    // A session the thread started has no row on the phone to open (B40): its start line has no press.
    onOpen: nothing,
    onAnswer: nothing,
    onCancel: nothing,
    onRequeue: nothing,
    onRetry: nothing,
  };
  const { queued, queued_cut, more } = page.page!;
  const held = pageItems(page);
  const earlier = (page.olderMore ?? more) && held.length > 0 ? (
    <span className="flex flex-col items-center gap-xs">
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target) rounded-full" disabled={page.olderReading || page.copy || away} data-phone-bot-earlier="true" onClick={() => readThread(thread, held[0]!.id)}>
        {t(lasting ? "desk.talk.earlier" : "desk.panel.earlier")}
      </Button>
      {page.olderFailed ? <span className="text-caption text-warning" data-phone-bot-earlier-failed="true">{t("mobile.bots.earlierFailed")}</span> : null}
    </span>
  ) : null;
  return (
    <>
      <ReplyChips.Provider value={PHONE_REPLY_CHIPS}>
        <DeskChat size="phone" items={items} sending={sending} first={first} jobs={jobs} agents={NO_AGENTS} bot={writer} talk={talk} row={row} botWords={botWords} days={lasting} newWords={newWords} lines={lines} asked={asked} hold={hold} earlier={earlier} goTo={goTo} onGoEnd={onGoEnd} found={found} live={working ? NO_WORDS_YET : null} working={working} {...actions} />
      </ReplyChips.Provider>
      {missions?.filter((one) => one.status === "merge_wait" && one.conductor.thread?.thread === thread).map((one) => (
        <div key={one.id} className="px-lg pb-sm">
          <MissionMergeCard mission={one} onOpen={() => openMission(one.id)} />
        </div>
      ))}
      {queued.length + waits.length > 0 ? (
        <ol className="flex min-w-0 flex-col pb-sm" data-phone-bot-queued={queued.length + waits.length}>
          {queued.map((one, index) => {
            const author = openerOf(one);
            const grouped = index > 0 && authorKey(openerOf(queued[index - 1]!)) === authorKey(author);
            return (
              <li key={one.id} data-phone-bot-queued-id={one.id}>
                <ThreadMessage face={<AuthorFace author={author} />} name={postName(author, authorMine(author))} at={null} grouped={grouped} ends={index === queued.length + waits.length - 1} room={JOINED_ROOM} size="phone" mine={authorMine(author)}>
                  <DeskUserMessage text={one.text} mentions={[]} mine={authorMine(author)} spoken={one.spoken === true} queued={{ ...(one.deliverable && !away ? { onDeliver: () => void deliverFromPhone(thread, one.id) } : {}), delivering: one.delivering === true, asked: waitsForAnswer(items, row), failure: one.failure, size: "touch" }} />
                </ThreadMessage>
              </li>
            );
          })}
          {waits.map((one, index) => (
            <li key={`sent:${one.id}`} data-phone-bot-queued-sent={one.id}>
              <ThreadMessage face={null} name={null} at={null} grouped={queued.length + index > 0} ends={index === waits.length - 1} room={JOINED_ROOM} size="phone" mine>
                <DeskUserMessage text={one.text} mentions={[]} mine attachments={sentItem(one).attachments} spoken={one.spoken === true} sending={one.state !== "taken"} queued={{ size: "touch" }} />
              </ThreadMessage>
            </li>
          ))}
        </ol>
      ) : null}
      {queued_cut ? <p className="px-lg pb-sm text-caption text-muted-foreground" data-phone-bot-queued-cut={queued_cut}>{t("mobile.bots.queuedCut", { count: queued_cut })}</p> : null}
    </>
  );
}
