// A Hide Bot thread on the phone (PRD Hide Bot 2 B36, B37, B40, B46, B49; operator 2026-12-07, mission-135): the
// desktop's own thread at the phone's size, its two-row head (`ThreadHead`) and its conversation (`DeskChat`), from the
// page the computer sends the phone (`botDesk.ts`), opened at its newest line and left where the operator read
// (`useConversationFoot`), and a box to reply. A session it names opens nothing on the phone (B40); a mission, an
// automation and another thread it names open their phone pages while the phone holds them. Read with `bot_thread`
// when it opens and again when its row moves; opening it reads its replies here and on the desktop.

import { useEffect, useMemo, useRef } from "react";
import { ThreadHead } from "../components/desk/desk-thread-panel";
import { DeskChat, DeskUserMessage, ReplyChips, type DeskChatActions } from "../components/desk/desk-chat";
import { AuthorFace, AuthorName } from "../components/desk/post-author";
import { JOINED_ROOM, ThreadMessage } from "../components/conversation/thread-message";
import { Button } from "../components/ui/button";
import type { DeskMention } from "../desk";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { useConversationFoot } from "../useConversationFoot";
import { goBack } from "./connection";
import { BotBoxComposer, botRefusalText, useBotBar } from "./BotBox";
import { BotFace } from "./BotFace";
import { usePhoneReplyChips } from "./botChips";
import { deskPageOf } from "./botDesk";
import { answerBot, openThreadPage, pageItems, readThread, seeThread, viewThread } from "./botThreads";
import { ConnectionLine } from "./OfflineText";
import { copyOnPhone } from "./parts";
import type { PhoneBot } from "./protocol";
import { closeThread, openAutomation, openMission, openThread, usePhone } from "./store";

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
  const through = page?.page ? Math.max(page.page.head.item, ...items.map((item) => item.id)) : null;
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
  // The desktop's foot: the thread opens at its newest line, follows a reply while read there, and keeps the place left.
  useConversationFoot(scroller, `phone:${room ?? ""}:thread:${thread}`, page?.page ?? null);
  const title = row?.title ?? page?.page?.row.title ?? "";
  const box = useBotBar({ thread, agent: row?.agent ?? null, selection: page?.page?.selection ?? null });
  const face = <BotFace bot={bot} size="line" />;
  return (
    <main className="flex h-full flex-col" data-phone-bot-thread={thread}>
      <ThreadHead
        size="phone"
        thread={thread}
        title={title}
        face={face}
        replies={row?.replies ?? 0}
        at={row?.last_reply_at_unix_ms ?? row?.last_at_unix_ms ?? row?.at_unix_ms ?? 0}
        workspace={null}
        made={null}
        files={null}
        onClose={() => goBack(closeThread)}
      />
      <ConnectionLine dim={dim} waiting={false} />
      <div ref={scroller} className={cn("min-h-0 flex-1 overflow-auto overscroll-contain px-md", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {!page || page.state === "reading" ? (
          <p role="status" className="py-lg text-body text-muted-foreground" data-phone-bot-page="reading">{t("desk.panel.reading")}</p>
        ) : page.state === "gone" ? (
          <p className="py-lg text-body text-muted-foreground" data-phone-bot-page="gone">{t("desk.panel.gone")}</p>
        ) : page.state === "failed" || !page.page ? (
          <ReadFailed text={t("desk.panel.readFailed")} tag="failed" thread={thread} />
        ) : (
          <div data-phone-bot-page="ok">
            {page.stale ? <ReadFailed text={t("mobile.bots.stale")} tag="stale" thread={thread} /> : null}
            <ThreadChat bot={bot} thread={thread} page={page.page} items={items} olderMore={page.olderMore ?? page.page.more} olderReading={page.olderReading} olderFailed={page.olderFailed} />
          </div>
        )}
      </div>
      <AskRefusal thread={thread} />
      <BotBoxComposer box={{ kind: "reply", thread }} placeholder={t("desk.panel.reply")} label={t("desk.panel.replyLabel", { number: thread })} agent={row?.agent ?? null} bar={box.bar} sends={box.sends} context={page?.page?.context ?? null} />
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
    <div className={cn("flex items-center justify-between gap-md", tag === "failed" ? "py-lg" : "py-md")} data-phone-bot-page-failed={tag}>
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
const nothing = () => undefined;

/** The thread's conversation, the desktop's `DeskChat` over the page the phone holds, its waiting replies under it. */
function ThreadChat({ bot, thread, page, items, olderMore, olderReading, olderFailed }: { bot: PhoneBot; thread: number; page: NonNullable<NonNullable<ReturnType<typeof usePhone.getState>["botPage"]>["page"]>; items: ReturnType<typeof pageItems>; olderMore: boolean; olderReading: boolean; olderFailed: boolean }) {
  const { t } = useInterfaceTranslation();
  const connected = usePhone((s) => s.connected);
  const rows = usePhone((s) => s.bots?.rows);
  const olderRows = usePhone((s) => s.botRoomOlder?.rows);
  const bots = usePhone((s) => s.bots?.bots);
  const chips = usePhoneReplyChips();
  const missions = usePhone((s) => s.missions);
  const automations = usePhone((s) => s.automations);
  const desk = useMemo(() => deskPageOf(page, items), [page, items]);
  const writer = useMemo(() => ({ face: { default: bot.default, name: bot.name, look: bot.look, photo: null }, name: bot.name, agent: page.row.agent }), [bot, page.row.agent]);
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
      <ReplyChips.Provider value={chips}>
        <DeskChat size="phone" items={desk.items} first={desk.first} jobs={desk.jobs} agents={NO_AGENTS} bot={writer} earlier={earlier} {...actions} />
      </ReplyChips.Provider>
      {page.queued.length > 0 ? (
        <ol className="flex min-w-0 flex-col pb-sm" data-phone-bot-queued={page.queued.length}>
          {page.queued.map((one, index) => (
            <li key={one.id} data-phone-bot-queued-id={one.id}>
              <ThreadMessage face={<AuthorFace author={null} />} name={<AuthorName author={null} />} at={null} grouped={index > 0} ends={index === page.queued.length - 1} room={JOINED_ROOM}>
                <DeskUserMessage text={one.text} mentions={[]} queued={{}} />
              </ThreadMessage>
            </li>
          ))}
        </ol>
      ) : null}
      {page.queued_cut ? <p className="pb-sm text-caption text-muted-foreground" data-phone-bot-queued-cut={page.queued_cut}>{t("mobile.bots.queuedCut", { count: page.queued_cut })}</p> : null}
    </>
  );
}
