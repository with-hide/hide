import { ChevronDownIcon, ChevronUpIcon, CopyIcon, CornerDownLeftIcon, FilePenIcon, FileSearchIcon, HouseIcon, LockIcon, MicIcon, ShieldIcon, SlidersHorizontalIcon, SquareTerminalIcon, TerminalIcon } from "lucide-react";
import { createContext, Fragment, memo, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type LiHTMLAttributes, type ReactNode, type Ref, type RefObject } from "react";
import { sameData, useSteady } from "../../steady";
import { BotFace, HideBotFace, type DeskBotFaceOf } from "../bot-mark";
import { AuthorFace, AuthorName, authorKey, authorMine, postName, type PostAuthor } from "./post-author";
import type { ApprovalButton, ApprovalWord, DeskAgent, DeskApproval, DeskItem, DeskJob, DeskMention, DeskMissionMention, DeskNoticeKind, ThreadTurnLine, DeskQueuedMessage, DeskSessionRef, DeskTurnLine, DeskCompaction } from "../../desk";
import { answeredLine, approvalButtons, mentionWords, chipMention, deskSessionEnd, DESK_REFUSAL_MAX, failureReason, handedSession, letterKindOf, markedMention, markedMission, mentionParts, namedMention, refuses, textMentions, unquotedMentions } from "../../desk";
import { sentAttachment, type SentAttachment } from "../../deskComposer";
import { splitQuote, type SentQuote } from "../../deskQuote";
import { EntryContextMenu } from "../entry-menu";
import { fileEntries, PostMenu, PostTools, QuoteBlock, type DeskPostMenu, type FileAction, type PostAction, type QuotedPost } from "./post-menu";
import { useInterfaceTranslation } from "../../i18n/client";
import type { AskWay } from "../../deskThreadCall";
import type { DeskAttachment, DeskAutomationMention, DeskDeviceBot, DeskSessionChip, InputQueueFailure } from "../../snapshot";
import { AutomationMentionChip, type MentionedAutomation } from "./glance-automations";
import type { MessageKey } from "../../i18n/catalogs";
import { composingKey } from "../../keys";
import { cn } from "../../lib/utils";
import { MarkdownText, type MarkdownChip } from "../../MarkdownText";
import { LitStretch, type MarkdownMark } from "../lit-stretch";
import { WebLink, wordsLinks, type WordsLink } from "../../mobile/markdown";
import type { CopyText } from "../human-turn-copy";
import { PROJECT_EXAMPLES, START_EXAMPLES } from "../../deskExamples";
import { MentionChip } from "../mention-chip";
import { MissionChipOf, type ChipMission, type ChipSize } from "../mission-chip";
import { useMissionListed } from "../../notices";
import { useShellStore } from "../../store";
import { localDeviceId } from "../../snapshot";
import type { AnswerPlace, FoundAnswerPath } from "../../answerPaths";
import { AnswerFolders, useFilePathChips } from "./file-path-chip";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { Kbd } from "../ui/kbd";
import { QUEUE_FAILURE } from "./queue-group";
import { Input } from "../ui/input";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { agentProductName } from "../../agentAdapters";
import { limitStands, limitWords } from "../../deskLimit";
import { markdownPlainText } from "../../markdownPlain";
import { useMinuteClock } from "../elapsed";
import { StartTrail, type DeskJobCardActions } from "./desk-job-card";
import { SessionChip, sessionTarget, useSessionChipBridge, useSessionFacts } from "./session-chip";
import { SentAttachments } from "./desk-composer";
import { messagePictures, PicturePreview, useOpenPicture } from "../conversation/image-preview";
import { WorkingLine } from "./working-line";
import { useTalkStore } from "../../voice/talk";
import { ReadingMark, SpeakingTurn } from "./voice-parts";
import { useVoiceStore, type VoiceSession } from "../../voice/dictation";
import { RuleLine } from "../conversation/rule-line";
import { onItsWay, RING_BESIDE, SendingRing, SentChoiceRow, type SentChoice } from "../conversation/sending-ring";
import { MissionAnswerLine, type MissionAnswerLook } from "../conversation/mission-answer-line";
import { CompactionLine } from "../conversation/compaction-line";
import { NewWordsLine } from "../conversation/new-words-line";
import { TurnEndLine } from "../conversation/turn-end-line";
import { pickedWords } from "../../ask/ask";
import { JOINED_ROOM, MESSAGE_COLUMN, MINE_BUBBLE, MINE_WIDTH, messageGroups, ThreadMessage, useMessageHover, type MessageWriter } from "../conversation/thread-message";
import { NewSessionLine } from "../conversation/new-session-line";
import { onRail, RailEnd, RailItem, RailLetter, RailLetterLine, railLinks, RailProgress, RailRun, standsApart, type RailLink, type RailSize } from "../conversation/rail";
import { useSentPictures, type PictureReads } from "../../sentPictures";
import { useLongPress } from "../../lib/useLongPress";
import { useOnScreen } from "../../lib/useOnScreen";
import { rowEstimate, type ConversationRow, type Letter, type RowGap, type RunCounts } from "../conversation/rows";
import { BackgroundEndLine, LiveCall } from "../conversation/tool-lines";
import { RunTrail, TrailLine } from "../conversation/run-list";
import { deskItemRow, deskRows, replyMentions, type DeskRow, type DeskRowItems, type DeskSegment, type DeskTurnSource } from "./desk-turns";
import { drawnKey, useHandedTurns } from "./handed-turns";
import { askedParts, BotAskOver, CardWaits, DeskBotAskCard, questionFolded, type DeskBotAsk, type QuestionFold } from "./bot-ask-card";
import { BotWordNames, DropLine, GuestLine, TalkBackLine, useTalkBots, type ChatTalk } from "./bot-talk";
import { cardWaitsFor, cardWords, lostWords, refusedWords, type DeviceRow } from "../../deviceBots";
import { BotMention, botMentionParts } from "./bot-mention";
import { callNotice, cardBot, guestNotice, tagWords, type MessageTag } from "../../botTalk";
import { useOverflowing } from "./useOverflowing";
import { FoldedWords } from "../conversation/folded-words";
import { calledThread, ownReply } from "../../calledAnswers";
import { bringToMiddle } from "../conversation/bring-to-middle";
import { FoundWash } from "../conversation/found-wash";
import { CONVERSATION_RESIZED, scrollAnchor } from "../../conversationScroll";
import { useDrawnRows, useSelectedRows, type RowSpan } from "../conversation/drawn-rows";
import { conversationBot } from "../../deskBoxes";
import { rowBotFace } from "../../deskBots";
import { sameDay, threadRow } from "../../deskThreads";
import { drawnItem, runShow } from "../../autoCard";
import { RunFootLine, RunHeadLine } from "./run-fold";
import { withParticle } from "../../i18n/particle";
import { AgentLogo } from "../../AgentLogo";
import { DayCaption } from "./day-caption";

/**
 * Words with their mentions drawn as chips (B18, B26): a session and a
 * project read apart, a session whose state is known by its status and agent
 * marks (D-75); a chip with a press opens what it names. `token` is how the
 * words spell a mention: a session's own words say `@name`, a Desk message
 * holds `@session(<id> <name>)`.
 */
/**
 * The room's divider where a new topic began (`새 주제로 시작`, mission-163): its title on the rule and one line under it
 * of what stays, so the operator reads that the record and Memory are kept and the next answer starts fresh.
 */
export function TopicLine() {
  const { t } = useInterfaceTranslation();
  const size = useContext(ChatSize);
  return (
    <div className="px-lg py-md" data-desk-item="topic">
      <RuleLine align="center" tone="count"><span className="truncate">{t("desk.topic.title")}</span></RuleLine>
      <p className={cn("mt-xxs break-keep text-center text-muted-foreground", size === "phone" ? "text-caption" : "text-micro")}>{t("desk.topic.kept")}</p>
    </div>
  );
}

export function MentionText({ text, mentions, token = namedMention, onMention }: { text: string; mentions: readonly DeskMention[]; token?: (mention: DeskMention) => string; onMention?: (mention: DeskMention) => void }) {
  return <>{mentionParts(text, mentions, token).map((part, index) => (typeof part === "string" ? part : <DeskMentionChip key={index} mention={part} onPress={onMention ? () => onMention(part) : undefined} />))}</>;
}

const NO_MENTIONS: readonly DeskMention[] = [];

/** What a press on a mention's chip does, or none for a chip that opens nothing here. */
export type MentionPress = (mention: DeskMention) => (() => void) | undefined;

/**
 * Words that may name sessions, projects and threads the way Desk spells them (`@session(<id> <name>)`, `markedMention`), each
 * drawn as its chip whether or not the line came with its list of mentions (`textMentions`), and one an agent quoted as
 * code too (`unquotedMentions`): a letter's body, the operator's post.
 */
export function MarkedText({ text, mentions = NO_MENTIONS, pressOf, found = null }: { text: string; mentions?: readonly DeskMention[]; pressOf?: MentionPress; /** A find's term, lit where it first stands outside a chip. */ found?: string | null }) {
  const shown = unquotedMentions(text);
  return <MarkedWords words={shown} mentions={mentions} pressOf={pressOf} mark={found === null ? null : foundMark(shown, found)} />;
}

/**
 * Unquoted words with each session or project they mark drawn as its chip, each web address they hold drawn as an
 * answer's link (`wordsLinks`, `WebLink`), opened as a press on an answer's link opens it, and the stretch `mark`
 * covers lit where it falls outside a chip, inside a link's words too, as a find lights the words it found
 * (`foundMark`): the one drawing every conversation's operator words take, a session's and a Hide Bot thread's alike,
 * on the desktop and on the phone.
 */
export function MarkedWords({ words, mentions = NO_MENTIONS, mark = null, pressOf }: { words: string; mentions?: readonly DeskMention[]; mark?: MarkdownMark | null; pressOf?: MentionPress }) {
  const here = useHere();
  const links = useMemo(() => wordsLinks(words), [words]);
  const bots = useContext(BotWordNames);
  let at = 0;
  return (
    <>
      {mentionParts(words, textMentions(words, mentions, here), markedMention).map((part, index) => {
        if (typeof part !== "string") {
          at += markedMention(part).length;
          return <DeskMentionChip key={index} mention={part} onPress={pressOf?.(part)} />;
        }
        const from = at;
        at += part.length;
        // A bot a talk between bots names with `@` is drawn as it was picked (PRD bot-to-bot-talk 3); only drawn, never read.
        if (bots.length > 0 && part.includes("@")) {
          let inner = from;
          return <Fragment key={index}>{botMentionParts(part, bots).map((piece, at2) => {
            const start = inner;
            if (typeof piece !== "string") {
              inner += piece.bot.length + 1;
              return <BotMention key={at2} name={piece.bot} />;
            }
            inner += piece.length;
            return <LinkedStretch key={at2} text={piece} from={start} links={links} mark={mark} />;
          })}</Fragment>;
        }
        return <LinkedStretch key={index} text={part} from={from} links={links} mark={mark} />;
      })}
    </>
  );
}

/**
 * A run of plain words that starts at `from` in the words `links` and `mark` count in: each link wholly inside it drawn
 * as `WebLink` around its own letters, the rest as plain words, and the lit stretch lit across both.
 */
function LinkedStretch({ text, from, links, mark }: { text: string; from: number; links: readonly WordsLink[]; mark: MarkdownMark | null }) {
  const lit = (start: number, end: number) => <LitStretch text={text.slice(start - from, end - from)} mark={mark && { from: mark.from - start, to: mark.to - start }} />;
  const to = from + text.length;
  const out: ReactNode[] = [];
  let at = from;
  for (const link of links) {
    if (link.from < at || link.to > to) continue;
    if (link.from > at) out.push(<Fragment key={at}>{lit(at, link.from)}</Fragment>);
    out.push(<WebLink key={link.from} href={link.href}>{lit(link.from, link.to)}</WebLink>);
    at = link.to;
  }
  if (at < to || out.length === 0) out.push(<Fragment key={at}>{lit(at, to)}</Fragment>);
  return <>{out}</>;
}

/** This window's machine, whose threads a pane's thread reference names as a chip (`textMentions`). */
function useHere(): string {
  return useShellStore((s) => localDeviceId(s.rest));
}

/**
 * Plain words with each web address drawn as an answer's link and a find's term lit where it first stands
 * (`foundMark`), as `MarkedWords` draws them; `term` null lights nothing. `cut` says the words were cut short, shown
 * with `…` after them, so an address that runs to their end may be only part of one and is no link.
 */
export function FoundWords({ text, term, cut = false }: { text: string; term: string | null; cut?: boolean }) {
  const links = useMemo(() => wordsLinks(text).filter((link) => !cut || link.to < text.length), [text, cut]);
  return (
    <>
      <LinkedStretch text={text} from={0} links={links} mark={term === null ? null : foundMark(text, term)} />
      {cut ? "…" : null}
    </>
  );
}

/** Where `term` first stands in `text`, in any case, for a find's hit to light; null when it does not, or when changing the case moved the letters. */
export function foundMark(text: string, term: string): MarkdownMark | null {
  const needle = term.toLowerCase();
  const haystack = text.toLowerCase();
  if (!needle || haystack.length !== text.length) return null;
  const from = haystack.indexOf(needle);
  return from < 0 ? null : { from, to: from + needle.length };
}

/**
 * The same for Markdown words: the text to draw, a quoted mention unquoted, and each mention's chip, bridged into the
 * Markdown's own roots; an agent's text, a bot's answer.
 */
export function useMentionChips(text: string, mentions: readonly DeskMention[], pressOf?: MentionPress): { text: string; chips: MarkdownChip[] } {
  const bridge = useSessionChipBridge();
  const shown = useMemo(() => unquotedMentions(text), [text]);
  const here = useHere();
  // Kept while the words name the same mentions, so a live answer's chunk that names none anew rebuilds no chip.
  const found = useSameList(textMentions(shown, mentions, here), markedMention);
  const chips = useMemo(() => found.map((mention) => ({ token: markedMention(mention), node: bridge(<DeskMentionChip mention={mention} onPress={pressOf?.(mention)} />) })), [found, pressOf, bridge]);
  return { text: shown, chips };
}

/**
 * One mention as Desk draws it wherever it stands, in the composer, the
 * operator's message and a thread alike (D-85): a session is its
 * `SessionChip`, the same one a reply names, and a project a green chip led
 * by ⌂.
 */
export function DeskMentionChip({ mention, onPress }: { mention: DeskMention; onPress?: () => void }) {
  const { t } = useInterfaceTranslation();
  const gone = useContext(GoneThreads);
  if (mention.kind === "thread") {
    // A thread chip (PRD hide-bot-threads D-14, B19, B20): Hide Bot's face, `#n` and its title; one the core no longer keeps is dimmed and opens nothing.
    const lead = <HideBotFace className="size-(--size-icon-sm)" />;
    const name = mention.name ? `#${mention.id} ${mention.name}` : `#${mention.id}`;
    return onPress && !gone.has(Number(mention.id))
      ? <MentionChip kind="thread" name={name} lead={lead} label={t("desk.mention.open", { name: mention.name })} onPress={onPress} />
      : <span className={cn(gone.has(Number(mention.id)) && "opacity-(--opacity-secondary)")} title={gone.has(Number(mention.id)) ? t("desk.mention.threadGone") : undefined} data-desk-thread-chip-gone={gone.has(Number(mention.id)) ? "true" : undefined}><MentionChip kind="thread" name={name} lead={lead} /></span>;
  }
  if (mention.kind === "session") return <SessionChip session={{ name: mention.name, mark: mention.mark ?? null, agent_kind: mention.agent_kind ?? null, pane_id: mention.id }} status onPress={onPress} />;
  const lead = <HouseIcon aria-hidden="true" className="size-(--size-icon-sm)" />;
  return onPress
    ? <MentionChip kind="project" name={mention.name} lead={lead} label={t("desk.mention.open", { name: mention.name })} onPress={onPress} />
    : <MentionChip kind="project" name={mention.name} lead={lead} />;
}

/** The threads a page names that the core no longer keeps (`DeskThreadPage.gone_threads`), whose chips are dimmed and open nothing (B20). */
export const GoneThreads = createContext<ReadonlySet<number>>(new Set());

/**
 * Files the operator sent with a Hide Bot message or post (B41, D-31), each a picture or its name: a picture this
 * window holds no thumbnail of is read back from the core's machine, where Hide Bot keeps them, whichever window
 * draws it, and opens large under the nearest `PicturePreview`. `small` and `more` are `SentAttachments`'. A `row`
 * (the center list's) reads its pictures only while it is on screen and behind the open conversation's, so the
 * pictures kept are the ones in view (`sentPictures.ts`, `KEPT_PICTURES`); one not read stays its name.
 */
export function SentFiles({ attachments, small, more, row = false, menu }: {
  attachments: readonly DeskAttachment[];
  small?: boolean;
  more?: number;
  row?: boolean;
  /** A thread's post the files came with, whose right-click each file carries with its own items (PRD Hide Bot 2 B12). */
  menu?: { post: QuotedPost; actions: DeskPostMenu };
}) {
  const { t } = useInterfaceTranslation();
  const [place, onScreen] = useOnScreen<HTMLDivElement>();
  const sent = useMemo(() => attachments.map((file) => ({ ...sentAttachment(file.path, file.bytes >= 0 ? file.bytes : null), name: file.name })), [attachments]);
  const phone = useContext(ChatSize) === "phone" && !small;
  const pick = (index: number, action: PostAction | FileAction, open: (index: number) => void, preview: boolean) => {
    if (!menu) return;
    if (action === "start" || action === "copy" || action === "quote") return menu.actions.onPost(menu.post, action);
    // A picture opens large here; any other file goes to its default application.
    if (action === "open" && preview) return open(index);
    menu.actions.onFile(attachments[index]!, action);
  };
  const around = menu ? (index: number, face: ReactNode, open: (index: number) => void, preview: boolean) => (
    <EntryContextMenu label={t("deskBots.post.menu")} items={() => fileEntries(t, menu.actions, preview)} onSelect={(action) => pick(index, action, open, preview)} data-desk-file-menu={attachments[index]?.name ?? ""}>
      {face}
    </EntryContextMenu>
  ) : undefined;
  const list = <SentFileList files={sent} device={null} reads={row ? { read: onScreen, later: true } : undefined} small={small} size={phone ? "phone" : undefined} more={more} menu={around} />;
  return row ? <div ref={place}>{list}</div> : list;
}

/**
 * A message's sent files (`SentAttachment`), each a picture or its name: a picture this page holds no thumbnail of is read
 * back by the name Hide kept it under, from `device`'s files (the core's machine when null), and opens large under the nearest
 * `PicturePreview`; the rest are `SentAttachments`'. Hide Bot's messages draw it through `SentFiles`, and a session's on the
 * phone directly (`size="phone"`).
 */
export function SentFileList({ files: sent, device, reads, small, size, more, menu }: {
  files: readonly SentAttachment[];
  device: string | null;
  reads?: PictureReads;
  small?: boolean;
  size?: "phone";
  more?: number;
  /** Wraps a file's face with its menu, given how to open the pictures and whether this one is drawn. */
  menu?: (index: number, face: ReactNode, open: (index: number) => void, preview: boolean) => ReactNode;
}) {
  const files = useSentPictures(sent, device, reads);
  const pictures = useMemo(() => messagePictures(files, [], ""), [files]);
  const openPicture = useOpenPicture();
  const open = (index: number) => {
    const at = pictures.files[index];
    if (openPicture && at != null) openPicture(pictures.images, at);
  };
  return <SentAttachments files={files} small={small} size={size} more={more} onOpen={openPicture ? open : undefined} menu={menu ? (index, face) => menu(index, face, open, Boolean(files[index]?.preview)) : undefined} />;
}

/** The operator's message in the small ask window (Doop 리디자인 ②, AskMine): a quiet bubble whose corner points at who said it. */
const WINDOW_BUBBLE = "max-w-[calc(var(--size-control)*10)] rounded-dialog rounded-br-xs bg-secondary px-[calc(var(--spacing-md)-var(--size-hairline))] py-[calc(var(--spacing-sm)-var(--size-hairline))] text-body leading-[calc(19/13)]";

/**
 * What was picked, small, as the pointer's label showed it (Doop `Hide & Peek 최종 UI`, 01 and 02): the press's picture of
 * it, cut to a small landscape from its top left, with the app's icon on its corner once the system gave one; in the
 * small ask window's chip and in the bubble of the message it went with.
 */
export function PickedThumb({ src, icon = null }: { src: string; icon?: string | null }) {
  return (
    <span className="relative flex shrink-0" data-ask-picture="true">
      <img src={src} alt="" className="block h-(--size-icon-lg) w-(--size-control) rounded-xs bg-card object-cover object-left-top inset-ring inset-ring-border" />
      {icon ? <img src={icon} alt="" className="absolute -right-xxs -bottom-xxs size-(--size-hide-badge)" data-ask-target-icon="true" /> : null}
    </span>
  );
}

/**
 * What went with a message of the small ask window, on one line at the top of its bubble: its picture, small, and the
 * chip's words, which name the file (`bundleFiles`); `name`, those words alone for a pick that had no picture.
 */
function PickedWith({ attachments, name }: { attachments: readonly DeskAttachment[]; name: string | null }) {
  const sent = useMemo(() => attachments.map((file) => ({ ...sentAttachment(file.path, file.bytes >= 0 ? file.bytes : null), name: file.name })), [attachments]);
  const files = useSentPictures(sent, null);
  const said = (words: string) => <span className="min-w-0 truncate text-micro text-muted-foreground">{words}</span>;
  if (files.length === 0) return name === null ? null : <div className="flex min-w-0 max-w-full items-center" data-ask-picked={name}>{said(name)}</div>;
  return files.map((file, index) => (
    <div key={`${index}-${file.name}`} className="flex min-w-0 max-w-full items-center gap-xs" data-ask-picked={file.name}>
      {file.preview ? <PickedThumb src={file.preview} /> : null}
      {said(pickedWords(file.name))}
    </div>
  ));
}

/**
 * A post's words in a bot's conversation and its threads, then their files: the operator's own (`mine`) in a bubble at the
 * right (Doop 16, `MineBubble`), an automation's or an outside writer's at the left under its face (`ThreadMessage`); past
 * seven lines any of them folds to six (`FoldedWords`), while the bot's answers stay whole (a report, a table), but for a
 * called bot's in the room that called it, whose whole words are its thread's. A message
 * offers no `복사` of its own (operator decision 2026-11-27): its post tools and right-click copy it.
 */
/** `🔊 읽는 중` under the answer talk mode reads now (`talk.ts`), by its turn's key (`r<item>`). */
function ReadAloudMark({ reply, hint }: { reply: string; hint: boolean }) {
  const reading = useTalkStore((s) => s.talk?.reading != null && `r${s.talk.reading}` === reply);
  return reading ? <div className={hint ? "pl-xxs pt-xxs" : "pt-xs"}><ReadingMark hint={hint} /></div> : null;
}

/**
 * The turn being spoken in talk mode (`talk.ts`), at the foot of the conversation the box `box` sends to, where the
 * message will stand: the operator's bubble, dimmed, with `🎤 말하는 중` over the words heard so far; nothing while no
 * words are heard. `inWindow` is the small window's bubble.
 */
export function TalkSpeakingTurn({ box, inWindow = false }: { box: string; inWindow?: boolean }) {
  const session = useVoiceStore((s) => (s.session?.mode === "talk" && s.session.box === box && (s.session.phrases.some(Boolean) || Boolean(s.session.live?.trim())) ? s.session : null));
  return session ? <SpeakingBubble session={session} inWindow={inWindow} /> : null;
}

/** The turn being spoken as the operator's bubble at the conversation's foot, from the session it is given. */
function SpeakingBubble({ session, inWindow = false }: { session: VoiceSession; inWindow?: boolean }) {
  return (
    <div className={cn("mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 justify-end", inWindow ? "px-xs py-xs" : "px-lg py-sm")}>
      <div className={cn("min-w-0", inWindow ? WINDOW_BUBBLE : cn(MINE_BUBBLE, MINE_WIDTH, "text-subhead"))}>
        <SpeakingTurn session={session} />
      </div>
    </div>
  );
}

/** `🎤 말로` over a spoken message's words (talk mode, docs/ui-behavior/voice-input.md): a fact of the post, drawn wherever the conversation is. */
export function SpokenMark() {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex items-center gap-xxs text-micro text-muted-foreground" data-desk-spoken="true">
      <MicIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      {t("voice.talk.spoken")}
    </span>
  );
}

/**
 * A message of the operator's words, drawn again only when what it shows changes: a long conversation's page that moves
 * (an older page read, a window edge dropped) redraws none of the messages it keeps.
 */
export const DeskUserMessage = memo(UserMessage);

function UserMessage({ text, mentions, attachments = [], mine = false, spoken = false, sending, queued, onMention, menu, onFind, found = null, picked = null }: {
  text: string;
  /** The chips its words hold, each spelt as the box wrote it (`@thread(7 old)`, `markedMention`), the first post's too. */
  mentions: readonly DeskMention[];
  attachments?: readonly DeskAttachment[];
  /** The operator's own: its words a bubble, it and its files at the right. */
  mine?: boolean;
  /** Spoken in talk mode: `🎤 말로` heads its words (`SpokenMark`). */
  spoken?: boolean;
  /** Drawn by this screen before the computer's page holds it: true until the computer took it, or what the person can do with one that waits for them. */
  sending?: boolean | SentChoice;
  /**
   * A reply waiting for the turn before it (frame ④): dimmed where it will stand, with `답을 다 쓰면 보내요`, `지금 전달`
   * where the running turn takes it (`first`, the one ↵ in the empty box gives) and `취소`, or `전달하는 중` on its way.
   */
  queued?: { onCancel?: () => void; onDeliver?: () => void; first?: boolean; delivering?: boolean; /** It goes once Hide's question about cut work is answered (`waitsForAnswer`). */ asked?: boolean; failure?: InputQueueFailure; /** `touch`: a finger's height, the phone's. */ size?: "compact" | "touch" };
  onMention?: (mention: DeskMention) => void;
  /** The thread's post it is, whose right-click copies or quotes it and its files (PRD Hide Bot 2 B12). */
  menu?: { post: QuotedPost; actions: DeskPostMenu };
  /** The quote it starts with pressed: the conversation finds the quoted post (B14), or opens another thread it quotes; absent, the quote is drawn and does nothing. */
  onFind?: (quote: SentQuote) => void;
  /** A find's term, lit in its words while the find shows this message. */
  found?: string | null;
  /** What it was about, for a message of the small ask window whose pick had no picture. */
  picked?: string | null;
}) {
  const { t } = useInterfaceTranslation();
  const chat = useContext(ChatSize);
  const inWindow = chat === "window";
  const { quote, words } = splitQuote(text);
  const said = (
    <>
      {spoken ? <SpokenMark /> : null}
      {quote ? <QuoteBlock quote={quote} onFind={onFind ? () => onFind(quote) : undefined} /> : null}
      {words ? <MarkedText text={words} mentions={mentions} pressOf={onMention ? (mention) => () => onMention(mention) : undefined} found={found} /> : null}
    </>
  );
  const body = !text ? null : inWindow ? (
    <div className="min-w-0 whitespace-pre-wrap break-keep text-foreground" data-desk-user-words="true">{said}</div>
  ) : (
    <div className={cn("min-w-0 whitespace-pre-wrap break-keep text-subhead leading-relaxed text-foreground", mine && MINE_BUBBLE)} data-desk-user-words={mine ? "mine" : "true"}>
      <FoldedWords found={found !== null} touch={chat === "phone"}>{said}</FoldedWords>
    </div>
  );
  if (inWindow) {
    // What was picked heads the bubble of the words that went with it (Doop `Hide & Peek 최종 UI`, 02).
    return (
      <div className={cn("flex min-w-0 flex-col gap-xxs", WINDOW_BUBBLE)} data-desk-item="user">
        <PickedWith attachments={attachments} name={picked} />
        {body}
      </div>
    );
  }
  return (
    <div className={cn("flex min-w-0 flex-col gap-xs", mine && cn("items-end", MINE_WIDTH))} data-desk-item="user" data-desk-thread-queued={queued ? "true" : undefined}>
      <div className={cn(MESSAGE_COLUMN, "gap-xs", mine && "max-w-full items-end", sending !== undefined && "relative", queued && "opacity-(--opacity-secondary)")}>
        {sending === undefined ? null : <SendingRing on={onItsWay(sending)} className={RING_BESIDE} />}
        {body && menu ? <PostMenu post={menu.post} menu={menu.actions}>{body}</PostMenu> : body}
        <SentFiles attachments={attachments} menu={menu} />
      </div>
      {typeof sending === "object" ? <SentChoiceRow choice={sending} /> : null}
      {queued ? (
        <p className="flex items-center gap-sm text-caption text-muted-foreground">
          {queued.failure ? null : <StatusMark mark="quiet" read />}
          {queued.failure ? <span className="text-warning" data-desk-thread-queued-failure={queued.failure}>{t(QUEUE_FAILURE[queued.failure])}</span> : t(queued.delivering ? "desk.queue.delivering" : queued.asked ? "desk.panel.queuedAsked" : "desk.panel.queuedBubble")}
          {queued.onDeliver && !queued.delivering ? (
            <Button variant="text-link" size="inline" className={cn("gap-xxs text-caption text-foreground", queued.size === "touch" && "min-h-(--size-touch-target) px-xs")} data-desk-thread-queued-deliver="true" onClick={queued.onDeliver}>
              {t("desk.queue.deliver")}
              {queued.first ? <Kbd aria-hidden>↵</Kbd> : null}
            </Button>
          ) : null}
          {queued.onCancel && !queued.delivering ? <Button variant="text-link" size="inline" className="text-caption" data-desk-thread-queued-cancel="true" onClick={queued.onCancel}>{t("desk.list.cancel")}</Button> : null}
        </p>
      ) : null}
    </div>
  );
}

/**
 * A mission a Desk answer names (`@mission(<id> <title>)`) that the app does
 * not hold: its title where the answer names it, as the answer wrote it. One
 * the app holds is its one-line chip in the title's place (`DeskReply`).
 */
function DeskMissionMention({ mention }: { mention: DeskMissionMention }) {
  const title = useShellStore((s) => s.rest?.missions?.items.find((one) => one.id === mention.id)?.title) ?? mention.title;
  return (
    <span className="inline-flex max-w-full min-w-0 items-center align-middle" data-desk-mission-mention={mention.id}>
      <span className="truncate font-semibold text-foreground">{title}</span>
    </span>
  );
}

/**
 * Where a reply's chips read the values they draw, each a hook over one store (mission-135): the window's (`WINDOW_CHIPS`),
 * or the phone's, whose screen provides its own; the chips themselves are the desktop's (`MissionChipOf`,
 * `AutomationMentionChip`) on every screen. `useHeld` gives the ids of the missions it holds as one string, so a mission
 * changing, or one an answer does not name, never redraws the answer; `useOpens` says whether a `@` chip opens anything there.
 */
export type ReplyChipSource = {
  /** The size its screen draws the chips at (`ChipSize`), the desktop's own with none. */
  size?: ChipSize;
  useHeld: (ids: readonly string[]) => string;
  useMission: (id: string) => ChipMission | null;
  useMissionListed: (id: string) => boolean;
  useAutomation: (id: string) => MentionedAutomation | null;
  useZone: () => string | undefined;
  useOpens: () => (mention: DeskMention) => boolean;
  /** A thread a letter names: its title, and the bot's name when it is that bot's lasting conversation; null for one the screen does not hold. */
  useThread: (thread: number) => { title: string; conversationOf: string | null } | null;
};

const OPENS_ALL = () => true;

/** The window's store, which every desktop screen's reply reads. */
const WINDOW_CHIPS: ReplyChipSource = {
  useHeld: (ids) => useShellStore((s) => ids.filter((id) => s.rest?.missions?.items.some((one) => one.id === id)).join(" ")),
  useMission: (id) => useShellStore((s) => s.rest?.missions?.items.find((one) => one.id === id) ?? null),
  useMissionListed,
  useAutomation: (id) => useShellStore((s) => s.automations?.items.find((one) => one.id === id) ?? null),
  useZone: () => useShellStore((s) => s.automations?.zone),
  useOpens: () => OPENS_ALL,
  useThread: (thread) => {
    const row = useShellStore((s) => threadRow(thread, s.deskThreads));
    const conversationOf = useShellStore((s) => (conversationBot(s.deskThreads, thread) !== null && row ? rowBotFace(row, s.desk).name : null));
    return row ? { title: row.title, conversationOf } : null;
  },
};

export const ReplyChips = createContext<ReplyChipSource>(WINDOW_CHIPS);

/** A mission a reply names, as its screen's store holds it now, on one line in its name's place. */
function ReplyMissionChip({ id, source, onOpen }: { id: string; source: ReplyChipSource; onOpen: (id: string) => void }) {
  const mission = source.useMission(id);
  const listed = source.useMissionListed(id);
  return mission ? <MissionChipOf mission={mission} listed={listed} lines={1} size={source.size} onOpen={onOpen} /> : null;
}

/** An automation a reply names, as its screen's store holds it now. */
function ReplyAutomationChip({ mention, source, onOpen }: { mention: DeskAutomationMention; source: ReplyChipSource; onOpen?: (id: string) => void }) {
  return <AutomationMentionChip mention={mention} automation={source.useAutomation(mention.id)} zone={source.useZone()} size={source.size} onOpen={onOpen} />;
}

/** A reply's defaults, one array each, so a live answer that names nothing keeps the same chips while its words stream. */
const NO_REPLY_MENTIONS: readonly DeskMention[] = [];
const NO_REPLY_MISSIONS: readonly DeskMissionMention[] = [];
const NO_REPLY_AUTOMATIONS: readonly DeskAutomationMention[] = [];

/**
 * `list` as the array it was while it names the same things, so a chunk that
 * closes no token keeps every chip as it is drawn; a list only grows while an
 * answer streams, and a new one is taken whole.
 */
function useSameList<T>(list: readonly T[], key: (one: T) => string): readonly T[] {
  // Kept while its names stay the same: the memo reads the names, not the array.
  const names = list.map(key).join("\n");
  return useMemo(() => list, [names]);
}

type DeskReplyWordsProps = {
  text: string;
  live?: boolean;
  mentions?: readonly DeskMention[];
  missions?: readonly DeskMissionMention[];
  automations?: readonly DeskAutomationMention[];
  onMention?: (mention: DeskMention) => void;
  onMission?: (missionId: string) => void;
  /** An automation a reply names, pressed: its detail, at the bot's right in a bot's room (mission-135), else on the automation screen (PRD bot-automation B7). */
  onAutomation?: (id: string) => void;
  /** A file path the answer names, pressed (feedback 2 frame M [2]); without it paths stay words. */
  onFile?: (file: FoundAnswerPath, external: boolean) => void;
  copy?: CopyText;
  /** A find's term, lit where it first stands while the find shows these words. */
  found?: string | null;
};

/**
 * Render the agent's Markdown with the same session, mission and file links on the rail and in the reply. Drawn again
 * only when its words, chips or find change (`sameData`), not when the conversation around it is drawn again, and its
 * handlers are read when pressed, so its chips and code blocks keep their roots (mission-132 bot-typing).
 */
const DeskReplyWords = memo(function DeskReplyWords({ text, live = false, mentions = NO_REPLY_MENTIONS, missions = NO_REPLY_MISSIONS, automations = NO_REPLY_AUTOMATIONS, onMention: givenMention, onMission: givenMission, onAutomation: givenAutomation, onFile: givenFile, copy: givenCopy, found = null, size = "chat" }: DeskReplyWordsProps & { size?: "body" | "chat" }) {
  const onMention = useSteady(givenMention);
  const onMission = useSteady(givenMission);
  const onAutomation = useSteady(givenAutomation);
  const onFile = useSteady(givenFile);
  const copy = useSteady(givenCopy);
  // Each chip is drawn in a root of its own inside the Markdown, so the screen's chip source is bridged to it.
  const bridge = useSessionChipBridge();
  // Desk runs on the core's own machine, in a folder of its own that is no project: its relative paths are read under
  // the projects its thread's sessions went to, where it has any (`AnswerFolders`), and name nothing to chip elsewhere.
  const here = useShellStore((s) => localDeviceId(s.rest));
  const folders = useContext(AnswerFolders);
  const place = useMemo<AnswerPlace | null>(() => (onFile ? { device: here, cwd: null, folders } : null), [onFile, here, folders]);
  const files = useFilePathChips(text, place, live, onFile ?? noFile);
  // A mission the app does not hold keeps the answer's title with no chip. The selector returns the ids of this answer's held
  // missions as one string, so a mission changing, or one this answer does not name, never redraws the answer (its text selection stays).
  const source = useContext(ReplyChips);
  const heldIds = source.useHeld(missions.map((mission) => mission.id));
  const opens = source.useOpens();
  const pressOf = useMemo<MentionPress | undefined>(() => (onMention ? (mention) => (opens(mention) ? () => onMention(mention) : undefined) : undefined), [onMention, opens]);
  const named = useMentionChips(text, mentions, pressOf);
  const chips = useMemo<MarkdownChip[]>(() => [
    ...named.chips,
    ...missions.map((mission) => ({
      token: markedMission(mission),
      node: bridge(onMission && heldIds.split(" ").includes(mission.id) ? <ReplyMissionChip id={mission.id} source={source} onOpen={onMission} /> : <DeskMissionMention mention={mission} />),
    })),
    ...automations.map((automation) => ({
      token: `@automation(${automation.id} ${automation.name})`,
      node: bridge(<ReplyAutomationChip mention={automation} source={source} onOpen={onAutomation} />),
    })),
    ...files,
  ], [named.chips, missions, automations, heldIds, onMission, onAutomation, bridge, files, source]);
  const mark = useMemo(() => (found === null ? null : foundMark(named.text, found)), [found, named.text]);
  return <MarkdownText text={named.text} size={size} chips={chips} copyCode={copy} mark={mark} />;
}, sameData);

/** A reply's words; a finished command with no words shows that it finished. Where a turn stopped is its own end line (`TurnEndLine`). */
export function DeskReply({ size, ...words }: DeskReplyWordsProps & { size?: "body" | "chat" }) {
  const { t } = useInterfaceTranslation();
  const { text, live = false } = words;
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-desk-item="reply" data-desk-reply={live ? "live" : "done"}>
      {text === "" ? null : <DeskReplyWords {...words} size={size} />}
      {text === "" && !live ? <span className="text-body text-subtle-foreground" data-desk-reply-command-done="true">{t("desk.reply.commandDone")}</span> : null}
    </div>
  );
}

const NOTICE: Record<Extract<DeskItem, { kind: "notice" }>["notice"], MessageKey> = {
  preparing: "desk.notice.preparing",
  install_failed: "desk.notice.install_failed",
  login_needed: "desk.notice.login_needed",
  profile_login_needed: "desk.notice.profile_login_needed",
  host_stopped: "desk.notice.host_stopped",
  resume_failed: "desk.notice.resume_failed",
  turn_failed: "desk.notice.turn_failed",
  attachments_gone: "desk.notice.attachments_gone",
  command_left_out: "desk.notice.command_left_out",
  restart_in_room: "desk.notice.restart_in_room",
  switch_failed: "desk.notice.switch_failed",
  history_gap: "desk.notice.history_gap",
  guest_joined: "desk.notice.guest_joined",
  guest_left: "desk.notice.guest_left",
  seats_full: "desk.notice.seats_full",
  bot_refused: "desk.notice.bot_refused",
};

export type DeskNoticeAction = "retry" | "restart" | "reinstall";

/** The one action that answers a notice, from its kind. */
const NOTICE_ACTION: Partial<Record<DeskNoticeKind, DeskNoticeAction>> = {
  install_failed: "reinstall",
  host_stopped: "restart",
  // The pick could not open: `다시 시작` goes on with the agent the thread is on (mission-163).
  switch_failed: "restart",
  login_needed: "restart",
  profile_login_needed: "restart",
  turn_failed: "retry",
};

const ACTION_WORDS: Record<DeskNoticeAction, MessageKey> = {
  retry: "desk.action.retry",
  restart: "desk.action.restart",
  reinstall: "desk.action.reinstall",
};

/**
 * A notice at the chat's end (B5, B6, B11, B13, B15), one line with no box
 * (D-75): what happened and the one action that answers it, as words, a
 * failure in the failed colour. A sign-in notice carries the command to run,
 * copyable; the words the operator sent stay in the composer. A failed turn
 * names the agent's own reason in plain words when it gave one and the reply
 * above did not already say it (`reason`); once it is answered (`settled`,
 * `noticeSettled`) its action is gone and a `받는 중` no longer pulses, reading as
 * plain grey words; the notice that stopped a held line (`restartable`) offers
 * `다시 시작`, which frees it.
 */
export function DeskNotice({ item, place = null, name = null, reason = failureReason(item.detail, null), settled = false, restartable = false, onAction, onCopy }: { item: Extract<DeskItem, { kind: "notice" }>; /** The bot of another device a `bot_refused` is about, which its words name with why. */ place?: { name: string; device: string } | null; /** The bot whose call came back (`callNotice`), which the line leads with. */ name?: string | null; reason?: string | null; settled?: boolean; restartable?: boolean; /** Absent where the notice's answer is the desktop's (the phone): no action is offered. */ onAction?: (action: DeskNoticeAction) => void; onCopy: CopyText }) {
  const { t, i18n } = useInterfaceTranslation();
  const turn = item.notice === "turn_failed";
  // The failed colour is the failed turn's alone, as Doop's DeskNotice draws it; a stopped host is neutral words, as its `stopped`.
  const tone = turn ? "text-destructive" : item.notice === "install_failed" ? "text-warning" : item.notice === "preparing" ? cn("text-muted-foreground", !settled && "animate-pulse") : "text-subtle-foreground";
  const failed = turn || item.notice === "install_failed";
  const now = useMinuteClock();
  // While its agent's limit stands the box goes on with another agent and offers the retry after it (`LimitFix`).
  const limited = !settled && limitStands(item.limit, now);
  // The notice that stopped a held line always offers the restart that frees it, whatever its kind.
  const action = settled || !onAction || limited ? undefined : NOTICE_ACTION[item.notice] ?? (restartable ? "restart" : undefined);
  const key = turn && reason ? "desk.notice.turn_failed_why" : item.notice === "bot_refused" && item.detail === "agent_unavailable" ? "desk.notice.bot_held" : NOTICE[item.notice];
  const told = item.limit ? limitWords(item.limit, now, t, i18n.language, true) : item.notice === "bot_refused" && place ? refusedWords(item.detail, place, t, i18n.language) : t(key, { agent: item.agent ? agentProductName(item.agent) : t("desk.name"), detail: turn ? (reason ?? "") : (item.detail ?? "") });
  const words = name !== null && !place ? `${name} · ${told}` : told;
  return (
    <p className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs text-caption" role={failed ? "alert" : "status"} data-desk-item="notice" data-desk-notice={item.notice}>
      <span className={cn("min-w-0 break-keep", tone)}>{words}</span>
      {item.notice === "login_needed" && item.detail ? (
        <span className="inline-flex min-w-0 items-center gap-xxs rounded-xs bg-secondary px-xs font-mono text-micro text-foreground">
          <TerminalIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
          <span className="truncate">{item.detail}</span>
          <Hint label={t("desk.action.copy")}>
            <Button variant="ghost" size="icon-xs" aria-label={t("desk.action.copy")} onClick={() => void onCopy(item.detail!, "desk sign-in command")}><CopyIcon /></Button>
          </Hint>
        </span>
      ) : null}
      {action ? <Button variant="text-link" size="inline" className="text-caption" data-desk-notice-action={action} onClick={() => onAction!(action)}>{t((item.notice === "login_needed" || item.notice === "profile_login_needed") && action === "restart" ? "desk.action.signedIn" : ACTION_WORDS[action])}</Button> : null}
    </p>
  );
}

/** The answered line's mark: what the card asked to do. */
const APPROVAL_ICON: Record<DeskApproval["card"], typeof SquareTerminalIcon> = {
  command: SquareTerminalIcon,
  edit: FilePenIcon,
  read: FileSearchIcon,
  other: ShieldIcon,
};

const APPROVAL_CARD: Record<DeskApproval["card"], MessageKey> = {
  command: "desk.approval.card.command",
  edit: "desk.approval.card.edit",
  read: "desk.approval.card.read",
  other: "desk.approval.card.other",
};

/**
 * The command on a card, folded to two lines when it is longer, with `전체
 * 보기` that shows it whole and `접기` that folds it again.
 */
function ApprovalCommand({ command }: { command: string }) {
  const { t } = useInterfaceTranslation();
  const block = useRef<HTMLSpanElement>(null);
  const [whole, setWhole] = useState(false);
  const long = useOverflowing(block, !whole, command);
  return (
    <div className={cn(MESSAGE_COLUMN, "gap-xxs")}>
      {/* The clamp sits inside the padding, so a folded block ends on its second line. */}
      <pre className="w-full min-w-0 whitespace-pre-wrap break-all rounded-sm bg-secondary px-sm py-xs font-mono text-caption text-foreground" data-desk-approval-command={whole ? "whole" : long ? "folded" : "short"}>
        <span ref={block} className={whole ? "block" : "line-clamp-2"}>{command}</span>
      </pre>
      {long || whole ? (
        <Button variant="text" size="inline" className="text-micro text-muted-foreground" aria-expanded={whole} data-desk-approval-command-toggle="true" onClick={() => setWhole(!whole)}>
          {t(whole ? "desk.approval.collapse" : "desk.approval.expand")}
          {whole ? <ChevronUpIcon aria-hidden="true" /> : <ChevronDownIcon aria-hidden="true" />}
        </Button>
      ) : null}
    </div>
  );
}

/**
 * The command lines the asked line would have Hide run in its folder, each
 * whole and never folded (operator decision D3, mission-151): what the
 * operator approves with the line.
 */
function ApprovalRuns({ runs, where }: { runs: readonly string[] | undefined; /** In the card's folder (`hide wait run`), or in the mission's checkout (a plan's run waits), which the line does not name. */ where: "folder" | "mission" }) {
  const { t } = useInterfaceTranslation();
  if (!runs?.length) return null;
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-desk-approval-runs={runs.length} data-desk-approval-runs-in={where}>
      <span className="text-micro text-muted-foreground">{t(where === "folder" ? "desk.approval.runs" : "desk.approval.planRuns")}</span>
      {runs.map((run) => (
        <pre key={run} className="w-full min-w-0 whitespace-pre-wrap break-all rounded-sm bg-secondary px-sm py-xs font-mono text-caption text-foreground" data-desk-approval-run="true">{run}</pre>
      ))}
    </div>
  );
}

/** The answered line's words: what was pressed, by the kind of the agent's option it was. */
function answeredWord(item: DeskApproval): MessageKey {
  switch (item.state) {
    case "allowed":
      return item.chosen === "allow_once" ? "desk.approval.allowed" : item.chosen === "allow_always" ? "desk.approval.allowedAlways" : "desk.approval.allowedPlain";
    case "rejected":
      return item.refusal ? "desk.approval.rejectedWithLine" : "desk.approval.rejected";
    case "closed":
    case "waiting":
      return "desk.approval.closed";
  }
}

/** A card's buttons by what pressing them does, not by the word they read (an agent with two options of a kind has no word on either): a refusal as words, an allow-once option the card's primary, any other secondary. */
function buttonVariant(button: ApprovalButton): "text" | "secondary" | "ask" {
  if (refuses(button)) return "text";
  return button.option?.kind === "allow_once" ? "ask" : "secondary";
}

const BUTTON_WORD: Record<ApprovalWord, MessageKey> = {
  reject: "desk.approval.reject",
  allow_always: "desk.approval.allowAlways",
  allow_once: "desk.approval.allow",
};

/**
 * What Desk's agent asks to run, waiting for the operator (D-92, frame A2 가):
 * the card on the ask surface (`border-warning/50 bg-warning/10`) without an
 * agent mark, since it is Desk's own, its kind (`셸 명령`) first in the ask
 * colour and then `Desk가 이 일을 하려고 해요`. It comes
 * under `매번 물어보기` for each request the agent makes, and under `전부 허용`
 * only for one with no allow-once answer. The command on one grey block,
 * folded to two lines when longer, the folder, Desk's reason when it gave
 * one, and the agent's own answers (`approvalButtons`), `거절…` as words, `항상 허용`
 * secondary and `한 번 허용` the one primary in the ask colour (`buttonVariant`): `거절…` opens one line whose words go to Desk with the
 * refusal, `항상 허용` and `한 번 허용` go to the agent as its own options, so
 * what the agent keeps allowed is the agent's, as in the terminal. Every
 * button names the agent's own option on hover. Once answered it folds to one
 * dim line: how it was answered and the command's start. A bot of another
 * device (`place`) heads it by its name and its device, with a `기기` line, its
 * buttons unchanged; while that device is away (`waits`, its name) the card is
 * dimmed and says it can be answered once it is back (PRD bot-other-device,
 * frame 3). On the phone (`size` `touch`) every press is a finger's height.
 */
export function DeskApprovalCard({ item, place = null, waits = null, size = "compact", cut = false, onAnswer, defaultRefusal, hideOnly = false }: { item: DeskApproval; /** The bot of another device whose agent asks. */ place?: { name: string; device: string } | null; /** The device the card waits for, which no answer reaches now. */ waits?: string | null; size?: "compact" | "touch"; /** This screen was sent its words cut, which the card says in place of its buttons. */ cut?: boolean; /** The agent's option pressed, or null for Hide's own `거절…`, with `거절…`'s line for a refusal; absent where the card is answered on the desktop (a phone whose computer takes no answer to it, or was sent it cut), which a line says in place of the buttons. */ onAnswer?: (option: string | null, text?: string) => void; /** Opens with `거절…`'s line already open and holding these words, for the gallery. */ defaultRefusal?: string; /** An outside connection reads the thread: one line says only Hide answers the card (PRD external-connections B13). */ hideOnly?: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const title = place ? cardWords("approval", place, t, i18n.language) : t("desk.approval.title");
  const touch = size === "touch" ? "min-h-(--size-touch-target)" : undefined;
  const buttons = approvalButtons(item.options);
  const firstReject = buttons.find(refuses) ?? null;
  const [refusing, setRefusing] = useState<ApprovalButton | null>(defaultRefusal !== undefined ? firstReject : null);
  const [line, setLine] = useState(defaultRefusal ?? "");
  if (item.state !== "waiting") {
    const Icon = APPROVAL_ICON[item.card];
    return (
      <p className="flex min-w-0 items-center gap-xs text-micro text-muted-foreground" title={item.command} data-desk-item="approval" data-desk-approval={item.state} data-desk-approval-answered={item.state} data-desk-approval-chosen={item.chosen ?? undefined}>
        <Icon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" data-desk-approval-card={item.card} />
        {/* An option Hide has no word for reads as the agent named it. */}
        <span className="shrink-0">{item.chosen === "other" && item.answer ? item.answer : t(place && item.state === "closed" ? "deviceBot.approval.closed" : answeredWord(item))}</span>
        <span aria-hidden="true">·</span>
        <span className="min-w-0 truncate font-mono">{item.command}</span>
      </p>
    );
  }
  // Answered on the desktop alone: the card shows what it asks and says where it waits, with no buttons.
  if (!onAnswer) {
    return (
      <section className="flex min-w-0 flex-col gap-xs rounded-lg border border-warning/50 bg-warning/10 px-md py-sm" aria-label={t(APPROVAL_CARD[item.card])} data-desk-item="approval" data-desk-approval={item.state} data-desk-approval-elsewhere="true">
        <p className="flex min-w-0 items-baseline gap-sm">
          <span className="shrink-0 text-micro font-semibold text-warning" data-desk-approval-kind-label={item.card}>{t(APPROVAL_CARD[item.card])}</span>
          <span className={cn("min-w-0 font-medium text-foreground", place ? "break-keep" : "truncate")}>{title}</span>
        </p>
        <ApprovalCommand command={item.command} />
        {place ? <ApprovalFact label={t("deviceBot.approval.device")} value={place.device} tag="device" /> : null}
        <ApprovalRuns runs={item.runs} where="folder" />
        <ApprovalRuns runs={item.plan_runs} where="mission" />
        <p className="break-keep text-caption text-subtle-foreground" data-desk-approval-desktop={cut ? "cut" : "true"}>{t(cut ? "desk.approval.cut" : "desk.approval.onDesktop")}</p>
      </section>
    );
  }
  const refuse = ({ option }: ApprovalButton) => onAnswer(option?.id ?? null, line.trim() || undefined);
  return (
    <section className="flex min-w-0 flex-col gap-xs rounded-lg border border-warning/50 bg-warning/10 px-md py-sm" aria-label={t(APPROVAL_CARD[item.card])} data-desk-item="approval" data-desk-approval={item.state}>
      <p className="flex min-w-0 items-baseline gap-sm">
        <span className="shrink-0 text-micro font-semibold text-warning" data-desk-approval-kind-label={item.card}>{t(APPROVAL_CARD[item.card])}</span>
        <span className={cn("min-w-0 font-medium text-foreground", place ? "break-keep" : "truncate")}>{title}</span>
      </p>
      <div className={cn("flex min-w-0 flex-col gap-xs", waits !== null && "opacity-(--opacity-dimmed)")}>
      <ApprovalCommand command={item.command} />
      {place ? <ApprovalFact label={t("deviceBot.approval.device")} value={place.device} tag="device" /> : null}
      {item.folder ? <ApprovalFact label={t("desk.approval.folder")} value={item.folder} tag="folder" /> : null}
      <ApprovalRuns runs={item.runs} where="folder" />
      <ApprovalRuns runs={item.plan_runs} where="mission" />
      {item.reason ? <p className="min-w-0 whitespace-normal break-keep text-caption text-subtle-foreground">{item.reason}</p> : null}
      {hideOnly ? (
        <p className="flex min-w-0 items-start gap-xs text-caption text-warning" data-desk-approval-hide-only="true">
          <LockIcon aria-hidden="true" className="mt-xxs size-(--size-icon-sm) shrink-0" />
          <span className="min-w-0 break-keep">{t("desk.approval.hideOnly")}</span>
        </p>
      ) : null}
      {refusing ? (
        <div className="flex min-w-0 flex-col gap-xs pt-xxs">
          <Input
            autoFocus
            value={line}
            disabled={waits !== null}
            className={size === "touch" ? "h-(--size-touch-target)" : undefined}
            maxLength={DESK_REFUSAL_MAX}
            placeholder={t("desk.approval.refusalPlaceholder")}
            aria-label={t("desk.approval.refusalLabel")}
            data-desk-approval-refusal="true"
            onChange={(event) => setLine(event.target.value)}
            onKeyDown={(event) => {
              if (composingKey(event)) return;
              if (event.key === "Enter") { event.preventDefault(); refuse(refusing); }
              else if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); setRefusing(null); setLine(""); }
            }}
          />
          <div className="flex flex-wrap items-center justify-end gap-xs">
            <Button variant="secondary" size="sm" className={touch} disabled={waits !== null} data-desk-approval-answer="reject_plain" onClick={() => onAnswer(refusing.option?.id ?? null)}>{t("desk.approval.rejectPlain")}</Button>
            <Button variant="secondary" size="sm" className={touch} disabled={waits !== null} data-desk-approval-answer="reject_send" onClick={() => refuse(refusing)}>{t("desk.approval.rejectSend")}<CornerDownLeftIcon aria-hidden="true" /></Button>
          </div>
        </div>
      ) : buttons.length > 0 ? (
        <div className="flex flex-wrap items-center justify-end gap-xs pt-xxs">
          {buttons.map((button) => {
            const { option, word } = button;
            const label = word ? t(BUTTON_WORD[word]) : (option?.name ?? "");
            // The button keeps its own word as its name; the hint adds the agent's own name for the option when the word is Hide's.
            return (
              <Hint key={option?.id ?? "reject"} label={option?.name ?? label} active={word !== null && option !== null}>
                <Button variant={buttonVariant(button)} size="sm" className={touch} disabled={waits !== null} aria-label={label} data-desk-approval-option={option?.id} data-desk-approval-kind={option?.kind ?? "reject"} onClick={() => (refuses(button) ? setRefusing(button) : onAnswer(option?.id ?? null))}>
                  {label}
                </Button>
              </Hint>
            );
          })}
        </div>
      ) : null}
      </div>
      {waits !== null ? <CardWaits device={waits} /> : null}
    </section>
  );
}

/** A card's label and what it says on one line: where the command runs. */
function ApprovalFact({ label, value, tag }: { label: string; value: string; tag: "device" | "folder" }) {
  return (
    <p className="flex min-w-0 items-baseline gap-md text-micro text-muted-foreground" data-desk-approval-fact={tag}>
      <span className="shrink-0">{label}</span>
      <span className={cn("min-w-0 truncate", tag === "folder" ? "font-mono text-subtle-foreground" : "font-medium text-foreground")} title={value}>{value}</span>
    </p>
  );
}

export type DeskChatActions = DeskJobCardActions & {
  /** The agent's option pressed on card `id`, with `거절…`'s line for a refusal. */
  /** Absent where the card is answered elsewhere (a phone whose computer takes no answer to it): the card says so in place of its buttons. */
  onApproval?: (id: number, option: string | null, text?: string) => void;
  /** The waiting cards this screen was sent cut (the phone): a person allows only what they can read, so those are answered on the desktop. */
  approvalsCut?: ReadonlySet<number>;
  questionFold?: QuestionFold;
  /** The operator's answer to the bot's question, sent as the thread's reply; false when the core refused it. */
  onAsk: (card: number, text: string, way: AskWay) => Promise<boolean>;
  /** The phone's `직접 답하기` on a question card: the box answers it with its next message; the desktop's card has a field of its own. */
  onAskWrite?: (card: DeskBotAsk) => void;
  /** Absent where a notice's answer is the desktop's (the phone): the notice says what happened and offers nothing. */
  onNoticeAction?: (action: DeskNoticeAction, notice: Extract<DeskItem, { kind: "notice" }>) => void;
  /** Puts words on the clipboard: a sign-in command, a message, a code block. */
  onCopy: CopyText;
  onMention: (mention: DeskMention) => void;
  /** A session a line names, pressed: its pane; absent where the screen opens no session (the phone, B40), so its name is words. */
  onHanded?: (paneId: string) => void;
  /** An automation a reply names, pressed: its detail, at the bot's right in a bot's room (mission-135), else on the automation screen (PRD bot-automation B7). */
  onAutomation?: (id: string) => void;
  /** A file path an answer names, pressed: a project's file opens on Desk's desk, an outside one shows in the file manager. */
  onFile?: (file: FoundAnswerPath, external: boolean) => void;
  /**
   * Where the operator's answer to a mission stands now and where its line's press goes, as the screen's own store holds
   * the mission (mission-149); absent, or null for a mission it does not hold, the line says the answer and presses nothing.
   */
  missionAnswer?: (item: Extract<DeskItem, { kind: "mission_answer" }>) => MissionAnswerLook | null;
};

const noFile = () => undefined;

/**
 * The size the conversation's rail is drawn at (`RailSize`): the desktop's, or the phone's, whose steps read at its
 * text size and whose presses reach a finger's height (DESIGN_GUIDE, The phone). `DeskChat` sets it for every row.
 */
export type DeskChatSize = RailSize | "window";
const ChatSize = createContext<DeskChatSize>("desktop");

/** The rail's size in a conversation of this one; the small ask window's is the desktop's. */
function useRailSize(): RailSize {
  return useContext(ChatSize) === "phone" ? "phone" : "desktop";
}

/** The press that opens session `pane`; none where the screen opens no session (the phone, B40) or the line names no pane. */
function sessionPress(onOpen: ((paneId: string) => void) | undefined, pane: string): (() => void) | undefined {
  return onOpen && pane ? () => onOpen(pane) : undefined;
}

/**
 * Whether a notice is answered, one rule for every kind: a later item of the
 * thread speaks after it (the operator's message, the agent's reply, a newer
 * notice that says where things stand now, or Hide's question about work that
 * was cut, whose answer is the way on), or, for a failed turn, a message
 * already waits to go. A settled notice offers no action and no longer moves
 * (S1: a `받는 중` and a `받지 못했어요 · 다시 받기` above the answer a
 * successful `다시 받기` brought).
 */
export function noticeSettled(items: readonly DeskItem[], index: number, waiting: boolean): boolean {
  if (waiting && items[index]?.kind === "notice" && items[index].notice === "turn_failed") return true;
  return items.slice(index + 1).some((later) => later.kind === "user" || ownReply(later) || later.kind === "notice" || (later.kind === "ask" && later.lost !== undefined));
}

function replyBefore(items: readonly DeskItem[], index: number): string | null {
  const before = items[index - 1];
  return before && ownReply(before) ? before.text : null;
}

/** A job card's job: an item naming a job the snapshot does not carry is a broken snapshot, not an empty card. */
function jobOf(jobs: Readonly<Record<string, DeskJob>>, id: string): DeskJob {
  const job = jobs[id];
  if (!job) throw new Error(`Desk chat names an unknown job ${id}`);
  return job;
}

/** A letter Desk sent, as its band draws it wherever it stands: its first line, the whole letter open. */
function sentLetter(item: Extract<DeskItem, { kind: "handed" }>): Letter {
  return { key: `h${item.id}`, direction: "sent", peer: handedSession(item), kind: letterKindOf(item.letter_kind), first: letterLine(item), text: item.body || item.line, command: null };
}

/** A letter a session the thread started sent it (B16), as its band draws it: its first line, the whole letter open. */
function receivedLetter(item: Extract<DeskItem, { kind: "letter" }>): Letter {
  return { key: `l${item.id}`, direction: "received", peer: handedSession(item), kind: letterKindOf(item.letter_kind), first: letterLine(item), text: item.body || item.line, command: null };
}

/** A letter's first line as one line of words, its Markdown marks dropped: a bot writes its result as it writes a reply. */
function letterLine({ line, body }: { line: string; body?: string }): string {
  const first = (body ?? "").split("\n").find((one) => one.trim()) ?? line;
  return markdownPlainText(first) || line;
}

/**
 * What the thread's agent typed or chose in one of its sessions' prompts (B17): a step on the answer's rail that
 * changes no state, the session's chip, which opens it beside the thread, and the words typed or chosen, else what its
 * keys did, never a key's name (operator 2026-12-04), so what the bot approved stays in the thread.
 */
function DeskAnswered({ item, onOpen, link, words: drawn }: { item: Extract<DeskItem, { kind: "answered" }>; onOpen?: (paneId: string) => void; link: RailLink; words: (text: string) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const size = useRailSize();
  const session: DeskSessionRef = { name: item.name, mark: null, agent_kind: null, pane_id: item.pane_id };
  const line = answeredLine(item);
  if (!line) return null;
  const words = "words" in line ? line.words : t(`desk.answered.${line.answer}`);
  return (
    <RailItem mark="step" link={link} size={size} data-desk-item="answered">
      <p className="flex min-w-0 items-baseline gap-xs">
        <span className="min-w-0 max-w-2/5 shrink-0 truncate font-semibold text-subtle-foreground"><SessionChip session={session} look="plain" status onPress={sessionPress(onOpen, item.pane_id)} /></span>
        <span className="shrink-0">{t("desk.botAnswered")}</span>
        <span aria-hidden="true">·</span>
        <span className="min-w-0 truncate" title={words} data-desk-answered={"answer" in line ? line.answer : "words"}>{"words" in line ? drawn(words) : words}</span>
      </p>
    </RailItem>
  );
}

/** A letter's words as Desk draws them: each session or project it names its chip, pressed as `onMention` presses one. */
function markedWords(onMention: (mention: DeskMention) => void): (text: string) => ReactNode {
  return (text) => <MarkedText text={text} pressOf={(mention) => () => onMention(mention)} />;
}

/** The other side of a letter between a bot's conversation and one of its threads: the thread by `#n` and its title, or the conversation by its bot. */
function TalkPeer({ thread, name, onMention }: { thread: number; name: string; onMention: (mention: DeskMention) => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const gone = useContext(GoneThreads);
  const held = useContext(ReplyChips).useThread(thread);
  const bot = held?.conversationOf ?? null;
  const title = held?.title ?? name;
  const words = bot !== null ? t("desk.talk.conversationOf", { who: withParticle(bot, "with", i18n.language) }) : `#${thread} ${title}`;
  return gone.has(thread)
    ? <span className="opacity-(--opacity-secondary)" title={t("desk.mention.threadGone")} data-letter-thread-gone={thread}>{words}</span>
    : <Button variant="text" size="inline" className="max-w-full justify-start truncate hover:underline" onClick={() => onMention({ kind: "thread", id: String(thread), name: title })} data-letter-thread={thread}>{words}</Button>;
}

/** The kinds of letter whose word stands before its note: what it wants of the other side. */
const LETTER_WANTS = { request: "conversation.letter.kind.request", block: "conversation.letter.kind.block" } as const;

/**
 * A letter the bot sent or got (B15, B16, D-24), one line on the answer's rail that opens in place (drawing 17): which way
 * it went, the other side's chip, whose press goes there (a session beside Desk, a thread at the right), then whether a
 * sent one was read (`읽음`, `안 읽음`) or a received one's first line. The phone draws it as a session's conversation does.
 */
function DeskLetter({ item, letter, open, onToggle, onOpen, onMention, link }: { item: Extract<DeskItem, { kind: "handed" | "letter" }>; letter: Letter; open: boolean; onToggle: () => void; onOpen?: (paneId: string) => void; onMention: (mention: DeskMention) => void; link: RailLink }) {
  const { t } = useInterfaceTranslation();
  const size = useRailSize();
  // A letter to a thread tells it something; every other one, the conversation's own answer to its bot too, is sent.
  const sent = item.kind === "handed";
  const peer = useContext(ReplyChips).useThread(item.thread ?? 0);
  const toThread = sent && item.thread !== undefined && (peer?.conversationOf ?? null) === null;
  const name = item.thread !== undefined
    ? <TalkPeer thread={item.thread} name={item.name} onMention={onMention} />
    : <SessionChip session={letter.peer ?? handedSession(item)} look="plain" status onPress={sessionPress(onOpen, item.pane_id)} />;
  const read = sent ? t(item.read ? "desk.handed.read" : "desk.handed.unread") : null;
  const wants = item.letter_kind === "request" || item.letter_kind === "block" ? t(LETTER_WANTS[item.letter_kind]) : null;
  // What the line says after the name: whether what it told a thread was read; what an answer to the conversation, or a letter it got, says.
  const words = mentionWords(letter.first);
  const note = item.thread === undefined ? [wants, read ?? words] : toThread ? [read] : sent ? [words] : [wants, words];
  const data = sent
    ? { "data-desk-item": "handed", "data-desk-handed": item.letter_kind === "request" ? "request" : "letter", "data-desk-handed-read": item.read ? "true" : "false" }
    : { "data-desk-item": "letter", "data-desk-letter-kind": item.letter_kind };
  return (
    <div {...data}>
      {size === "phone" ? (
        <RailLetter letter={letter} open={open} onToggle={onToggle} link={link} size={size} at={sent ? null : item.at_ms} name={name} trail={read} words={markedWords(onMention)} />
      ) : (
        <RailLetterLine letter={letter} tag={sent ? (toThread ? "told" : "sent") : "received"} open={open} onToggle={onToggle} link={link} name={name} note={note.filter(Boolean).join(" · ")} words={markedWords(onMention)} />
      )}
    </div>
  );
}

/**
 * A session Desk started, where its turn started it (option D of the new-session line): its ＋ node, `새 세션`, the
 * session's logo and name and its project; a press opens it beside Desk once it runs, with the keyboard in its box while
 * it asks (what the card's `답하기` did), and the name shows its card on hover; while it has no session yet, its state
 * and the one thing to do at the line's end (`StartTrail`).
 */
function DeskStartLine({ job, actions, link }: { job: DeskJob; actions: DeskChatActions; link: RailLink }) {
  const size = useRailSize();
  const session: DeskSessionRef = { name: job.title, mark: job.mark, agent_kind: job.agent_kind, pane_id: job.pane_id, nameIsLabel: true };
  // The press, its › and where it goes read one pane: the one the screen knows the session by, which an old pane id moved to.
  const target = sessionTarget(session, useSessionFacts(session));
  const open = target ? () => (job.activity === "asking" ? actions.onAnswer({ ...job, pane_id: target }) : actions.onOpen({ ...job, pane_id: target })) : undefined;
  return <NewSessionLine name={<SessionChip session={session} look="marked" status onPress={open} />} label={job.title} project={job.project.label || null} onPress={open} link={link} size={size} trail={<StartTrail job={job} actions={actions} />} data-desk-item="job" data-desk-job={job.state} data-desk-job-id={job.id} />;
}

/** Whether one of Desk's own items stands on its answer's rail: a letter it sent or got, a session it started or that ended, and what it answered in a session's prompt. */
function itemOnRail(item: DeskItem): boolean {
  switch (item.kind) {
    case "letter":
    case "handed":
    case "session_end":
    case "answered":
    case "job":
      return true;
    case "user":
    case "reply":
    case "model":
    case "profile":
    case "topic":
    case "approval":
    case "notice":
    case "ask":
    case "mission_answer":
      return false;
  }
}

const NO_COUNTS: RunCounts = { commands: 0, failed: 0, read: 0, searched: 0, fetched: 0, edited: 0, added: 0, removed: 0, other: 0, thoughts: 0 };

/** The room above a row of a turn, as a session's conversation keeps it. */
const GAP: Record<RowGap, string> = { none: "", turn: "pt-lg", part: "pt-sm", foot: "pt-md" };

/**
 * The answer being written (`desk_live`): its words, what it did so far besides them, and the sessions and missions
 * its words name so far.
 */
export type DeskLiveAnswer = { text: string; lines: readonly DeskTurnLine[]; cut: number; compactions?: readonly DeskCompaction[]; mentions: readonly DeskSessionChip[]; missions: readonly DeskMissionMention[]; automations?: readonly DeskAutomationMention[] };

type RowContext = {
  jobs: Readonly<Record<string, DeskJob>>;
  open: ReadonlySet<string>;
  onToggle: (key: string) => void;
  items: DeskRowItems;
  working: ThreadTurnLine | null;
  actions: DeskChatActions;
  /** A kept reply's post by its turn's key (`r<id>`), with the menu its words carry; none in a conversation with no post menu. */
  post: (key: string) => { post: QuotedPost; actions: DeskPostMenu } | undefined;
  /** The row of words a find's hit lights, by its key, and the term found; none while no find shows a reply. */
  found: { row: string; term: string } | null;
};

/**
 * Whether a row of a Desk turn draws a step on the rail: a session it started and a letter it sent only where the
 * item they stand for is in the thread, as `TurnRow` draws them.
 */
function turnRowOnRail(row: ConversationRow, items: DeskRowItems): boolean {
  if (row.kind === "part") return items.get(row.line)?.kind === "job";
  if (row.kind === "letter") return row.letter.peer !== null && items.get(row.letter.peer)?.kind === "handed";
  return onRail(row);
}

/** One row of a Desk turn, drawn with the parts a session's conversation is drawn with (mockup v3 section 8), on its answer's rail by `link`. */
function TurnRow({ row, segment, context, link }: { row: ConversationRow; segment: DeskSegment; context: RowContext; link: RailLink }) {
  const size = useRailSize();
  const inWindow = useContext(ChatSize) === "window";
  const { source } = segment;
  const { actions } = context;
  switch (row.kind) {
    case "progress":
      return <RailProgress link={link} size={size} now={row.now} bare={row.bare}><DeskReplyWords text={row.line.text} size="body" live={source.live} mentions={source.mentions} missions={source.missions} onMention={actions.onMention} onMission={actions.onMission} onFile={actions.onFile} found={context.found?.row === row.key ? context.found.term : null} /></RailProgress>;
    case "text": {
      const menu = context.post(source.key);
      const words = (
        <div className={cn("min-w-0", inWindow ? "pl-xxs text-body" : "text-subhead leading-relaxed", inWindow && source.live && "ask-writing")} data-conversation-text="true" data-desk-turn-words={row.key}>
          <DeskReply size={inWindow ? "body" : "chat"} text={row.line.text} live={source.live} mentions={source.mentions} missions={source.missions} automations={source.automations} onMention={actions.onMention} onMission={actions.onMission} onAutomation={actions.onAutomation} onFile={actions.onFile} copy={source.live ? undefined : actions.onCopy} found={context.found?.row === row.key ? context.found.term : null} />
        </div>
      );
      return menu ? <PostMenu post={menu.post} menu={menu.actions}>{words}</PostMenu> : words;
    }
    case "run": {
      const first = row.key === segment.firstRun;
      // How long it thought and the lines a cap left out stand on the turn's one line once it rests, and on its first run
      // only where that run is the turn's one line (`bare`), or while the reply is still written (no one line yet).
      const own = first && (row.bare || source.live);
      const trail = <RunTrail run={row.run} open={row.open} onToggle={() => context.onToggle(row.run.key)} size={size} thoughtMs={first && row.bare ? source.thoughtMs : null} cut={own ? source.cut : 0} onCopy={(text) => void actions.onCopy(text, "command")} />;
      return <RailRun row={row} link={link} size={size}>{trail}</RailRun>;
    }
    case "part": {
      const item = context.items.get(row.line);
      return item?.kind === "job" ? <DeskStartLine job={jobOf(context.jobs, item.job_id)} actions={actions} link={link} /> : null;
    }
    case "letter": {
      const item = row.letter.peer ? context.items.get(row.letter.peer) : undefined;
      return item?.kind === "handed" ? <DeskLetter item={item} letter={row.letter} open={row.open} onToggle={() => context.onToggle(row.letter.key)} onOpen={actions.onHanded} onMention={actions.onMention} link={link} /> : null;
    }
    case "background":
      return (
        <RailItem mark="step" link={link} size={size}>
          <BackgroundEndLine line={row.line} open={row.open} onToggle={() => context.onToggle(row.key)} lead={false} />
        </RailItem>
      );
    case "foot":
      // Under the steps, off their rail, at the reply's own left edge (operator 2026-12-18). On the phone the line takes
      // `--spacing-xs` above it, so it stands as far under the name as the desktop's under the words before it (8 px,
      // operator 2026-12-11).
      return context.working ? (
        <div className={cn("flex min-w-0 flex-col", size === "phone" && "pt-xs")} data-desk-item="working">
          <WorkingLine phase={context.working.phase} since={context.working.since} place={context.working.place} line={context.working.line} beside={row.live ? <LiveCall line={row.live} /> : null} />
        </div>
      ) : null;
    default:
      // Desk's turns hold no operator's words, views or questions of their own (`deskRows`).
      return null;
  }
}

/**
 * What a conversation draws around its messages: `over` what heads message `item`'s words, the threads whose results it tells
 * (`ResultHead`), `under` its lines, each null for none, and `tail` the lines of a message the conversation does not hold yet,
 * its answer still being written, under that answer. `after` is a message of another writer's that follows message `item` and is
 * kept nowhere: a called bot's that has not answered yet. `bots` are the bots of other devices those threads name.
 */
export type MessageLines = { over?: (item: number) => ReactNode; under: (item: number) => ReactNode; after?: (item: number) => ReactNode; tail: ReactNode; bots?: readonly DeskDeviceBot[] };

/**
 * The phone's way to a message's tools (contract B6, drawing 14-2): held, `onHold` is told the message, which stands raised on a card
 * over the page's dim while `item` names it, moved up by `lift` pixels where the sheet would cover it.
 */
export type MessageHold = { item: number | null; lift: number; onHold: (post: QuotedPost) => void };

/** A held message's row, over the dim of the sheet its hold opened (`ui/sheet.tsx`, z-50) and under the sheet itself (`MessageSheet`, z-60). */
const RAISED = "z-55";
const raisedAt = (hold: MessageHold | undefined, item: number | undefined) => (hold && item !== undefined && hold.item === item && hold.lift > 0 ? { transform: `translateY(${-hold.lift}px)` } : undefined);

/**
 * A message that a hold opens (`MessageHold`), its words left to the hold rather than to the browser's own selection. Raised, it
 * stands on a card that leaves the words where they are; its row stands over the sheet's dim (`RAISED`).
 */
function HeldMessage({ hold, post, children }: { hold: MessageHold | undefined; post: QuotedPost | null; children: ReactNode }) {
  const press = useLongPress(hold && post ? () => hold.onHold(post) : null);
  const raised = post !== null && hold?.item === post.item;
  const card = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    if (raised && card.current) hugMine(card.current);
  }, [raised]);
  if (!hold || !post) return <>{children}</>;
  return (
    <div {...press} className="relative isolate select-none [-webkit-touch-callout:none] [&_*]:select-none" data-desk-message-hold={post.item} data-desk-message-raised={raised ? "true" : undefined}>
      {raised ? <span ref={card} aria-hidden="true" className="absolute inset-y-0 inset-x-sm -z-10 rounded-lg bg-raised shadow-modal" data-desk-message-card="true" /> : null}
      {children}
    </div>
  );
}

/**
 * The card under a raised message of the operator's own reaches as far left as its bubble and the lines under it do, with the
 * room it leaves at their right (issue 4200); a bot's message fills the row, and so does its card.
 */
function hugMine(card: HTMLElement): void {
  const parts = [...(card.parentElement?.querySelectorAll("[data-desk-message-mine] > *") ?? [])].map((part) => part.getBoundingClientRect()).filter((part) => part.width > 0);
  if (parts.length === 0) return;
  const row = card.getBoundingClientRect();
  const room = row.right - Math.max(...parts.map((part) => part.right));
  card.style.left = `${card.offsetLeft + Math.min(...parts.map((part) => part.left)) - room - row.left}px`;
}

/** A thread's first post as the item it is, for the runs of an automation's thread (`runShow`), which reads items. */
function firstPost(first: { item: number; text: string; mentions: readonly DeskMention[]; attachments: readonly DeskAttachment[]; at_ms: number; author?: PostAuthor }): DeskItem {
  return { kind: "user", id: first.item, at_ms: first.at_ms, text: first.text, mentions: first.mentions, attachments: first.attachments, author: first.author } as DeskItem;
}

/** One `li` of the conversation: a message's row, a day's line; `estimate` is how tall it is taken to be before it is drawn and measured. */
type ChatRow = { key: string; aliases?: readonly string[]; estimate: number; draw: (place: RowPlace | undefined) => ReactNode };
/** Where a row stands in a list that draws only the rows near its viewport; none in one that draws them all. */
type RowPlace = LiHTMLAttributes<HTMLLIElement> & { ref: Ref<HTMLLIElement>; "data-index": number; style: CSSProperties };
const NO_CHAT_ROWS: readonly ChatRow[] = [];

/** How tall a message's row is taken to be before it is measured (`rowEstimate`), its head and the lines under it included. */
function deskRowEstimate(row: DeskRow, headed: boolean, lined: boolean): number {
  const body = row.kind === "segment" ? row.segment.rows.reduce((sum, one) => sum + rowEstimate(one), 0)
    : row.kind !== "item" ? 28
    : row.item.kind === "user" ? 24 + 24 * row.item.text.split("\n").reduce((sum, line) => sum + Math.max(1, Math.ceil(line.length / 60)), 0)
    : row.item.kind === "ask" || row.item.kind === "approval" ? 160 : 32;
  return body + (headed ? 40 : 0) + (lined ? 48 : 0);
}

/**
 * A thread's conversation (D-17, D-39, D-75, B7-B16; Doop page `가독성 (Slack처럼) 12-03`, ThreadMsg): the first post
 * whole with `답글 N` under it, then every message at the left with its writer's face, name and time but the operator's
 * own, a bubble at the right (`ThreadMessage` `mine`), a writer's messages minutes apart grouped. Each answer is drawn as a session's conversation is, by the same rule and parts
 * (`deskRows`): its words always shown, the calls between them folded into one gray line that opens in place, the
 * first saying how long it thought, a letter it sent as its band and a session it started as its line where they came;
 * the cards and the notices where they came, in the bot's message; a model change a line between messages. `live` is
 * the answer still arriving; `working`, when given, is the owl at the foot with the call running now under it.
 * With `opens` only the rows near the viewport are drawn, by a session's conversation's own rule (`useDrawnRows`).
 */
export function DeskChat({ items: given, jobs, agents, queued = [], held = false, live = null, working = null, posts, first = null, bot = null, talk = null, row: threadRow = null, botWords = NO_BOT_WORDS, earlier = null, found: hit = null, goTo = null, onGoEnd, outsideReaches = false, asked = NO_ASKED, size = "desktop", named, sending, days = false, newWords = null, lines, hold, opens, ...actions }: {
  items: readonly DeskItem[];
  /**
   * The phone draws the conversation at its size (`RailSize`). `window`, the small ask window (Doop 리디자인 ②): the operator's
   * messages are bubbles at the right with what was picked over them, an answer is one head line over the rows the room
   * draws, and only the count line over the replies is left to Hide's own window.
   */
  size?: DeskChatSize;
  /** What the small ask window's messages with no picture were about, by item. */
  named?: ReadonlyMap<number, string>;
  /** The items this screen drew itself, before the computer's page holds them, by whether each is still on its way or waits for the person (`sentWords.ts` on the phone). */
  sending?: ReadonlyMap<number, boolean | SentChoice>;
  /** Each day's line stands over its first message (a bot's lasting conversation). */
  days?: boolean;
  /** The first item that came since the person last had the conversation in sight (the phone), over which `여기부터 새 말` stands. */
  newWords?: number | null;
  /** What stands under messages: the lines of the threads started from them (contract B5). */
  lines?: MessageLines;
  /**
   * The list stands right in the box that scrolls (its parent, positioned), so only the rows near that box's viewport are drawn; `at` is the
   * row it opens at, by its `data-scroll-anchor`, null for its foot. The box's owner follows the foot and holds the place
   * (`useConversationFoot`). Without it every row is drawn.
   */
  opens?: { at: string | null };
  /** A message held by a finger, where a message's tools are a sheet (the phone): which one is raised now, and what a hold does. */
  hold?: MessageHold;
  /** The thread's first post, drawn whole above its replies with `답글 N` under it. */
  first?: { item: number; text: string; mentions: readonly DeskMention[]; attachments: readonly DeskAttachment[]; at_ms: number; replies: number; /** Who wrote it: an automation or an outside connection stands under its name (PRD bot-automation B9, external-connections B11); none is the operator's. */ author?: PostAuthor } | null;
  /** The bot the replies are written as: its face, its name, and the agent a message names none of runs on; Hide's when absent. */
  bot?: { face: DeskBotFaceOf; name: string; agent: string | null; /** The device it lives on, when that is another one: said beside its name. */ device?: string } | null;
  /** The bots taking part when more than the room's own does (PRD bot-to-bot-talk 3): each message wears its writer bot's face and name, with its tag. */
  talk?: ChatTalk | null;
  /** The thread's row, which names the bots of other devices and the device it waits for (PRD bot-other-device). */
  row?: DeviceRow | null;
  /** The bots' names, whose `@` the words draw in the accent while the core lets a person call a bot (PRD bot-to-bot-talk 3), in a room too. */
  botWords?: readonly string[];
  /** The way to replies older than the page, between the first post and them. */
  earlier?: ReactNode;
  /** A thread's posts' right-click, with the name its bot's replies are written under (PRD Hide Bot 2 B12, B14); absent, posts have none. */
  posts?: DeskPostMenu & { bot: string };
  jobs: Readonly<Record<string, DeskJob>>;
  /** The agents, whose choices name a model line's model and effort. */
  agents: readonly DeskAgent[];
  /** Messages waiting for the turn before them, after everything else. */
  queued?: readonly DeskQueuedMessage[];
  /** The line is stopped on its first message until a send or a restart. */
  held?: boolean;
  /** The answer being written, after the last item. */
  live?: DeskLiveAnswer | null;
  /** The turn under way, which the working line says (feedback 1 c3): what it does now and when it started; none once it ends or while it waits on the operator. */
  working?: ThreadTurnLine | null;
  /** A find's hit the conversation holds: kept lit while the find shows it, each step bringing it to the middle. */
  found?: DeskFound | null;
  /**
   * An item pressed from outside the conversation (a tray's question, where running work started), which it holds:
   * each press brings the row drawing it to the middle and lights it once, as a quote does, then calls `onGoEnd`.
   */
  goTo?: { item: number; press: number } | null;
  onGoEnd?: () => void;
  /** An outside connection can read this bot's threads, so an approval card says only Hide answers it (PRD external-connections B13). */
  outsideReaches?: boolean;
  /** The question cards that stand over the box (`확인할 것`) with their buttons: each a line here while it waits. */
  asked?: ReadonlySet<number>;
} & DeskChatActions) {
  // An automation's thread shows its runs by day, its quiet runs folded (round-3, `runShow`): the items those hide are left out here.
  // Its first run is the thread's first post (`first`), which the page holds apart from its items: it is the first span.
  const firstRun = first?.author?.kind === "automation" && first.author.run ? first : null;
  // The core marks its outcome on the thread's head as on a later run's message.
  const spanned = useMemo(() => (firstRun ? [firstPost(firstRun), ...given] : given), [given, firstRun?.item, firstRun?.at_ms, firstRun?.author]);
  const runs = useMemo(() => runShow(spanned, sameDay), [spanned]);
  const items = useMemo(() => (runs.hidden.size === 0 ? given : given.filter((item) => !runs.hidden.has(item.id))), [given, runs]);
  const { t, i18n } = useInterfaceTranslation();
  const hover = useMessageHover();
  // Which runs and letters the operator unfolded, by key: the conversation's, so a fold outlives a redraw.
  const [open, setOpen] = useState<ReadonlySet<string>>(NO_OPEN);
  const onToggle = useCallback((key: string) => setOpen((now) => {
    const next = new Set(now);
    if (!next.delete(key)) next.add(key);
    return next;
  }), []);
  const chips = useSameList(live?.mentions ?? NO_CHIPS, (chip) => `${chip.pane_id} ${chip.name}`);
  const liveMentions = useMemo(() => (chips.length ? chips.map(chipMention) : NO_REPLY_MENTIONS), [chips]);
  const liveMissions = useSameList(live?.missions.length ? live.missions : NO_REPLY_MISSIONS, (mission) => `${mission.id} ${mission.title}`);
  const liveAutomations = useSameList(live?.automations?.length ? live.automations : NO_REPLY_AUTOMATIONS, (automation) => `${automation.id} ${automation.name}`);
  // The turn's line stays the same line once its reply came (`useHandedTurns`).
  const { liveKey, handed } = useHandedTurns(items, live !== null && live !== undefined);
  const source = useMemo<DeskTurnSource | null>(() => (live ? { key: liveKey, text: live.text, lines: live.lines, cut: live.cut, compactions: live.compactions ?? [], thoughtMs: null, mentions: liveMentions, missions: liveMissions, automations: liveAutomations, live: true, stopped: false } : null), [live, liveKey, liveMentions, liveMissions, liveAutomations]);
  const footed = working !== null;
  const inWindow = size === "window";
  const built = useMemo(() => deskRows(items, source, { open, working: footed }), [items, source, open, footed]);
  // A model line holds the choice's id; its words are the choice's label, or the id an agent no longer offers. One left to the agent names nothing.
  const choice = (id: string | null, of: "models" | "efforts") => id === null ? null : (agents.flatMap((agent) => agent[of]).find((one) => one.id === id)?.label ?? id);
  // A reply's quote pressed, or an item gone to from outside (`goTo`): the row drawing it comes to the middle and
  // lights once (B14), by its key (`deskItemRow`), since a card the bot asked with inside its answer is one of the
  // answer's rows.
  const list = useRef<HTMLOListElement>(null);
  const [found, setFound] = useState<{ key: string; press: number } | null>(null);
  const light = (key: string) => setFound((now) => ({ key, press: (now?.press ?? 0) + 1 }));
  // The posts a quote can find: the replies drawn, and the first post at the head (review round 1, C7).
  const shownIds = useMemo(() => new Set([...items.map((item) => item.id), ...(first ? [first.item] : [])]), [items, first]);
  const rowOf = (item: number) => (first?.item === item ? String(item) : deskItemRow(built.rows, item));
  const anchored = (key: string) => (list.current ? scrollAnchor(list.current, key) : null);
  // Lit, the row is drawn wherever it stands, and is brought to the middle once it is.
  const seeking = useRef<(() => void) | null>(null);
  const bring = (key: string) => {
    seeking.current?.();
    light(key);
    seeking.current = bringToMiddle(() => anchored(key));
  };
  useEffect(() => () => seeking.current?.(), []);
  const find = (item: number) => {
    const key = rowOf(item);
    if (key !== null) bring(key);
  };
  const goPress = goTo?.press ?? null;
  // The row a go from outside lit, until its fill ends: the go ends with it however it ends, faded, taken over by a
  // quote or another go lighting another row, or gone when the row is no longer drawn (a live answer's card keyed
  // anew once the answer is kept), so the caller's tray row never stays lit.
  const going = useRef<string | null>(null);
  const drawn = (key: string) => key === (first ? String(first.item) : null) || built.rows.some((row) => row.key === key);
  useEffect(() => {
    if (found !== null && !drawn(found.key)) {
      setFound(null);
      return;
    }
    if (going.current === null || found?.key === going.current) return;
    going.current = null;
    onGoEnd?.();
  }, [found, built.rows]);
  useEffect(() => {
    if (!goTo) return undefined;
    // A run's message the thread folds or draws under its day goes to what the thread draws for it.
    const key = rowOf(drawnItem(spanned, runs.hidden, goTo.item));
    if (key === null) {
      // The caller hands only an item the conversation holds, so one no row draws is a broken drawing, not a gone item.
      useShellStore.getState().noteDiagnostic(`desk chat: no row draws item ${goTo.item} to go to`);
      onGoEnd?.();
      return undefined;
    }
    going.current = key;
    bring(key);
    return () => seeking.current?.();
  }, [goPress]);
  const foundEnd = (key: string) => setFound((now) => (now?.key === key ? null : now));
  const replyBy = posts?.bot ?? (hold ? (bot?.name ?? null) : null);
  // Each kept reply as a post by its turn's key, for its menu, its tools or its hold.
  const replies = useMemo(() => new Map<string, QuotedPost>(replyBy === null ? [] : items.flatMap((item) => (item.kind === "reply" ? [[`r${item.id}`, { item: item.id, who: (item.bot !== undefined && item.bot !== talk?.seat ? talk?.names(item.bot) : undefined) ?? replyBy, at_ms: item.at_ms, text: item.text, mentions: replyMentions(item) }] as const] : []))), [items, replyBy, talk]);
  const replyPosts = useMemo(() => new Map([...(posts ? replies : [])].map(([key, post]) => [key, { post, actions: posts! }] as const)), [replies, posts]);
  // A hit on a reply lights the first of its rows of words that holds the term, and the row of the list it stands in.
  const lit = useMemo(() => (hit ? foundIn(built.rows, hit) : null), [built.rows, hit]);
  const context: RowContext = { jobs, open, onToggle, items: built.items, working, actions, post: (key) => replyPosts.get(key), found: lit?.words && hit ? { row: lit.words, term: hit.term } : null };
  const hitAt = hit?.at ?? null;
  useEffect(() => {
    if (hitAt === null) return undefined;
    const box = list.current;
    return bringToMiddle(() => box?.querySelector<HTMLElement>("[data-desk-found] [data-markdown-lit]") ?? box?.querySelector<HTMLElement>("[data-desk-found]") ?? null);
  }, [hitAt]);
  const writer: NonNullable<typeof bot> = bot ?? { face: HIDE_FACE, name: t("desk.name"), agent: null };
  // A card of a bot of another device: that bot, and the device it waits for while no answer reaches it (PRD bot-other-device).
  const talkBots = useTalkBots(threadRow);
  const placeOf = (id: string | undefined) => {
    const of = id === undefined ? undefined : talkBots.find((one) => one.id === id);
    return of?.device ? { name: of.name, device: of.device } : null;
  };
  const waitsOf = (id: string | undefined) => cardWaitsFor(id, talkBots, threadRow);
  const askedBy = (item: Extract<DeskItem, { kind: "ask" }>) => {
    const id = cardBot(item, talk?.out?.starter);
    return id === undefined ? undefined : talkBots.find((one) => one.id === id)?.name;
  };
  // A guest's card is its own message, as its answer is; the lead's stands in its message.
  const cardWriter = (id: string | undefined, at: number | null) => (talk && id !== undefined && id !== talk.seat ? { key: `talk:${id}`, talkBot: id, at, agent: null } : null);
  // The question `3번 더` stands on: the newest one still waiting.
  const lastAsk = talk?.out ? [...items].reverse().find((item) => item.kind === "ask" && !item.answer && !item.replaced)?.id : undefined;
  const replyOf = useMemo(() => new Map<string, Extract<DeskItem, { kind: "reply" }>>(items.flatMap((item) => (item.kind === "reply" ? [[`r${item.id}`, item] as const] : []))), [items]);
  // Each row's writer: mine, or the bot's with the agent it answered on; an answer's calls, sessions, letters, cards
  // and notices stand in the bot's message, and a model change and where the agent compacted are lines between messages.
  const writerOf = (row: DeskRow): (MessageWriter & { agent: string | null; author?: PostAuthor; talkBot?: string }) | null => {
    if (row.kind === "compaction" || row.kind === "turn_end") return null;
    if (row.kind !== "item") {
      const turn = row.kind === "segment" ? row.segment.source.key : row.source.key;
      const reply = replyOf.get(turn);
      // A guest's answer is its own bot's (PRD bot-to-bot-talk 3).
      const other = talk && reply?.bot && reply.bot !== talk.seat ? reply.bot : undefined;
      return { key: other ? `talk:${other}` : "bot", talkBot: other, at: reply?.at_ms ?? null, agent: reply?.agent ?? writer.agent, message: turn, messageAt: reply?.at_ms };
    }
    const own = itemWriter(row.item);
    // What came inside an answer (a session's letter, a card) is that answer's message whenever it came.
    const answer = row.turn === undefined ? undefined : replyOf.get(row.turn);
    return own && row.turn !== undefined ? { ...own, agent: answer?.agent ?? own.agent, message: row.turn, messageAt: answer?.at_ms } : own;
  };
  const itemWriter = (item: DeskItem): (MessageWriter & { agent: string | null; author?: PostAuthor; talkBot?: string }) | null => {
    switch (item.kind) {
      case "user":
        // A run's message in its automation's thread is drawn as the day it ran, a line between messages.
        if (runs.heads.has(item.id)) return null;
        // A bot's message in a talk between bots (its call, or the one its count held) is that bot's: the lead's joins its answer, another bot's is its own (PRD bot-to-bot-talk 3).
        if (talk && item.author?.kind === "bot") return item.author.id === talk.seat ? { key: "bot", at: item.at_ms, agent: null } : { key: `talk:${item.author.id}`, talkBot: item.author.id, at: item.at_ms, agent: null };
        return { key: authorKey(item.author), at: item.at_ms, agent: null, author: item.author };
      // The operator's answer to a mission is a line between messages, in time order, as a model change is.
      case "model":
      case "profile":
      case "topic":
      case "mission_answer":
        return null;
      case "session_end":
        // A session the thread started that ended stands in the bot's message, as its letter does (option B).
        return { key: "bot", at: item.at_ms, agent: writer.agent };
      case "reply":
        return talk && item.bot && item.bot !== talk.seat ? { key: `talk:${item.bot}`, talkBot: item.bot, at: item.at_ms, agent: item.agent } : { key: "bot", at: item.at_ms, agent: item.agent };
      case "ask":
        // A used-up talk's question is its starting bot's, standing on its own between messages (PRD bot-to-bot-talk 4, frame 5).
        // So does Hide's own about work that went with its device, which no bot asks (PRD bot-other-device frame 5).
        if (item.id === lastAsk || standsAlone(item)) return null;
        return cardWriter(item.bot, item.at_ms) ?? { key: "bot", at: item.at_ms, agent: writer.agent };
      case "letter":
      case "answered":
        return { key: "bot", at: item.at_ms, agent: writer.agent };
      case "notice":
        // A message or a call that never got its bot to work is Hide's word, not that bot's (PRD bot-other-device 5).
        if (guestNotice(item) || callNotice(item)) return null;
        return { key: "bot", at: null, agent: writer.agent };
      case "approval":
        return cardWriter(item.bot, null) ?? { key: "bot", at: null, agent: writer.agent };
      case "handed":
      case "job":
        return { key: "bot", at: null, agent: writer.agent };
    }
  };
  // The last row of each message, where its lines stand: an answer's rows are one message (`message`), a post its own.
  const under = built.rows.map((): ReactNode => null);
  const over = built.rows.map((): ReactNode => null);
  const after = built.rows.map((): ReactNode => null);
  if (lines) {
    const ends = new Map<number, number>();
    const starts = new Map<number, number>();
    built.rows.forEach((row, index) => {
      // A line of no one's inside an answer (where it stopped, where its agent compacted) holds none.
      if (row.kind === "turn_end" || row.kind === "compaction") return;
      const turn = row.kind === "item" ? row.turn : row.kind === "segment" ? row.segment.source.key : row.source.key;
      const reply = turn === undefined ? undefined : replyOf.get(turn);
      if (reply) {
        ends.set(reply.id, index);
        if (!starts.has(reply.id)) starts.set(reply.id, index);
      } else if (row.kind === "item") ends.set(row.item.id, index);
    });
    for (const [item, index] of ends) {
      under[index] = lines.under(item);
      after[index] = lines.after?.(item) ?? null;
    }
    if (lines.over) for (const [item, index] of starts) over[index] = lines.over(item);
    if (lines.tail && under.length > 0) under[under.length - 1] = <>{under[under.length - 1]}{lines.tail}</>;
  }
  // Under the reply that concluded a talk, where its conclusion went (PRD bot-to-bot-talk 3).
  if (talk?.back) {
    const back = talk.back;
    let at = -1;
    built.rows.forEach((row, index) => {
      if (replyOf.get(rowTurn(row) ?? "")?.id === back.item) at = index;
    });
    if (at >= 0) under[at] = <>{under[at]}<TalkBackLine to={talk.names(back.to)} used={back.used} total={back.total} /></>;
  }
  /** Who a post quoted is by: the bot for words it passed on, else the operator. */
  const toldBy = (author: PostAuthor) => (author?.kind === "bot" ? author.name : null);
  const writers = built.rows.map((row, index) => {
    const by = writerOf(row);
    // A message after another's lines heads itself, so the lines never read as its own.
    // So does one that names the threads whose results it tells.
    return by && index > 0 && ((under[index - 1] !== null && by.message === undefined) || after[index - 1] !== null || over[index] !== null) ? { ...by, apart: true } : by;
  });
  const groups = messageGroups(writers, (one) => one);
  // The time a day's line stands by, over the first row of a message written on another day than the message before it.
  const dayOver = (index: number): number | null => {
    const at = groups[index]!.grouped ? null : groups[index]!.at;
    if (at === null) return null;
    for (let before = index - 1; before >= 0; before -= 1) {
      const was = groups[before]!.at;
      if (was !== null) return sameDay(was, at) ? null : at;
    }
    return first && sameDay(first.at_ms, at) ? null : at;
  };
  // The steps that follow one another in one message share one rail (option B), across an answer's rows and the items
  // that came inside it; words, cards and notices break it. Each row's links, a segment's one per row inside it.
  const units = built.rows.flatMap((row, index) => {
    const joins = groups[index]!.grouped;
    if (row.kind === "segment") return row.segment.rows.map((one, at) => ({ rail: turnRowOnRail(one, built.items), joins: at === 0 ? joins : true, apart: size === "phone" && standsApart(one) }));
    return [{ rail: row.kind === "item" ? itemOnRail(row.item) : row.kind === "cut", joins, apart: size === "phone" && row.kind === "item" && (row.item.kind === "letter" || row.item.kind === "handed") }];
  });
  const linkList = railLinks(units);
  let linkAt = 0;
  const links = built.rows.map((row) => linkList.slice(linkAt, (linkAt += row.kind === "segment" ? row.segment.rows.length : 1)));
  // Under a run that could not check, is done or ended without reporting, its line, in the run's last message.
  if (runs.foots.size > 0) {
    // A reply drawn as several rows (words, a tool call, words) takes its line once, under its last row.
    const lastRow = new Map<number, number>();
    built.rows.forEach((row, index) => {
      const id = row.kind === "item" ? row.item.id : row.kind === "segment" ? replyOf.get(row.segment.source.key)?.id : undefined;
      if (id !== undefined && runs.foots.has(id)) lastRow.set(id, index);
    });
    for (const [id, index] of lastRow) under[index] = <>{under[index]}<RunFootLine foot={runs.foots.get(id)!} size={size === "phone" ? "phone" : "desktop"} /></>;
  }
  // A post's writer is its author (the operator, an automation, an outside connection); every other row is the bot's.
  const posted = (by: { key: string; talkBot?: string }) => by.key !== "bot" && by.talkBot === undefined;
  const faceOf = (by: { key: string; agent: string | null; author?: PostAuthor; talkBot?: string }) => (by.talkBot !== undefined && talk ? <BotFace bot={talk.faceOf(by.talkBot)} size={inWindow ? "bar" : "message"} agent={inWindow ? null : by.agent} />
    : posted(by) ? <AuthorFace author={by.author} bot={writer.face} agent={writer.agent} /> : <BotFace bot={writer.face} size={inWindow ? "bar" : "message"} agent={inWindow ? null : by.agent} />);
  // A message in a talk between bots carries its tag beside its writer's name (`@로 깨움 · 2`, `결론 · 아무도 안 부름`), the
  // message's head taking the call the count stopped first, then a call among its rows, as the call is what woke the other bot.
  const tagOf = new Map<number, MessageTag>();
  if (talk) {
    built.rows.forEach((row, index) => {
      const id = row.kind === "item" && row.item.kind === "user" ? row.item.id : replyOf.get(rowTurn(row) ?? "")?.id;
      const tag = id === undefined ? undefined : talk.tags.get(id);
      const head = groups[index]!.head;
      if (tag && TAG_RANK[tag.kind] > (tagOf.has(head) ? TAG_RANK[tagOf.get(head)!.kind] : -1)) tagOf.set(head, tag);
    });
  }
  const tagged = (name: ReactNode, tag: MessageTag | undefined, device?: string) => (tag || device ? (
    <span className="inline-flex min-w-0 max-w-full items-baseline gap-sm">
      <span className={cn("min-w-0 truncate", device && "shrink-0")}>{name}</span>
      {device ? <span className="min-w-0 truncate text-caption font-normal text-muted-foreground" data-desk-message-device={device}>{device}</span> : null}
      {tag ? <span className="shrink-0 text-caption font-normal text-muted-foreground" data-desk-talk-tag={tag.kind}>{tagWords(tag, t)}</span> : null}
    </span>
  ) : name);
  const nameOf = (by: { key: string; author?: PostAuthor; talkBot?: string }, index: number) => (by.talkBot !== undefined && talk
    ? tagged(talk.names(by.talkBot), tagOf.get(index), talk.deviceOf(by.talkBot))
    : posted(by) ? tagged(<AuthorName author={by.author} />, tagOf.get(index)) : tagged(writer.name, tagOf.get(index), writer.device));
  // A thread a bot's call opened heads with that call, the talk's first (PRD bot-to-bot-talk 3, frame 3).
  const firstCall = talk && first?.author?.kind === "bot" ? first.author.id : null;
  // The operator's own post is a bubble at the right (`ThreadMessage` `mine`); the small window draws its own.
  const mineHere = (author: PostAuthor) => !inWindow && authorMine(author);
  const mineRow = (row: DeskRow) => row.kind === "item" && row.item.kind === "user" && mineHere(row.item.author);
  // Over a bubble the tools stand clear above it; the first post stands at the scroll's top, with no room above it, so its
  // tools keep the message's own place over its top right.
  const quoteTools = (post: QuotedPost, menu: DeskPostMenu, mine: boolean) => <PostTools starts={menu.starts} over={mine ? "bubble" : "message"} onAction={(action) => menu.onPost(post, action)} />;
  const toolsOf = (row: DeskRow): ReactNode => {
    if (!posts) return null;
    if (row.kind === "item" && row.item.kind === "user") return quoteTools({ item: row.item.id, who: toldBy(row.item.author), at_ms: row.item.at_ms, text: row.item.text, mentions: row.item.mentions }, posts, mineRow(row));
    const reply = row.kind === "segment" ? replyPosts.get(row.segment.source.key) : undefined;
    return reply ? quoteTools(reply.post, reply.actions, false) : null;
  };
  /** The message a row belongs to, as a hold opens it: mine, or the answer the row came in; none for a line between messages. */
  const heldPost = (row: DeskRow): QuotedPost | null => {
    if (!hold) return null;
    if (row.kind === "item" && row.item.kind === "user") return sending?.has(row.item.id) ? null : { item: row.item.id, who: toldBy(row.item.author), at_ms: row.item.at_ms, text: row.item.text, mentions: row.item.mentions };
    const turn = row.kind === "item" ? row.turn : row.kind === "segment" ? row.segment.source.key : undefined;
    return (turn === undefined ? undefined : replies.get(turn)) ?? null;
  };
  const head = first ? { item: first.item, who: toldBy(first.author), at_ms: first.at_ms, text: first.text, mentions: first.mentions } : null;
  // A quote's press: one of another thread (`인용해 말하기`) opens that thread, as its chip does; one of this conversation goes to the message while it is held.
  const quotePress = (text: string) => {
    const quoted = splitQuote(text).quote;
    if (!quoted) return undefined;
    if (quoted.thread !== null) return (quote: SentQuote) => actions.onMention({ kind: "thread", id: String(quote.thread), name: quote.head });
    return shownIds.has(quoted.item) ? (quote: SentQuote) => find(quote.item) : undefined;
  };
  const messageSize = size === "desktop" ? undefined : size;
  const railSize: RailSize = size === "phone" ? "phone" : "desktop";
  // The answer to Hide's question about lost work is one of its own two, which reads in this screen's language whatever the
  // core wrote it in (PRD bot-other-device, frame 5); what is kept is the core's.
  const lostAnswers = new Map(items.flatMap((item) => (item.kind === "ask" && item.lost && item.answer && item.answer.choice !== null ? [[item.answer.message, t(item.answer.choice === 0 ? "deviceBot.lost.go" : "deviceBot.lost.stop")] as const] : [])));
  const own = (item: DeskItem, index: number, link: RailLink): ReactNode => {
    switch (item.kind) {
      case "user": {
        const head = runs.heads.get(item.id);
        if (head) return <RunHeadLine head={head} size={size === "phone" ? "phone" : "desktop"} />;
        const menu = posts ? { post: { item: item.id, who: toldBy(item.author), at_ms: item.at_ms, text: item.text, mentions: item.mentions }, actions: posts } : undefined;
        return <DeskUserMessage text={lostAnswers.get(item.id) ?? item.text} mentions={item.mentions} attachments={item.attachments} mine={mineHere(item.author)} spoken={item.spoken === true} sending={sending?.get(item.id)} onMention={actions.onMention} menu={menu} onFind={quotePress(item.text)} found={hit?.item === item.id ? hit.term : null} picked={named?.get(item.id) ?? null} />;
      }
      case "model": {
        // A line between messages that changes no state: the model changed (B8, B9).
        const chosen = [choice(item.model, "models"), choice(item.effort, "efforts")].filter(Boolean).join(" · ");
        return (
          <RuleLine align="center" className="px-lg py-sm" data-desk-item="model">
            <SlidersHorizontalIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
            <span className="truncate">{chosen ? t("desk.model", { choice: chosen }) : t("desk.modelUnnamed")}</span>
          </RuleLine>
        );
      }
      case "topic":
        // `새 주제로 시작` (mission-163): the one boundary the core reads too, so what stands under it is the new topic's.
        return <TopicLine />;
      case "profile":
        // The agent itself changed, the one a blocked conversation went on with (contract, Q-5): the line names the new one.
        if (item.agent) {
          return (
            <RuleLine align="center" className="px-lg py-sm" data-desk-item="profile" data-desk-agent-from={item.agent}>
              <AgentLogo kind={item.agent} className="size-(--size-icon-sm)!" />
              <span className="truncate">{t("desk.talk.agentFrom", { agent: agentProductName(item.agent) })}</span>
            </RuleLine>
          );
        }
        // A line between messages: the thread's profile changed, and its next turn opens in that account (mission-132).
        return (
          <RuleLine align="center" className="px-lg py-sm" data-desk-item="profile">
            <SlidersHorizontalIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
            {/* A hotkey conversation moved to the agent its bot picks, in that agent's profile. */}
            <span className="truncate">{item.agent ? t("desk.agentMoved", { agent: agents.find((one) => one.id === item.agent)?.label ?? item.agent }) : t("desk.profile", { profile: item.name ?? t("agentProfiles.builtIn") })}</span>
          </RuleLine>
        );
      case "approval":
        return <DeskApprovalCard item={item} place={placeOf(item.bot)} waits={waitsOf(item.bot)} size={size === "phone" ? "touch" : "compact"} cut={actions.approvalsCut?.has(item.id)} hideOnly={outsideReaches} onAnswer={actions.onApproval && !actions.approvalsCut?.has(item.id) ? (option, text) => actions.onApproval!(item.id, option, text) : undefined} />;
      case "notice":
        // A guest coming in or leaving is a line between messages, where the core placed it (PRD bot-to-bot-talk 3, 5).
        if (guestNotice(item)) return <GuestLine bot={guestNotice(item)!.bot} row={threadRow} joined={guestNotice(item)!.joined} size={size === "phone" ? "phone" : "desktop"} />;
        if (callNotice(item)) return <div className="px-lg py-xs"><DeskNotice item={item} place={placeOf(item.bot)} name={talkBots.find((one) => one.id === (item.bot ?? item.detail))?.name ?? null} onCopy={actions.onCopy} /></div>;
        return <DeskNotice item={item} reason={failureReason(item.detail, replyBefore(items, index))} settled={noticeSettled(items, index, queued.length > 0)} restartable={held && !items.slice(index + 1).some((later) => later.kind === "notice" && !guestNotice(later))} onAction={actions.onNoticeAction ? (action) => actions.onNoticeAction!(action, item) : undefined} onCopy={actions.onCopy} />;
      case "handed":
      case "letter": {
        const letter = item.kind === "handed" ? sentLetter(item) : receivedLetter(item);
        return <DeskLetter item={item} letter={letter} open={open.has(letter.key)} onToggle={() => onToggle(letter.key)} onOpen={actions.onHanded} onMention={actions.onMention} link={link} />;
      }
      case "session_end": {
        const end = deskSessionEnd(item);
        return (
          <div data-desk-item="session_end">
            <RailEnd end={end} link={link} size={railSize} name={<SessionChip session={end.session} look="plain" status onPress={sessionPress(actions.onHanded, item.pane_id)} />} />
          </div>
        );
      }
      case "answered":
        return <DeskAnswered item={item} onOpen={actions.onHanded} link={link} words={markedWords(actions.onMention)} />;
      case "mission_answer":
        return (
          <div className="px-lg py-xs">
            <MissionAnswerLine answer={item} look={actions.missionAnswer?.(item) ?? null} size={size === "phone" ? "phone" : "compact"} />
          </div>
        );
      case "ask":
        // A talk that used its count up asks in its starting bot's name, `3번 더` on its newest question (PRD bot-to-bot-talk 4).
      {
        // Standing alone between messages, it takes the messages' inset.
        const alone = item.id === lastAsk || standsAlone(item);
        if (asked.has(item.id) && !item.answer && !item.replaced && !questionFolded(item, actions.questionFold)) {
          return <div className={cn("py-xs", alone && "px-lg")}><BotAskOver question={item.lost ? lostWords(placeOf(item.bot), t, i18n.language).question : item.screen === undefined ? item.question : askedParts(item.question).line} size={size === "phone" ? "touch" : "compact"} /></div>;
        }
        const card = <DeskBotAskCard item={item} place={placeOf(item.bot)} waits={waitsOf(item.bot)} fold={item.lost ? undefined : actions.questionFold} who={askedBy(item) || bot?.name || posts?.bot || undefined} talkOut={talk?.out && item.id === lastAsk ? { used: talk.out.used, onMore: talk.out.more } : null} onAnswer={(text, way) => actions.onAsk(item.id, text, way)} onSession={actions.onHanded} onWrite={actions.onAskWrite ? () => actions.onAskWrite!(item) : undefined} size={size === "phone" ? "touch" : "compact"} />;
        return alone ? <div className="px-lg py-sm">{card}</div> : card;
      }
      case "job":
        return <DeskStartLine job={jobOf(jobs, item.job_id)} actions={actions} link={link} />;
      case "reply":
        // A reply is drawn as its turn (`deskRows`).
        return null;
    }
  };
  // What stands over the messages: the first post, how many replies it has, the way to the ones before the page. It is drawn
  // wherever the conversation is read, so a page read in under it leaves the messages being read where they were.
  const top: ReactNode[] = [];
  if (first && !runs.hidden.has(first.item) && runs.heads.has(first.item)) {
    top.push(
      <li key={first.item} className="relative isolate flex min-w-0 flex-col" data-scroll-anchor={String(first.item)} data-desk-thread-first={first.item}>
        <RunHeadLine head={runs.heads.get(first.item)!} size={size === "phone" ? "phone" : "desktop"} />
        {lines?.under(first.item) ?? null}
      </li>,
    );
  } else if (first && head && !runs.hidden.has(first.item)) {
    if (days) top.push(<li key="~first-day"><DayCaption at={first.at_ms} className="px-lg" /></li>);
    top.push(
      <li key={first.item} className={cn("relative isolate flex min-w-0 flex-col rounded-md", hold?.item === first.item && RAISED)} style={raisedAt(hold, first.item)} data-scroll-anchor={String(first.item)} data-desk-thread-first={first.item} data-desk-quoted={found?.key === String(first.item) ? "true" : undefined} data-desk-found={hit?.item === first.item || undefined}>
        {found?.key === String(first.item) ? <FoundWash press={found.press} onEnd={() => foundEnd(String(first.item))} /> : null}
        <HeldMessage hold={hold} post={head}>
        <ThreadMessage face={inWindow ? null : firstCall !== null && talk ? <BotFace bot={talk.faceOf(firstCall)} size="message" /> : <AuthorFace author={first.author} bot={writer.face} agent={writer.agent} />} name={firstCall !== null && talk ? tagged(talk.names(firstCall), { kind: "woke", n: 1 }, talk.deviceOf(firstCall)) : postName(first.author, mineHere(first.author))} at={first.at_ms} grouped={false} ends size={messageSize} mine={mineHere(first.author)} tools={posts ? quoteTools(head, posts, false) : null} data-desk-message={first.author && first.author.kind !== "operator" ? first.author.kind : "me"}>
          <DeskUserMessage text={first.text} mentions={first.mentions} attachments={first.attachments} mine={mineHere(first.author)} onMention={actions.onMention} menu={posts ? { post: head, actions: posts } : undefined} onFind={quotePress(first.text)} found={hit?.item === first.item ? hit.term : null} picked={named?.get(first.item) ?? null} />
          {lines?.under(first.item) ?? null}
        </ThreadMessage>
        </HeldMessage>
      </li>,
    );
    const follows = lines?.after?.(first.item);
    if (follows) top.push(<li key="~after-first" className="flex min-w-0 flex-col">{follows}</li>);
    if (first.replies > 0 && !inWindow) {
      top.push(<li key="~replies" className="px-lg pt-md pb-xs"><RuleLine align="start" tone="count" data-desk-thread-count={String(first.replies)}>{t("desk.list.replies", { count: first.replies })}</RuleLine></li>);
    }
  }
  if (earlier) top.push(<li key="~earlier" className="flex justify-center py-sm">{earlier}</li>);
  const rows: ChatRow[] = [];
  // Over the item's row; one a finished reply folds into its line has none, and the reply's own first row follows it.
  const newKey = newWords === null ? null : deskItemRow(built.rows, newWords);
  const newAt = newWords === null ? -1 : built.rows.findIndex((row) => (newKey === null ? Number(row.key) > newWords : row.key === newKey));
  const push = (key: string, estimate: number, draw: ChatRow["draw"], aliases?: readonly string[]) => rows.push({ key, estimate, draw, aliases });
  built.rows.forEach((row, index) => {
    const by = writers[index]!;
    const day = days ? dayOver(index) : null;
    const { grouped, ends, at, head, timed } = groups[index]!;
    // One key through a turn's end (`drawnKey`), so the line being read is never drawn again; its place and a quote find it by its own.
    const key = drawnKey(row, handed);
    if (index === newAt) push("~new-words", 48, (place) => <li {...place} key="~new-words"><NewWordsLine /></li>);
    if (day !== null) push(`~day-${key}`, 32, (place) => <li {...place} key={`~day-${key}`}><DayCaption at={day} className="px-lg" /></li>);
    push(key, deskRowEstimate(row, by !== null && !grouped, under[index] !== null), (place) => {
      const folded = row.kind === "item" && row.item.kind === "ask" && questionFolded(row.item, actions.questionFold);
      const linked = links[index]!;
      const held = heldPost(row);
      // A called bot's answer folds as a long post does: the whole of it is its thread's, one press away (operator 2027-01-02).
      const called = row.kind === "segment" && calledThread(replyOf.get(row.segment.source.key)) !== null;
      const inside = row.kind === "item" ? own(row.item, row.index, linked[0]!)
        : row.kind === "segment" ? [...row.segment.rows.map((one, at) => {
          const link = linked[at]!;
          return (
            // A step that joins the one before keeps its room inside the rail, so the rail runs on unbroken.
            // The segment's last row grows to its message row's bottom, so a step there meets the next row's on the rail.
            <div key={one.key} className={cn("flex min-w-0 flex-col", at === row.segment.rows.length - 1 && "grow", !link.above && GAP[one.gap])} data-thread-row={one.key}>
              <TurnRow row={one} segment={row.segment} context={context} link={link} />
            </div>
          );
        }), <ReadAloudMark key="reading" reply={row.segment.source.key} hint={inWindow} />]
        : row.kind === "compaction" ? <div className="px-lg py-sm"><CompactionLine /></div>
        : row.kind === "turn_end" && row.source.end ? (
          <div className="px-lg py-sm">
            <TurnEndLine reason={row.source.end.reason} workedMs={row.source.end.worked_ms} />
          </div>
        )
        : row.kind === "cut" ? <RunTrail run={{ key: row.key, lines: [], counts: NO_COUNTS, mark: "other" }} open={false} size={railSize} thoughtMs={row.source.thoughtMs} cut={row.source.cut} />
        // Its own key, `<reply>~trail`, which the reply's first row's key (its id) does not move.
        : row.kind === "trail" ? <TrailLine summary={row.summary} open={row.open} onToggle={() => onToggle(`${row.source.key}~trail`)} size={railSize} />
        : <DeskReply text={row.source.text} />;
      const body = called ? <FoldedWords found={lit?.list === row.key} touch={size === "phone"}>{inside}</FoldedWords> : inside;
      return (
        // A grouped message of mine or a card stands a step under the one before, inside the message; a reply's rows
        // carry their own gaps.
        <li {...place} key={key} className={cn("relative isolate flex min-w-0 flex-col rounded-md", inWindow && (grouped ? (linked[0]!.above ? "" : "pt-sm") : "not-first:pt-lg"), held !== null && hold?.item === held.item && RAISED, place?.className)} style={{ ...raisedAt(hold, held?.item), ...place?.style }} data-scroll-anchor={row.key} data-desk-quoted={found?.key === row.key ? "true" : undefined} data-desk-found={lit?.list === row.key || undefined}>
          {found?.key === row.key ? <FoundWash press={found.press} onEnd={() => foundEnd(row.key)} /> : null}
          {by === null ? body : <HeldMessage hold={hold} post={held}><ThreadMessage face={inWindow && posted(by) ? null : faceOf(by)} name={mineRow(row) ? postName(by.author, true) : nameOf(by, index)} at={at} grouped={grouped} ends={ends} size={messageSize} room={linked[0]!.above ? "" : row.kind === "item" ? JOINED_ROOM : ""} timed={timed && !folded} lit={hover.lit(head)} onHover={(on) => hover.hover(head, on)} mine={mineRow(row)} tools={toolsOf(row)} data-desk-message={by.key}>{over[index]}{body}{under[index]}</ThreadMessage></HeldMessage>}
        </li>
      );
    // A selection that starts in the first post reaches down from the first row.
    }, [...(key === row.key ? [] : [row.key]), ...(index === 0 && first ? [String(first.item)] : [])]);
    const follows = after[index];
    if (follows) push(`~after-${key}`, 96, (place) => <li {...place} key={`~after-${key}`} className={cn("relative isolate flex min-w-0 flex-col rounded-md", place?.className)}>{follows}</li>);
  });
  const dropped = threadRow?.reconnecting;
  if (dropped) push("~dropped", 32, (place) => <li {...place} key="~dropped"><DropLine device={dropped.device} size={size === "phone" ? "phone" : "desktop"} /></li>);
  const near = useRowsNearView(list, opens, rows, top.length, found?.key ?? null, lit?.list ?? null);
  return (
    <ChatSize.Provider value={size}>
    <BotWordNames.Provider value={botWords}>
    <PicturePreview>
    <ol ref={list} className={cn("mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-col", inWindow ? "text-body" : "py-sm text-subhead", near && "shrink-0")} onPointerDownCapture={near?.onTouch} onFocusCapture={near?.onTouch} aria-label={t("desk.name")} data-desk-chat={items.length}>
      {top}
      {near ? (
        <li ref={near.field} role="none" className="relative shrink-0" style={{ height: near.height }} data-desk-chat-field="true">
          <ol role="none">{near.drawn.map(({ index, place }) => rows[index]!.draw(place))}</ol>
        </li>
      ) : rows.map((row) => row.draw(undefined))}
    </ol>
    </PicturePreview>
    </BotWordNames.Provider>
    </ChatSize.Provider>
  );
}

/** A list that draws every row holds none for a selection. */
const NO_LIST: RefObject<HTMLOListElement | null> = { current: null };

/**
 * The rows of a conversation in its scroll box that are drawn, each with its place (`useDrawnRows`), or null for one that draws
 * them all (no `opens`). Besides the rows near the viewport it keeps the one it opened at, a selection's, the lit ones, and any
 * the reader pressed or put the keyboard in, so what they unfolded or typed there stands when they come back to it.
 */
function useRowsNearView(list: RefObject<HTMLOListElement | null>, opens: { at: string | null } | undefined, given: readonly ChatRow[], above: number, quoted: string | null, hit: string | null) {
  const on = opens !== undefined;
  const [at] = useState(opens?.at ?? null);
  const selected = useSelectedRows(on ? list : NO_LIST);
  const [touched, setTouched] = useState<ReadonlySet<string>>(NO_OPEN);
  const keep = useMemo<RowSpan[]>(() => [...(selected ? [selected] : []), ...[quoted, hit, ...touched].flatMap((key) => (key === null ? [] : [[key, key] as const]))], [selected, quoted, hit, touched]);
  // The rows' heights and places are laid out again only when the rows themselves changed, not each time they are drawn.
  const shape = given.map((row) => `${row.key} ${row.estimate} ${row.aliases ?? ""}`).join("\n");
  const rows = useMemo(() => (on ? given : NO_CHAT_ROWS), [on, shape]);
  // The room the rows stand in, under what heads them, and where it starts in the scroll box. They stand from its own top, so
  // what heads them growing or going moves them in the same layout a page's change does, before the reader's place is put back.
  const field = useRef<HTMLLIElement>(null);
  const [margin, setMargin] = useState(0);
  const box = () => list.current?.parentElement ?? null;
  const holder = useRef<ReturnType<typeof useDrawnRows> | null>(null);
  // Before the list takes hold of its box (its effect is the next one): where the rows start in the box, and, the first time,
  // where the box is about to stand, so the first paint draws the rows seen there.
  useLayoutEffect(() => {
    const scroller = box();
    if (!on || !scroller || !field.current) return;
    // The box is positioned, so this stands from its content's top wherever it is scrolled.
    const top = field.current.offsetTop;
    setMargin(top);
    const { virtualizer, rowIndex } = holder.current!;
    if (virtualizer.scrollElement) {
      // What heads the rows changed height above the messages being read, which stay where they are.
      if (top === margin || scroller.scrollTop < margin) return;
      scroller.scrollTop += top - margin;
      virtualizer.scrollOffset = (virtualizer.scrollOffset ?? 0) + top - margin;
      return;
    }
    const opened = at === null ? undefined : rowIndex(at);
    virtualizer.scrollOffset = opened === undefined ? Math.max(0, scroller.scrollHeight - scroller.clientHeight)
      : top + rows.slice(0, opened).reduce((sum, row) => sum + row.estimate, 0);
  });
  const near = useDrawnRows({ enabled: on, scroller: box, rows, estimate: useCallback((index: number) => rows[index]!.estimate, [rows]), keep, held: at, pad: 0, margin, followsEnd: false });
  holder.current = near;
  const { virtualizer, rowIndex } = near;
  const height = virtualizer.getTotalSize();
  useLayoutEffect(() => {
    if (on) box()?.dispatchEvent(new Event(CONVERSATION_RESIZED));
  }, [on, height]);
  if (!on) return null;
  const onTouch = (event: { target: EventTarget }) => {
    const key = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-scroll-anchor]")?.dataset.scrollAnchor : undefined;
    if (key !== undefined) setTouched((now) => (now.has(key) ? now : new Set([...now].filter((one) => rowIndex(one) !== undefined)).add(key)));
  };
  const drawn = virtualizer.getVirtualItems().map(({ index, start }) => ({
    index,
    place: { ref: virtualizer.measureElement, "data-index": index, "aria-posinset": above + index + 1, "aria-setsize": above + rows.length, className: "absolute inset-x-0", style: { top: start - margin } } satisfies RowPlace,
  }));
  return { field, height, drawn, onTouch };
}

const NO_ASKED: ReadonlySet<number> = new Set();
const NO_BOT_WORDS: readonly string[] = [];

/** A question about lost work stands between messages, folded too: it is Hide's, not the bot's. */
const standsAlone = (item: Extract<DeskItem, { kind: "ask" }>) => item.lost !== undefined;

/** Which tag a message of several rows wears: the one its count stopped, then its call, then its conclusion, then a guest's answer. */
const TAG_RANK: Record<MessageTag["kind"], number> = { out: 3, woke: 2, end: 1, called: 0 };

/** The reply a row is part of, by its turn's key: an answer's own rows, and an item that came inside it. */
function rowTurn(row: DeskRow): string | undefined {
  return row.kind === "item" ? row.turn : row.kind === "segment" ? row.segment.source.key : row.source.key;
}

const NO_OPEN: ReadonlySet<string> = new Set();

/** A find's hit in a Hide Bot thread's conversation: the item it is (a reply or the operator's words, the first post too), the term found, and which step brought it, so each step brings it into view again. */
export type DeskFound = { item: number; term: string; at: string };

/**
 * Where a find's hit stands in the conversation's rows: the row of the list it is in (`list`), and for a reply the row
 * of its words the term first stands in (`words`), its first row of words when no row holds it whole (the term across
 * two of them). Null when the rows do not hold the item.
 */
export function foundIn(rows: readonly DeskRow[], hit: DeskFound): { list: string; words: string | null } | null {
  const reply = `r${hit.item}`;
  let first: { list: string; words: string } | null = null;
  for (const row of rows) {
    if (row.kind === "item" && row.item.id === hit.item && row.item.kind === "user") return { list: row.key, words: null };
    if (row.kind !== "segment" || row.segment.source.key !== reply) continue;
    for (const one of row.segment.rows) {
      if (one.kind !== "text" && one.kind !== "progress") continue;
      if (foundMark(unquotedMentions(one.line.text), hit.term)) return { list: row.key, words: one.key };
      first ??= { list: row.key, words: one.key };
    }
  }
  return first;
}
/** The face replies stand under in a conversation that names no bot: the default bot's, Hide's. */
const HIDE_FACE: DeskBotFaceOf = { default: true, name: "", look: null, photo: null };
const NO_CHIPS: readonly DeskSessionChip[] = [];

/**
 * A bot's room with no thread yet (D-68, B2; hide-bot-threads B5; Doop page
 * gXHqHAqJfg ③): the room's bot's face, what to hand it and what it does,
 * centred, over four first tasks that are safe to press, two to a row and one
 * where the column is narrow: while Hide has no project, ones that need none,
 * and once it has, ones about a project, which the caller names in the post
 * (`deskExamples.ts`). A press posts the example's words. It counts no
 * session: a question stands in 내 차례, where it is pressed.
 */
export function DeskEmpty({ bot, project, onExample }: { bot: DeskBotFaceOf | null; project: boolean; onExample: (words: string) => void }) {
  const { t } = useInterfaceTranslation();
  const examples = project ? PROJECT_EXAMPLES : START_EXAMPLES;
  return (
    <div className="@container/empty mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 flex-1 flex-col items-center justify-center px-lg text-center" data-desk-empty={project ? "project" : "start"}>
      <BotFace bot={bot ?? HIDE_FACE} size="large" />
      <h2 className="mt-md text-headline font-semibold text-foreground">{t("desk.empty.title")}</h2>
      <p className="mt-xs whitespace-normal break-keep text-body text-muted-foreground">{t(project ? "desk.empty.body" : "desk.empty.bodyStart")}</p>
      <ul className="mt-xl grid w-full min-w-0 grid-cols-1 gap-sm @lg/empty:grid-cols-2">
        {examples.map((example) => {
          return (
            <li key={example.id} className="flex min-w-0">
              <RowButton className="items-start gap-sm rounded-md border border-border px-md py-sm text-body text-subtle-foreground hover:text-foreground" data-desk-example={example.id} onClick={() => onExample(t(example.text))}>
                <span className="flex min-w-0 flex-1 flex-col gap-xxs">
                  <span className="whitespace-normal break-keep" data-desk-example-words="true">{t(example.text)}</span>
                  <span className="text-micro text-muted-foreground">{example.readOnly ? `${t(example.kind)} · ${t("desk.empty.readOnly")}` : t(example.kind)}</span>
                </span>
              </RowButton>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
