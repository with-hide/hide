// A Hide Bot thread on the phone (PRD Hide Bot 2 B36, B37, B40, B46, B49;
// Doop P3): its first post, the replies with the sessions and missions they
// name, the letters and answers its sessions traded, the bot's question card
// with its choices and `직접 답하기`, and a box to reply. It is only the thread
// (D-45): no chip strip, no session tab and no `세션으로 가기`; a session is
// its name and mark, and a mission a reply names opens the phone's mission
// page. Read with `bot_thread` when it opens and again when its row moves;
// opening it reads its replies here and on the desktop.

import { goBack } from "./connection";
import { CornerDownRightIcon, MailIcon, PlusIcon, RepeatIcon } from "lucide-react";
import { TurnEndLine } from "../components/conversation/turn-end-line";
import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { AgentMark } from "../AgentMark";
import { agentProductName } from "../agentAdapters";
import { SessionEndLine } from "../components/conversation/session-end-line";
import { RailProgress } from "../components/conversation/rail";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { answeredLine, DESK_ANSWER_MAX, markedMention, markedMission, sessionEnd, textMentions } from "../desk";
import { formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { AuthorFace, AuthorName, namedAuthor } from "../components/desk/post-author";
import { BOT_ASK_FRAME, BotAskFold, connectionAnswer } from "../components/desk/bot-ask-card";
import { MissionChipFace, TONE_TEXT } from "../components/mission-tone";
import { chipWords, missionStalled, missionToneOf } from "../missions";
import { BotBoxComposer, botRefusalText } from "./BotBox";
import { missionEntries } from "./missionModel";
import { PhoneChip } from "./parts";
import { BotFace } from "./BotFace";
import { boxKey, openThreadPage, pageItems, readThread, sendBot, seeThread, viewThread } from "./botThreads";
import { renderMarkdown, type InlinePart } from "./markdown";
import { OPERATOR_BUBBLE } from "./messages";
import { ConnectionLine } from "./OfflineText";
import { PageHead } from "./layout";
import type { PhoneBot, PhoneItem, PhoneSession, PhoneThreadPage } from "./protocol";
import { closeThread, openAutomation, openMission, openThread, setBotDraft, usePhone } from "./store";
import { LETTER_ARROW } from "../components/letter-mark";
import { MarkedWords } from "../components/desk/desk-chat";

type T = ReturnType<typeof useInterfaceTranslation>["t"];
type BotReply = Extract<PhoneItem, { kind: "reply" }>;

/** Keep an explanation next to the question or other item it preceded on the desktop. When
 * that item is on an older page, show the words before the reply itself until it is loaded. */
function progressBefore(items: readonly PhoneItem[]) {
  const shown = new Set(items.map((item) => item.id));
  const progress = new Map<number, { reply: BotReply; lines: string[] }[]>();
  for (const item of items) {
    if (item.kind !== "reply") continue;
    for (const line of item.progress ?? []) {
      const anchor: number = line.before !== undefined && shown.has(line.before) ? line.before : item.id;
      const groups = progress.get(anchor) ?? [];
      const last = groups.at(-1);
      if (last?.reply === item) last.lines.push(line.text);
      else groups.push({ reply: item, lines: [line.text] });
      progress.set(anchor, groups);
    }
  }
  return progress;
}

/** How near the end, in pixels, still counts as reading the newest line. */
const AT_END_SLACK = 48;

export function BotThread({ bot, thread }: { bot: PhoneBot; thread: number }) {
  const { t } = useInterfaceTranslation();
  const listed = usePhone((s) => s.bots?.rows.find((row) => row.number === thread) ?? null);
  const older = usePhone((s) => s.botRoomOlder?.rows.find((row) => row.number === thread) ?? null);
  const asked = usePhone((s) => s.bots?.asks?.some((ask) => ask.thread === thread) ?? false);
  const page = usePhone((s) => (s.botPage?.thread === thread ? s.botPage : null));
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
  const items = page ? pageItems(page) : [];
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
  const placed = useRef(false);
  // Whether the reader is at the newest line, so a reply that comes in follows into sight (as the desktop's thread does).
  const atEnd = useRef(true);
  const newest = items.at(-1)?.id ?? null;
  useEffect(() => {
    const box = scroller.current;
    if (box && placed.current && atEnd.current) box.scrollTop = box.scrollHeight;
  }, [newest, page?.page?.queued.length]);
  // The first page opens at its waiting card, else at its newest line (B37).
  useEffect(() => {
    const box = scroller.current;
    if (!box || placed.current || !page?.page) return;
    placed.current = true;
    const card = box.querySelector<HTMLElement>("[data-phone-bot-card=waiting]");
    if (card) card.scrollIntoView({ block: "center" });
    else box.scrollTop = box.scrollHeight;
  }, [page?.page]);
  const title = row?.title ?? page?.page?.row.title ?? "";
  return (
    <main className="flex h-full flex-col" data-phone-bot-thread={thread}>
      <PageHead
        back={{ label: t("common.back"), onClick: () => goBack(closeThread), tag: "bot" }}
        lead={<>{row?.state === "asking" ? <StatusMark mark={row.mark} read={row.mark_read} /> : null}<BotFace bot={bot} size="line" /></>}
        // One line, as every page's head: the whole first post is the page's first line below.
        title={<span className="block truncate" data-phone-bot-thread-title="true">{title}</span>}
        line={bot.name}
      />
      <ConnectionLine dim={dim} waiting={false} />
      <div
        ref={scroller}
        onScroll={(event) => {
          const box = event.currentTarget;
          atEnd.current = box.scrollHeight - box.scrollTop - box.clientHeight < AT_END_SLACK;
        }}
        className={cn("min-h-0 flex-1 overflow-auto overscroll-contain px-lg py-md", dim && "opacity-(--opacity-dimmed)")}
        aria-busy={dim}
      >
        {!page || page.state === "reading" ? (
          <p role="status" className="py-lg text-body text-muted-foreground" data-phone-bot-page="reading">{t("desk.panel.reading")}</p>
        ) : page.state === "gone" ? (
          <p className="py-lg text-body text-muted-foreground" data-phone-bot-page="gone">{t("desk.panel.gone")}</p>
        ) : page.state === "failed" || !page.page ? (
          <ReadFailed text={t("desk.panel.readFailed")} tag="failed" thread={thread} />
        ) : (
          <>
            {page.stale ? <ReadFailed text={t("mobile.bots.stale")} tag="stale" thread={thread} /> : null}
            <ThreadBody bot={bot} page={page.page} items={items} olderMore={page.olderMore ?? page.page.more} olderReading={page.olderReading} olderFailed={page.olderFailed} thread={thread} />
          </>
        )}
      </div>
      <BotBoxComposer box={{ kind: "reply", thread }} placeholder={t("desk.panel.reply")} label={t("desk.panel.replyLabel", { number: thread })} agent={row?.agent ?? null} context={page?.page?.context ?? null} />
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
    <div className={cn("flex items-center justify-between gap-md", tag === "failed" ? "py-lg" : "pb-md")} data-phone-bot-page-failed={tag}>
      <p className="min-w-0 text-body text-warning">{text}</p>
      <Button variant="outline" size="sm" className="min-h-(--size-touch-target) shrink-0 rounded-full" disabled={!connected} data-phone-bot-read-again="true" onClick={() => readThread(thread)}>
        {t("mobile.bots.readAgain")}
      </Button>
    </div>
  );
}

function ThreadBody({ bot, page, items, olderMore, olderReading, olderFailed, thread }: { bot: PhoneBot; page: PhoneThreadPage; items: PhoneItem[]; olderMore: boolean; olderReading: boolean; olderFailed: boolean; thread: number }) {
  const { t } = useInterfaceTranslation();
  const connected = usePhone((s) => s.connected);
  const progress = useMemo(() => progressBefore(items), [items]);
  return (
    <div className="flex min-w-0 flex-col gap-md" data-phone-bot-page="ok">
      <Mine text={page.head.text} truncated={page.head.truncated === true} files={page.head.files} at={page.head.at_unix_ms} automation={page.row.automation} connection={page.row.connection} />
      {olderMore && items.length > 0 ? (
        <div className="flex flex-col items-center gap-xs">
          <Button variant="outline" size="sm" className="min-h-(--size-touch-target) rounded-full" disabled={olderReading || !connected} data-phone-bot-earlier="true" onClick={() => readThread(thread, items[0]!.id)}>
            {t("desk.panel.earlier")}
          </Button>
          {olderFailed ? <p className="text-caption text-warning" data-phone-bot-earlier-failed="true">{t("mobile.bots.earlierFailed")}</p> : null}
        </div>
      ) : null}
      {items.map((item) => (
        <Fragment key={item.id}>
          {progress.get(item.id)?.map(({ reply, lines }) => <ReplyProgress key={reply.id} item={reply} lines={lines} />)}
          <Item item={item} bot={bot} thread={thread} />
        </Fragment>
      ))}
      {page.queued.map((queued) => (
        <div key={`queued-${queued.id}`} className="flex flex-col items-end gap-xxs opacity-(--opacity-secondary)" data-phone-bot-queued={queued.id}>
          <p className={OPERATOR_BUBBLE}>{queued.text}</p>
          <span className="text-caption text-muted-foreground">{t("desk.panel.queuedBubble")}</span>
        </div>
      ))}
      {page.queued_cut ? <p className="self-end text-caption text-muted-foreground" data-phone-bot-queued-cut={page.queued_cut}>{t("mobile.bots.queuedCut", { count: page.queued_cut })}</p> : null}
    </div>
  );
}

/** The operator's words: a bubble at the right, its files by name, its time under it. */
/** `truncated`: the words were cut on the computer to fit the phone, as the agent conversation cuts a long message. */
/**
 * The operator's post, or one an automation or an outside connection wrote, which names it above its words (PRD
 * bot-automation B9, B20; external-connections B11): an automation by its repeat mark and name, a connection by its
 * letter face, its name and `외부 연결`, as the desktop's thread names them.
 */
function Mine({ text, truncated = false, files, at, automation, connection }: { text: string; truncated?: boolean; files: string[]; at: number; automation?: string; connection?: string }) {
  const { t, i18n } = useInterfaceTranslation();
  const author = namedAuthor({ automation, connection });
  return (
    <div className="flex flex-col items-end gap-xxs" data-phone-bot-item="user">
      {author ? (
        <span className="flex max-w-5/6 min-w-0 items-center gap-xs text-caption text-muted-foreground" data-phone-bot-automation-post={automation !== undefined ? "true" : undefined} data-phone-bot-connection-post={connection}>
          <AuthorFace author={author} size="row" />
          <span className="min-w-0 font-medium text-foreground"><AuthorName author={author} /></span>
        </span>
      ) : null}
      <p className={OPERATOR_BUBBLE}><MarkedWords words={text} /></p>
      {truncated ? <p className="text-caption text-muted-foreground" data-phone-bot-truncated="true">{t("mobile.truncated")}</p> : null}
      {files.length > 0 ? <p className="max-w-5/6 truncate text-caption text-muted-foreground">{files.join(" · ")}</p> : null}
      <span className="text-caption text-muted-foreground">{clock(i18n.language, at)}</span>
    </div>
  );
}

function clock(language: string, at: number): string {
  return formatDateTime(requireInterfaceLanguage(language), at, { hour: "2-digit", minute: "2-digit", hour12: false });
}

/** A session a line names: its mark, its agent and its name, which opens nothing on the phone (B40). */
function SessionName({ name, agent = null, mark = null }: { name: string; agent?: string | null; mark?: PhoneSession["mark"] }) {
  return (
    <span className="inline-flex min-w-0 max-w-full items-center gap-xxs align-middle text-primary" data-phone-bot-session={name}>
      {mark ? <StatusMark mark={mark} /> : null}
      {agent ? <AgentMark kind={agent} className="size-(--size-icon)" /> : null}
      <span className="min-w-0 truncate">{name}</span>
    </span>
  );
}

/**
 * A mission a reply names (B49): the phone's mission chip with its title, as the desktop's reply draws it, which opens the
 * phone's page of it while this phone holds it; else its title alone.
 */
/** An automation a reply names (PRD bot-automation B7, B20): its chip, pressed to open it on the automations tab; its name while the phone holds none of that id. */
function AutomationName({ id, name }: { id: string; name: string }) {
  const { t } = useInterfaceTranslation();
  const held = usePhone((s) => s.automations?.some((one) => one.id === id) === true);
  if (!held) return <span className="font-medium" data-phone-bot-automation={id}>{name}</span>;
  return (
    <Button variant="ghost" className="-my-sm inline-flex h-auto min-h-(--size-touch-target) max-w-full px-none py-none align-middle font-normal hover:bg-transparent" aria-label={t("mobile.bots.automation", { name })} data-phone-bot-automation={id} onClick={() => openAutomation(id)}>
      <PhoneChip className="text-subtle-foreground">
        <RepeatIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
        <span className="min-w-0 truncate text-foreground">{name}</span>
      </PhoneChip>
    </Button>
  );
}

/**
 * A thread a reply names (`@thread(<n> <title>)`, mission-132): the desktop's thread chip at the phone's size, its bot's
 * face, `#n` and its title, which opens the thread while this phone holds its row; else its words, as a mission's name.
 */
function ThreadName({ number, title }: { number: number; title: string }) {
  const { t } = useInterfaceTranslation();
  const owner = usePhone((s) => (s.bots?.rows.find((row) => row.number === number) ?? s.botRoomOlder?.rows.find((row) => row.number === number))?.bot ?? null);
  const bot = usePhone((s) => (owner === null ? null : (s.bots?.bots.find((one) => one.id === owner) ?? null)));
  const words = title ? `#${number} ${title}` : `#${number}`;
  if (!bot) return <span className="font-medium" data-phone-bot-thread={number}>{words}</span>;
  return (
    <Button variant="ghost" className="-my-sm inline-flex h-auto min-h-(--size-touch-target) max-w-full px-none py-none align-middle font-normal hover:bg-transparent" aria-label={t("desk.mention.open", { name: words })} data-phone-bot-thread={number} onClick={() => openThread(bot.id, number)}>
      <PhoneChip className="text-mention-session">
        <BotFace bot={bot} size="line" />
        <span className="min-w-0 truncate">{words}</span>
      </PhoneChip>
    </Button>
  );
}

function MissionName({ id, title }: { id: string; title: string }) {
  const { t } = useInterfaceTranslation();
  const mission = usePhone((s) => s.missions?.find((one) => one.id === id) ?? null);
  const notices = usePhone((s) => s.notices);
  if (!mission) return <span className="font-medium" data-phone-bot-mission={id}>{title}</span>;
  const turn = (missionEntries([mission], notices)[0]?.turn.length ?? 0) > 0;
  return (
    <Button variant="ghost" className="-my-sm inline-flex h-auto min-h-(--size-touch-target) max-w-full px-none py-none align-middle font-normal hover:bg-transparent" aria-label={t("mobile.bots.mission", { title })} data-phone-bot-mission={id} onClick={() => openMission(id)}>
      <PhoneChip className={TONE_TEXT[missionToneOf(mission.status, turn, missionStalled(mission))]}>
        <MissionChipFace turn={turn} delay={false} status={mission.status} counts={chipWords(mission).counts} icon="size-(--size-icon)" />
        <span className="min-w-0 truncate text-foreground">{title}</span>
      </PhoneChip>
    </Button>
  );
}

function Item({ item, bot, thread }: { item: PhoneItem; bot: PhoneBot; thread: number }) {
  const { t, i18n } = useInterfaceTranslation();
  switch (item.kind) {
    case "user":
      return <Mine text={item.text} truncated={item.truncated === true} files={item.files} at={item.at_ms} connection={item.connection} />;
    case "reply":
      return <Reply item={item} language={i18n.language} t={t} />;
    case "letter":
    case "handed":
      return (
        <p className="flex min-w-0 items-center gap-xs text-body text-muted-foreground" data-phone-bot-item={item.kind}>
          <MailIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
          {/* The arrows every letter line draws: the bot got a session's letter, it handed one on. */}
          <span aria-hidden="true" className="shrink-0" data-letter-arrow="true">{LETTER_ARROW[item.kind === "letter" ? "received" : "sent"]}</span>
          <SessionName name={item.name} agent={item.agent_kind} />
          <span aria-hidden="true">·</span>
          <span className="min-w-0 truncate text-foreground">{item.line}</span>
        </p>
      );
    case "answered": {
      const line = answeredLine(item);
      if (!line) return null;
      return (
        <p className="flex min-w-0 items-center gap-xs text-body text-muted-foreground" data-phone-bot-item="answered">
          <CornerDownRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
          <SessionName name={item.name} />
          <span className="shrink-0">{t("desk.botAnswered")}</span>
          <span aria-hidden="true">·</span>
          <span className="min-w-0 truncate text-foreground">{"words" in line ? line.words : t(`desk.answered.${line.answer}`)}</span>
        </p>
      );
    }
    case "session_end":
      return (
        <div data-phone-bot-item="session_end">
          <SessionEndLine end={sessionEnd({ name: item.name, mark: null, agent_kind: null }, item.end, item.at_ms)} />
        </div>
      );
    case "job":
      return item.title ? (
        <p className="flex min-w-0 items-center gap-xs text-body text-muted-foreground" data-phone-bot-item="job">
          <PlusIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
          <span className="shrink-0">{t("desk.part.spawned")}</span>
          <SessionName name={item.title} agent={item.agent_kind} mark={item.mark} />
        </p>
      ) : null;
    case "ask":
      return <AskCard item={item} bot={bot} thread={thread} />;
    case "approval":
      // The bot's own agent asks to run something: answered at the desktop's card, which shows what it runs whole.
      return item.state === "waiting" ? (
        <p className="rounded-lg border border-warning/50 px-md py-sm text-body text-foreground" data-phone-bot-item="approval">
          {t("mobile.bots.approval", { card: t(`desk.approval.card.${item.card}`) })}
        </p>
      ) : null;
    case "notice":
      return NOTICES.has(item.notice) ? (
        <p className="text-body text-muted-foreground" data-phone-bot-item="notice" data-phone-bot-notice={item.notice}>
          {t(`desk.notice.${item.notice}`, { agent: item.agent ? agentProductName(item.agent) : "" })}
        </p>
      ) : null;
    default:
      // A kind a later computer adds is passed by.
      return null;
  }
}

/** The notices the phone words; another stays on the desktop. */
const NOTICES: ReadonlySet<string> = new Set(["preparing", "host_stopped", "resume_failed", "turn_failed", "attachments_gone", "command_left_out"]);

/** The chips a reply's words `text` (its answer, else its progress lines) draw: its sessions, missions, automations and threads. */
function replyParts(item: BotReply, text: string = item.text): InlinePart[] {
  return [
    ...item.sessions.map((session) => ({ token: `@session(${session.pane_id} ${session.name})`, node: <SessionName name={session.name} agent={session.agent_kind} mark={session.mark} /> })),
    ...item.missions.map((mission) => ({ token: markedMission(mission), node: <MissionName id={mission.id} title={mission.title} /> })),
    ...(item.automations ?? []).map((automation) => ({ token: `@automation(${automation.id} ${automation.name})`, node: <AutomationName id={automation.id} name={automation.name} /> })),
    // The threads its words name, read from the words as the desktop reads them (`textMentions`).
    ...textMentions(text, []).filter((mention) => mention.kind === "thread").map((mention) => ({ token: markedMention(mention), node: <ThreadName number={Number(mention.id)} title={mention.name} /> })),
  ];
}

function ReplyProgress({ item, lines }: { item: BotReply; lines: readonly string[] }) {
  const parts = replyParts(item, lines.join("\n"));
  return (
    <div className="min-w-0" data-phone-bot-progress={item.id}>
      {lines.map((text, index) => (
        <RailProgress key={index} link={{ above: index > 0, below: index + 1 < lines.length }}>
          <div className="min-w-0 space-y-sm break-keep wrap-anywhere">{renderMarkdown(text, { parts })}</div>
        </RailProgress>
      ))}
    </div>
  );
}

function Reply({ item, language, t }: { item: BotReply; language: string; t: T }) {
  const truncated = item.truncated || item.progress_cut;
  const commandFinished = item.command_finished ?? (item.state === "done" && !truncated && !item.progress?.length);
  const stopped = item.state === "stopped";
  if (!item.text && !commandFinished && !truncated && !stopped) return null;
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-phone-bot-item="reply" data-phone-bot-reply={item.state}>
      {item.text ? <div className="min-w-0 space-y-sm break-keep text-body text-foreground wrap-anywhere">{renderMarkdown(item.text, { parts: replyParts(item) })}</div> : commandFinished ? <p className="text-body text-subtle-foreground">{t("desk.reply.commandDone")}</p> : null}
      {truncated ? <p className="text-body text-muted-foreground" data-phone-bot-truncated="true">{t("mobile.truncated")}</p> : null}
      <span className="text-caption text-muted-foreground">{clock(language, item.at_ms)}</span>
      {/* Where the turn was stopped or its program ended: the desktop's end line, with nothing to unfold, as the phone opens no run. */}
      {item.end ? <TurnEndLine reason={item.end.reason} workedMs={item.end.worked_ms} /> : null}
    </div>
  );
}

/**
 * The bot's question (Doop P3, B18, B46): who asks, the question, its choices with `답하기`, and `직접 답하기`, whose words go
 * through the bot as a choice does. Answered or replaced, it folds to one line. The answer is the thread's reply naming the card,
 * so one answered on the desktop answers nothing here; a refusal is said under it and it can be answered again.
 */
function AskCard({ item, bot, thread }: { item: Extract<PhoneItem, { kind: "ask" }>; bot: PhoneBot; thread: number }) {
  const { t } = useInterfaceTranslation();
  const [picked, setPicked] = useState<string | null>(null);
  const [own, setOwn] = useState<boolean>(item.choices.length === 0);
  // Opened by its press, the field takes the focus the vanished press had; a card with no choices opens it without taking it.
  const [pressed, setPressed] = useState(false);
  const connected = usePhone((s) => s.connected);
  const choiceBox = boxKey({ kind: "answer", thread, ask: item.id, way: "choice" });
  const sending = usePhone((s) => s.botSending?.box === choiceBox);
  const busy = usePhone((s) => s.botSending !== null);
  const refusal = usePhone((s) => (s.botRefusal?.box === choiceBox ? s.botRefusal.code : null));
  const ownWords = usePhone((s) => s.botDrafts[choiceBox] ?? "");
  // The desktop's fold: the question, since the answer is the post right after it.
  if (item.answer || item.replaced) return <BotAskFold answered={Boolean(item.answer)} question={item.question} size="touch" by={connectionAnswer(item.answer)} data-phone-bot-card={item.answer ? "answered" : "replaced"} />;
  const answer = (text: string, way: "choice" | "direct") => {
    const words = text.trim();
    if (!words) return;
    // Both ways leave from one box, so a refusal of either shows under the card; the words typed stay until the core took them.
    if (way === "direct") setBotDraft(choiceBox, text);
    sendBot({ kind: "answer", thread, ask: item.id, way }, way === "direct" ? text : words);
  };
  const disabled = !connected || busy;
  // Headed with the asking bot's name, as the desktop's card is; the session it asks about follows it.
  const title = t("desk.botAsk.titleBy", { name: bot.name });
  return (
    <section className={cn(BOT_ASK_FRAME, "gap-sm rounded-xl bg-card px-lg py-md")} aria-label={title} data-phone-bot-card="waiting" data-phone-bot-card-id={item.id}>
      <p className="flex min-w-0 flex-wrap items-baseline gap-x-sm text-body">
        <span className="font-semibold text-warning">{t("desk.botAsk.kind")}</span>
        <span className="min-w-0 font-medium text-foreground" data-phone-bot-card-title="true">{title}</span>
        {item.session ? <span className="min-w-0 truncate text-muted-foreground" data-phone-bot-card-session="true">{item.session}</span> : null}
      </p>
      <p className="whitespace-pre-wrap break-keep text-headline font-semibold wrap-anywhere" data-phone-bot-question="true">{item.question}</p>
      {item.choices.length > 0 ? (
        <>
          <RadioGroup value={picked ?? ""} onValueChange={setPicked} disabled={disabled} className="gap-xs" aria-label={item.question}>
            {item.choices.map((choice, at) => (
              <label key={at} className={cn("flex min-h-(--size-touch-target) min-w-0 cursor-pointer items-center gap-sm rounded-md border px-md py-sm text-body", picked === String(at) ? "border-primary bg-accent" : "border-border")}>
                <RadioGroupItem value={String(at)} className="shrink-0" data-phone-bot-choice={at} />
                <span className="min-w-0 flex-1 break-keep wrap-anywhere">{choice}</span>
              </label>
            ))}
          </RadioGroup>
          <div className="flex min-w-0 flex-wrap items-center justify-end gap-sm">
            {!own ? <Button variant="text" className="min-h-(--size-touch-target)" disabled={disabled} data-phone-bot-own-open="true" onClick={() => { setPressed(true); setOwn(true); }}>{t("desk.botAsk.own")}</Button> : null}
            <Button className="min-h-(--size-touch-target)" disabled={disabled || picked === null} data-phone-bot-answer={sending ? "sending" : "true"} onClick={() => picked !== null && answer(item.choices[Number(picked)]!, "choice")}>
              {t("desk.job.answer")}
            </Button>
          </div>
        </>
      ) : null}
      {own ? (
        <form className="flex min-w-0 items-center gap-xs" onSubmit={(event) => { event.preventDefault(); answer(ownWords, "direct"); }}>
          <Input
            autoFocus={pressed}
            value={ownWords}
            maxLength={DESK_ANSWER_MAX}
            disabled={!connected}
            placeholder={t("desk.botAsk.ownPlaceholder")}
            aria-label={t("desk.botAsk.ownLabel")}
            data-phone-bot-own="true"
            enterKeyHint="send"
            className="h-(--size-touch-target) min-w-0 flex-1 text-title"
            onChange={(event) => setBotDraft(choiceBox, event.target.value)}
          />
          <Button type="submit" variant="secondary" className="min-h-(--size-touch-target)" disabled={disabled || !ownWords.trim()} data-phone-bot-own-send="true">{t("desk.botAsk.send")}</Button>
        </form>
      ) : null}
      {sending ? <p role="status" className="text-body text-muted-foreground">{t("mobile.bots.answering")}</p> : null}
      {refusal ? <p role="alert" className="text-body text-destructive" data-phone-bot-card-refusal={refusal}>{botRefusalText(refusal, null, t)}</p> : null}
    </section>
  );
}
