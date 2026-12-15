// A Hide Bot thread on the phone (PRD Hide Bot 2 B36, B37, B40, B46, B49; operator 2026-12-07, mission-135): the
// desktop's own thread at the phone's size, its two-row head (`ThreadHead`) and its conversation (`DeskChat`), from the
// page the computer sends the phone (`botDesk.ts`), opened at its newest line and left where the operator read
// (`useConversationFoot`), and a box to reply. Its head's second row draws what its sessions made as the core decided it on
// its row (`made`): `뷰 N`, which opens the thread's 볼 것 as an agent's detail lists and opens its own (`LooksList`,
// `LookViewer`), the missions and the pull requests, which open their phone pages; `작업공간 ↗` and `파일` stay off, as a
// session opens nothing on the phone (B40). A mission, an automation and another thread its words name open their phone
// pages while the phone holds them, in the desktop's chips. Read with `bot_thread` when it opens and again when its row
// moves; opening it reads its replies here and on the desktop.

import { useCallback, useEffect, useMemo, useRef } from "react";
import { ThreadHead } from "../components/desk/desk-thread-panel";
import { DeskChat, DeskUserMessage, ReplyChips, type DeskChatActions, type DeskLiveAnswer, type ReplyChipSource } from "../components/desk/desk-chat";
import type { MentionedAutomation } from "../components/desk/glance-automations";
import { ViewsChipFace } from "../components/desk/output-shelf";
import { MadeParts } from "../components/made-parts";
import { MissionMergeCard } from "../components/conversation/mission-merge-card";
import { MissionChipOf } from "../components/mission-chip";
import { AgentPrMark } from "../components/pr-mark";
import { AuthorFace, AuthorName, authorKey } from "../components/desk/post-author";
import { JOINED_ROOM, ThreadMessage } from "../components/conversation/thread-message";
import { Button } from "../components/ui/button";
import { threadTurnLine, type DeskMention } from "../desk";
import type { SessionPull } from "../snapshot";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { missionListed } from "../notices";
import { threadTabName } from "../threadTabs";
import { useThreadEdges } from "../threadHistory";
import { useConversationFoot } from "../useConversationFoot";
import { answerMission, answerMissionNow, closeThreadLooks, goBack, openFoldedSession, openPrPage, openThreadLook, openThreadLooks, settleMissionAnswer } from "./connection";
import { BotBoxComposer, botRefusalText, useBotBar } from "./BotBox";
import { BotFace } from "./BotFace";
import { deskPageOf, openerOf } from "./botDesk";
import { answerBot, openThreadPage, pageItems, readLater, readThread, seeThread, viewThread } from "./botThreads";
import { LookViewer, LooksList, ViewingHead, lookOutputs } from "./Looks";
import { ROW_FACE, ThreadAsks } from "../components/desk/thread-asks";
import { outputTrayViews } from "../components/desk/output-shelf";
import { threadRunningWork } from "../components/desk/running-work";
import { useThreadTray } from "../components/desk/thread-tray";
import { PageHead } from "./layout";
import { ConnectionLine } from "./OfflineText";
import { copyOnPhone, PhoneChip } from "./parts";
import { noticeText, type PhoneBot, type PhoneThreadMade, type PhoneThreadRow } from "./protocol";
import { answerSentFor, closeThread, openAutomation, openMission, openThread, usePhone } from "./store";
import { answerView, NO_ANSWER_SOURCE, usePressedAnswer } from "../missionAnswer";
import { answerLineSent } from "../threadMission";

export function BotThread({ bot, thread }: { bot: PhoneBot; thread: number }) {
  const { t } = useInterfaceTranslation();
  const listed = usePhone((s) => s.bots?.rows.find((row) => row.number === thread) ?? null);
  const older = usePhone((s) => s.botRoomOlder?.rows.find((row) => row.number === thread) ?? null);
  const asked = usePhone((s) => s.bots?.asks?.some((ask) => ask.thread === thread) ?? false);
  const page = usePhone((s) => (s.botPage?.thread === thread ? s.botPage : null));
  const room = usePhone((s) => s.room);
  const row = listed ?? page?.page?.row ?? older;
  const connected = usePhone((s) => s.connected);
  const unreachable = usePhone((s) => s.unreachable);
  const dim = unreachable && !connected;
  const rev = listed?.rev ?? null;
  const unlistedRev = listed ? null : (bot.rows_rev ?? Number(asked));
  // A page outside the frame follows the bot's revision, even when its ask has left the list.
  useEffect(() => {
    if (connected) openThreadPage(thread, rev, unlistedRev !== null);
  }, [connected, thread, rev, unlistedRev]);
  const items = useMemo(() => (page ? pageItems(page) : []), [page]);
  const through = page?.page ? Math.max(page.page.head.item, ...items.map((item) => item.kind === "notice" && item.notice === "history_gap" ? 0 : item.id)) : null;
  // The computer reads the thread while its page stands, as it reads an open agent.
  const looks = usePhone((s) => s.threadLook);
  useEffect(() => {
    if (!connected || !looks) return;
    viewThread(thread);
    return () => viewThread(null);
  }, [connected, looks, thread]);
  // A computer that reads no open thread is told the replies shown here.
  useEffect(() => {
    if (connected && !looks && through !== null && row?.unread) seeThread(thread, through);
  }, [connected, looks, thread, through, row?.unread]);
  const scroller = useRef<HTMLDivElement>(null);
  const title = row?.title ?? page?.page?.row.title ?? "";
  const box = useBotBar({ thread, agent: row?.agent ?? null, selection: page?.page?.selection ?? null, choice: page?.page?.choice });
  const face = <BotFace bot={bot} size="line" />;
  // What its sessions made, from the same row its title and replies come from: the listed row, else the page's own (a thread
  // opened by its address outside the latest rows), else the room's older rows.
  const made = row?.made;
  const looksUp = usePhone((s) => s.threadLooks?.thread === thread);
  // The desktop's foot: the thread opens at its newest line, follows a reply while read there, and keeps the place left; its
  // box goes while the thread's 볼 것 covers it, and the foot starts again on the box drawn when it comes back.
  const stick = useConversationFoot(scroller, `phone:${room ?? ""}:thread:${thread}`, !looksUp);
  // While its 볼 것 is up, a View its sessions opened, closed or looked at moves the row, and a connection that came back
  // may have missed it: the list is read again then, and only then, as `뷰 N` asked for the first read.
  const viewsKey = `${connected}|${(made?.outputs ?? []).map((output) => `${output.id}:${Number(output.seen)}`).join(" ")}`;
  const askedKey = useRef<string | null>(null);
  useEffect(() => {
    if (!looksUp) {
      askedKey.current = null;
      return;
    }
    if (askedKey.current === viewsKey) return;
    const first = askedKey.current === null;
    askedKey.current = viewsKey;
    if (!first && connected) openThreadLooks(thread);
  }, [connected, looksUp, thread, viewsKey]);
  // The tray over the box, the desktop room's own (`useThreadTray`): what the thread asks, the Views its sessions made not
  // looked at yet, opening full screen, and what its agent runs in the background; a session it started opens nothing here
  // (B40) but a mission's session it started, whose own ask the thread's line is, opens to be answered (mission-147), and a
  // mission's question opens its mission page, which has no card over the phone's box.
  const desk = useMemo(() => (page?.page ? deskPageOf(page.page, items) : null), [page?.page, items]);
  const trayHead = useMemo(() => (desk ? { item: desk.first.item, at_ms: desk.first.at_ms } : null), [desk]);
  const olderMore = page?.olderMore ?? page?.page?.more ?? false;
  const firstItem = items[0]?.id ?? null;
  const earlier = useCallback(() => { if (firstItem !== null) readThread(thread, firstItem); }, [thread, firstItem]);
  const lastItem = items.at(-1)?.id;
  const later = useCallback(() => { if (lastItem !== undefined) readLater(thread, lastItem); }, [thread, lastItem]);
  useThreadEdges(scroller, stick, items, olderMore, page?.page?.newer, earlier, later);
  const work = useMemo(() => threadRunningWork(row, NO_SESSIONS), [row]);
  const question = useMemo(() => {
    const asked = page?.page?.question ?? null;
    return asked && asked.pane_id && asked.ask.kind === "session" ? { ...asked, ask: { ...asked.ask, pane_id: asked.pane_id } } : asked;
  }, [page?.page?.question]);
  const trayLines = useThreadTray({ question, folds: false, held: page?.page?.held_question ?? null, head: trayHead, items: desk?.items ?? NO_DESK_ITEMS, more: olderMore, earlier, work, onSessionAsk: (pane) => openFoldedSession(pane, question?.device_id, question?.ask.kind === "session" ? question.ask.name : ""), onMission: openMission, onOpen: nothing, face: ROW_FACE });
  const views = useMemo(() => {
    const outputs = made?.outputs ?? [];
    return outputTrayViews(lookOutputs(outputs), (output) => {
      const view = outputs.find((one) => one.id === output.id);
      if (!view) throw new Error(`View ${output.id} is not one the thread lists`);
      openThreadLook(thread, view);
    });
  }, [made?.outputs, thread]);
  const tray = <ThreadAsks tucked={false} asks={trayLines.asks} onGo={trayLines.onGo} lit={trayLines.lit} gone={trayLines.gone} views={views} running={trayLines.running} />;
  const back = { label: t("common.back"), onClick: () => goBack(closeThread), tag: "thread" };
  if (page?.state === "gone") {
    return (
      <main data-phone-bot-thread={thread}>
        <PageHead back={back} title={<span className="break-keep whitespace-normal" data-phone-bot-page="gone">{t("desk.panel.gone")}</span>} />
      </main>
    );
  }
  if (looksUp) return <ThreadLooksPage thread={thread} title={title} opener={bot.name} />;
  return (
    <main className="flex h-full flex-col" data-phone-bot-thread={thread}>
      {row ? <ThreadHead
        size="phone"
        thread={thread}
        title={title}
        face={face}
        replies={row.replies}
        at={row.last_reply_at_unix_ms ?? row.last_at_unix_ms ?? row.at_unix_ms}
        workspace={null}
        made={made ? <ThreadMadeChips thread={thread} made={made} /> : null}
        files={null}
        onClose={back.onClick}
      /> : <PageHead back={back} lead={face} title={threadTabName(thread, title)} />}
      <ConnectionLine dim={dim} waiting={false} />
      <div ref={scroller} className={cn("min-h-0 flex-1 overflow-auto overscroll-contain", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {!page || page.state === "reading" ? (
          <p role="status" className="px-lg py-lg text-body text-muted-foreground" data-phone-bot-page="reading">{t("desk.panel.reading")}</p>
        ) : page.state === "failed" || !page.page ? (
          <ReadFailed text={t("desk.panel.readFailed")} tag="failed" thread={thread} />
        ) : (
          <div data-phone-bot-page="ok">
            {page.stale ? <ReadFailed text={t("mobile.bots.stale")} tag="stale" thread={thread} /> : null}
            <ThreadChat bot={bot} thread={thread} row={row ?? page.page.row} page={page.page} items={items} desk={desk!} olderMore={page.olderMore ?? page.page.more} olderReading={page.olderReading} olderFailed={page.olderFailed} goTo={trayLines.goTo} onGoEnd={trayLines.onGoEnd} />
          </div>
        )}
      </div>
      <AskRefusal thread={thread} />
      <BotBoxComposer tray={tray} box={{ kind: "reply", thread }} placeholder={t("desk.panel.reply")} label={t("desk.panel.replyLabel", { number: thread })} agent={row?.agent ?? null} bar={box.bar} sends={box.sends} context={page?.page?.context ?? null} />
    </main>
  );
}

/** `뷰 N` sits inside a press area of a touch target's height, as an agent's detail's chips do, so the row stays light. */
const VIEWS_PRESS = "-my-sm h-auto min-h-(--size-touch-target) max-w-full px-none py-none font-normal hover:bg-transparent";

/**
 * What the thread's sessions made, as the core decided it, in the head's second row in the pane head's order (`MadeParts`): `뷰 N`
 * with the 볼 것 mark, the desktop's face in the phone's chip, opening the thread's 볼 것; each mission the phone holds as the
 * desktop's chip (`MissionChipOf`) and the pull requests its PR list holds as the desktop's PR mark (`AgentPrMark`), at the phone's
 * size as the replies draw them, opening their pages. What the phone does not hold is not drawn, as it opens nothing.
 */
function ThreadMadeChips({ thread, made }: { thread: number; made: PhoneThreadMade }) {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const notices = usePhone((s) => s.notices ?? NO_NOTICES);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const views = made.outputs ?? [];
  const unseen = views.some((output) => !output.seen);
  const held = useMemo(() => (made.missions ?? []).flatMap((id) => missions?.find((one) => one.id === id) ?? []), [made.missions, missions]);
  const pulls = useMemo(() => (made.pulls ?? []).filter((pull) => prs?.some((pr) => pr.url === pull.url)), [made.pulls, prs]);
  const openPull = (pull: SessionPull) => {
    const pr = prs?.find((one) => one.url === pull.url);
    if (!pr) throw new Error(`pull request ${pull.url} is not one the phone holds`);
    openPrPage(pr.key);
  };
  return (
    <MadeParts
      views={views.length > 0 ? (
        <Button variant="ghost" className={VIEWS_PRESS} aria-label={unseen ? `${t("desk.views.chip", { count: views.length })}, ${t("desk.outputs.unseen")}` : t("desk.views.chip", { count: views.length })} data-phone-thread-views={views.length} data-phone-thread-views-unseen={unseen ? "true" : undefined} onClick={() => openThreadLooks(thread)}>
          <PhoneChip className="text-subtle-foreground">
            <ViewsChipFace count={views.length} unseen={unseen} icon="size-(--size-icon) shrink-0" />
          </PhoneChip>
        </Button>
      ) : null}
      work={held.map((mission) => <MissionChipOf key={mission.id} mission={mission} listed={missionListed(notices, mission.id)} lines={1} size="phone" onOpen={openMission} />)}
      pr={pulls.length > 0 ? <AgentPrMark agent={null} pulls={pulls} size="phone" onOpen={openPull} /> : null}
    />
  );
}

/**
 * A thread's 볼 것 (mission-135): the Views of what its sessions and its bot made, listed as an agent's detail lists its own
 * (`LooksList`), its back to the thread; a press opens one full screen (`LookViewer`), whose back is to the list. Hided reads
 * none while Hide Bot is off or for a thread it does not hold, which the page says.
 */
function ThreadLooksPage({ thread, title, opener }: { thread: number; title: string; opener: string }) {
  const { t } = useInterfaceTranslation();
  const shown = usePhone((s) => (s.threadLooks?.thread === thread ? s.threadLooks : null));
  if (!shown) return null;
  if (shown.look) {
    const viewing = shown.look;
    return (
      <main className="flex h-full flex-col" data-phone-thread-looks={thread}>
        <ViewingHead row={viewing.row} opener={opener} />
        <LookViewer row={viewing.row} content={viewing.content} refreshing={viewing.refreshing} />
      </main>
    );
  }
  return (
    <main className="flex h-full flex-col" data-phone-thread-looks={thread}>
      <PageHead back={{ label: threadTabName(thread, title), onClick: closeThreadLooks, tag: "thread" }} title={t("mobile.tab.looks")} data-phone-thread-looks-head={thread} />
      {shown.refused ? <p className="px-lg pt-md text-body text-muted-foreground" data-phone-thread-looks-refused="true">{t("mobile.look.refused")}</p> : <LooksList looks={shown.looks} />}
    </main>
  );
}

/**
 * A read of the open thread that failed, with a press to read it again: in place of the page when none was shown, else above
 * the page it left as it was.
 */
function ReadFailed({ text, tag, thread }: { text: string; tag: "failed" | "stale"; thread: number }) {
  const { t } = useInterfaceTranslation();
  const connected = usePhone((s) => s.connected);
  return (
    <div className={cn("flex items-center justify-between gap-md px-lg", tag === "failed" ? "py-lg" : "py-md")} data-phone-bot-page-failed={tag}>
      <p className="min-w-0 text-body text-warning">{text}</p>
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target) shrink-0 rounded-full" disabled={!connected} data-phone-bot-read-again="true" onClick={() => readThread(thread)}>
        {t("mobile.bots.readAgain")}
      </Button>
    </div>
  );
}

/** Why the core did not take an answer to the bot's card, under the thread until the card is answered again. */
function AskRefusal({ thread }: { thread: number }) {
  const { t } = useInterfaceTranslation();
  const refusal = usePhone((s) => (s.botRefusal?.box.startsWith(`ask:${thread}:`) ? s.botRefusal.code : null));
  if (!refusal) return null;
  return <p role="alert" className="shrink-0 px-lg pb-xs text-body text-destructive" data-phone-bot-card-refusal={refusal}>{botRefusalText(refusal, null, t)}</p>;
}

const NO_AGENTS: never[] = [];
const NO_SESSIONS: never[] = [];
const NO_DESK_ITEMS: never[] = [];
const nothing = () => undefined;
const NO_NOTICES = { items: [] };

/**
 * Where a reply's chips read their values on the phone (mission-135): the missions, the notice list, the automations and the rows
 * this phone holds, drawn in the desktop's chips at the phone's size (their cells and schedule left out, operator 2026-12-07); a `@` chip opens only another thread whose row the phone holds, and a session
 * opens nothing on the phone (B40).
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
};

/** A running turn that has written nothing yet, which the working line stands under. */
const NO_WORDS_YET: DeskLiveAnswer = { text: "", lines: [], cut: 0, mentions: [], missions: [] };

/** The thread's conversation, the desktop's `DeskChat` over the page the phone holds, its waiting replies under it. */
function ThreadChat({ bot, thread, row, page, items, desk, olderMore, olderReading, olderFailed, goTo, onGoEnd }: { bot: PhoneBot; thread: number; row: PhoneThreadRow; page: NonNullable<NonNullable<ReturnType<typeof usePhone.getState>["botPage"]>["page"]>; items: ReturnType<typeof pageItems>; desk: ReturnType<typeof deskPageOf>; olderMore: boolean; olderReading: boolean; olderFailed: boolean; goTo: { item: number; press: number } | null; onGoEnd: () => void }) {
  const { t } = useInterfaceTranslation();
  const connected = usePhone((s) => s.connected);
  const rows = usePhone((s) => s.bots?.rows);
  const olderRows = usePhone((s) => s.botRoomOlder?.rows);
  const bots = usePhone((s) => s.bots?.bots);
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
  const writer = useMemo(() => ({ face: { default: bot.default, name: bot.name, look: bot.look, photo: null }, name: bot.name, agent: page.row.agent }), [bot, page.row.agent]);
  // The desktop thread's working line at the foot, from the thread's row as the computer's frames carry it, as the desktop
  // draws it from its live row: `생각 중` while its agent works, Hide AI's line for the turn once it came (PRD
  // bot-thread-analysis B6, B22). The page's own row is as old as its last read, and a row's state moves without its
  // revision, so it would keep the state the reply was read in. The phone is sent no running turn's words, so the turn it
  // stands under is the desktop's before its first word (`NO_WORDS_YET`).
  const working = useMemo(() => threadTurnLine(null, row, row.state === "asking", null), [row]);
  // What the phone can open of what the words name: another thread of a bot it lists, a mission or an automation it holds.
  const onMention = (mention: DeskMention) => {
    if (mention.kind !== "thread") return;
    const number = Number(mention.id);
    const owner = [...(rows ?? []), ...(olderRows ?? [])].find((one) => one.number === number)?.bot;
    if (owner && bots?.some((one) => one.id === owner)) openThread(owner, number);
  };
  const actions: DeskChatActions = {
    onAsk: (card, text, way) => answerBot(thread, card, text, way === "choice" ? "choice" : "direct"),
    onCopy: copyOnPhone,
    onMention,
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
      return { sent, unreachable: view.unreachable || !connected, onOpen: () => openMission(mission.id), onResend: () => void answerMission(mission, { resend: true }, sent?.text ?? item.answer), onNow: () => void answerMissionNow(mission, item.key), failure };
    },
    onAutomation: (id) => (automations?.some((one) => one.id === id) ? openAutomation(id) : undefined),
    // A session the thread started has no row on the phone to open (B40): its start line has no press.
    onOpen: nothing,
    onAnswer: nothing,
    onCancel: nothing,
    onRequeue: nothing,
    onRetry: nothing,
  };
  const earlier = olderMore && items.length > 0 ? (
    <span className="flex flex-col items-center gap-xs">
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target) rounded-full" disabled={olderReading || !connected} data-phone-bot-earlier="true" onClick={() => readThread(thread, items[0]!.id)}>
        {t("desk.panel.earlier")}
      </Button>
      {olderFailed ? <span className="text-caption text-warning" data-phone-bot-earlier-failed="true">{t("mobile.bots.earlierFailed")}</span> : null}
    </span>
  ) : null;
  return (
    <>
      <ReplyChips.Provider value={PHONE_REPLY_CHIPS}>
        <DeskChat size="phone" items={desk.items} first={desk.first} jobs={desk.jobs} agents={NO_AGENTS} bot={writer} earlier={earlier} goTo={goTo} onGoEnd={onGoEnd} live={working ? NO_WORDS_YET : null} working={working} {...actions} />
      </ReplyChips.Provider>
      {missions?.filter((one) => one.status === "merge_wait" && one.conductor.thread?.thread === thread).map((one) => (
        <div key={one.id} className="px-lg pb-sm">
          <MissionMergeCard mission={one} onOpen={() => openMission(one.id)} />
        </div>
      ))}
      {page.queued.length > 0 ? (
        <ol className="flex min-w-0 flex-col pb-sm" data-phone-bot-queued={page.queued.length}>
          {page.queued.map((one, index) => {
            const author = openerOf(one);
            const grouped = index > 0 && authorKey(openerOf(page.queued[index - 1]!)) === authorKey(author);
            return (
              <li key={one.id} data-phone-bot-queued-id={one.id}>
                <ThreadMessage face={<AuthorFace author={author} />} name={<AuthorName author={author} />} at={null} grouped={grouped} ends={index === page.queued.length - 1} room={JOINED_ROOM} size="phone">
                  <DeskUserMessage text={one.text} mentions={[]} queued={{}} />
                </ThreadMessage>
              </li>
            );
          })}
        </ol>
      ) : null}
      {page.queued_cut ? <p className="px-lg pb-sm text-caption text-muted-foreground" data-phone-bot-queued-cut={page.queued_cut}>{t("mobile.bots.queuedCut", { count: page.queued_cut })}</p> : null}
    </>
  );
}
