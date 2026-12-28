import { ArrowDownIcon, CheckIcon, CircleAlertIcon } from "lucide-react";
import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type Ref, type RefObject } from "react";
import type { AcpPlanEntry, DeskJob, DeskMention, DeskOutput, DeskSessionRef, ThreadHidePart, ThreadLine, ThreadReadFailure, WorkingPhase } from "../../desk";
import { askPlace, unquotedMentions } from "../../desk";
import { letterPeerName } from "../letter-mark";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { MarkdownText, type MarkdownMark } from "../../MarkdownText";
import { FoundWash } from "../conversation/found-wash";
import type { CopyText } from "../human-turn-copy";
import type { AskLine } from "../open-asks";
import { PlanChecklist } from "../plan-checklist";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { useOutsidePressSurface } from "../ui/layer";
import { Hint } from "../ui/tooltip";
import { DeskComposer, SentAttachments } from "./desk-composer";
import type { ComposerMenus } from "./composer-menus";
import { lineFiles, sentWords, type ComposerTray, type SentAttachment } from "../../deskComposer";
import { sessionSent } from "./recall";
import { DeskMissionChip } from "../mission-chip";
import { WorkingLine } from "./working-line";
import { SessionChip, sessionTarget, useSessionFacts } from "./session-chip";
import { foundMark, MarkedText, MarkedWords, useMentionChips, type MentionPress } from "./desk-chat";
import { DeskOutputs } from "./desk-outputs";
import type { AnswerPlace, FoundAnswerPath } from "../../answerPaths";
import { useFilePathChips } from "./file-path-chip";
import { ROW_FACE, ThreadAsks, type BoxFold, type SessionFace } from "./thread-asks";
import type { TrayViews } from "./output-shelf";
import type { AgentRow } from "../../snapshot";
import { runningWork, workPlace, type RunningChild, type RunningItem, type RunningRow } from "./running-work";
import { keepScroll, keptScroll, placeAt, scrollPlace, stillAt, type ScrollPlace } from "../../conversationScroll";
import { MESSAGE_COLUMN, MessageAside, MINE_BUBBLE, MINE_WIDTH, ThreadMessage, useMessageHover } from "../conversation/thread-message";
import { conversationMessages, messageRoom, NO_BOTS, writerFace, writerName, type SessionBots, type SessionWriter } from "../conversation/writers";
import { answeringWords, splitSessionAnswers, type SessionAnswer } from "../../deskQuote";
import { PostTools, QuoteBlock, type PostAction } from "./post-menu";
import { agentProductName } from "../../agentAdapters";
import { onItsWay, RING_BESIDE, SendingRing, SentChoiceRow } from "../conversation/sending-ring";
import { NewSessionLine } from "../conversation/new-session-line";
import { PHONE_REACH, RAIL_ALONE, RailEnd, RailItem, RailLetter, RailProgress, RailRun, type RailLink, type RailSize } from "../conversation/rail";
import { QuestionLineView } from "../conversation/question-line";
import { CompactionLine } from "../conversation/compaction-line";
import { NewWordsLine } from "../conversation/new-words-line";
import { TurnEndLine } from "../conversation/turn-end-line";
import { carryKeys, conversationPhase, conversationRows, conversationTurns, noticesKey, rowEstimate, runKeys, viewsUnderWords, withNewWords, type ConversationRow, type HideLine, type ToolLine } from "../conversation/rows";
import { HideNotices } from "../conversation/hide-notice";
import { messagePictures, PicturePreview, threadImageSource, useOpenPicture } from "../conversation/image-preview";
import { useSentPictures } from "../../sentPictures";
import { bringToMiddle } from "../conversation/bring-to-middle";
import { LatestButton } from "../conversation/latest-button";
import { BackgroundEndLine, LiveCall, ThreadImage } from "../conversation/tool-lines";
import { RunTrail, TrailLine } from "../conversation/run-list";
import { AT_END, useDrawnRows, useSelectedRows, type RowSpan } from "../conversation/drawn-rows";

/** The agent's own todo list (ACP `plan`): each entry in its state, the current one in the working mark. */
function AcpPlan({ entries }: { entries: readonly AcpPlanEntry[] }) {
  return (
    <ol className="flex min-w-0 flex-col gap-xxs text-caption" data-desk-thread-line="plan">
      {entries.map((entry, index) => (
        <li key={index} className="flex min-w-0 items-start gap-xs">
          {entry.status === "completed" ? <CheckIcon aria-hidden="true" className="size-(--size-agent-mark) shrink-0 text-success" /> : <StatusMark mark={entry.status === "in_progress" ? "going" : "quiet"} />}
          <span className={cn("min-w-0", entry.status === "completed" ? "text-muted-foreground line-through" : entry.status === "in_progress" ? "font-medium text-foreground" : "text-subtle-foreground")}>{entry.content}</span>
        </li>
      ))}
    </ol>
  );
}

export type ThreadPartActions = {
  onMission: (missionId: string) => void;
  /**
   * An output a line names, placed where it is read: the card's own when it
   * lists it, else the file on the machine the session runs on (B27). What
   * the thread draws and what `onOutput` opens are both this answer.
   */
  outputOf: (output: DeskOutput, viewId: string | null) => DeskOutput;
  onOutput: (output: DeskOutput) => void;
  /** A session a chip or a letter's band names: its pane when Hide knows it, else its name alone. */
  onSession: (session: DeskSessionRef) => void;
  /** A Hide Bot thread its words name, `@thread(<n> <title>)` or a pane's reference to it (mission-132); without it the chip opens nothing. */
  onThread?: (thread: number) => void;
  /** Puts a message's or a code block's words on the clipboard (Doop E2). */
  onCopy: CopyText;
  /** A file path the session's words name, pressed (feedback 2 frame M [2]); without it paths stay words. */
  onFile?: (file: FoundAnswerPath, external: boolean) => void;
  /** Where the session's words were written, its machine and its own folder, where its relative paths are read: its pane's while the pane is there, its record's once it is gone; without it paths stay words. */
  place?: AnswerPlace | null;
};

/** How the thread draws the agent's words: the clipboard its `복사` writes to, and its file paths as chips; kept stable between renders. */
/** `place` is where the session's relative paths are read (null when its file paths stay words), `file` what a file chip's press does. */
/** `machine` is where the session runs, from which a picture the operator sent it is read back (this one when null). */
/** `mention` is what a press on a session, thread or project its words name does (`@session(<id> <name>)`): a session or a thread goes to it, a project's chip opens nothing here. */
type Words = { copy: CopyText; place: AnswerPlace | null; file: (file: FoundAnswerPath, external: boolean) => void; machine: string | null; mention: MentionPress };

/**
 * A `hide` call drawn as the Hide part it made (D-72, D-75, B26), with no
 * box and no command; the command the session typed is the hover hint. A new
 * session is a node on the message's rail with its agent's logo, its name and
 * `새 세션`, a mission its chip on a step of the rail (`link`), an opened output
 * as its picture or row, a plan as its steps; a letter is its own node
 * (`RailLetter`). Pressing a chip goes to its place in Hide.
 */
function HidePartLine({ part, command, actions, link = RAIL_ALONE, size = "desktop" }: { part: ThreadHidePart; command: string | null; actions: ThreadPartActions; link?: RailLink; size?: RailSize }) {
  let body: ReactNode;
  switch (part.kind) {
    case "plan":
      body = <div data-desk-thread-line="hide" data-desk-hide-part="plan"><PlanChecklist plan={part.plan} /></div>;
      break;
    case "spawn":
      body = <SpawnLine session={part.session} actions={actions} link={link} size={size} />;
      break;
    case "view":
      body = <div data-desk-thread-line="hide" data-desk-hide-part="view"><DeskOutputs outputs={[actions.outputOf(part.output, part.view_id)]} onOpen={actions.onOutput} /></div>;
      break;
    case "mission":
      body = (
        <RailItem mark="step" link={link} size={size} data-desk-thread-line="hide" data-desk-hide-part="mission">
          <DeskMissionChip mission={part.mission} onOpen={actions.onMission} />
        </RailItem>
      );
      break;
    case "letter":
      // A letter is drawn as its own node, never as a part line (`conversationRows`).
      return null;
  }
  return command && size === "desktop" ? <Hint label={command} reveals contentClassName="font-mono">{body}</Hint> : body;
}

/** A new session the turn started (option D): its chip, its project as its card names it, and a press that goes to it while it has somewhere to go. */
function SpawnLine({ session, actions, link, size }: { session: DeskSessionRef; actions: ThreadPartActions; link: RailLink; size: RailSize }) {
  const facts = useSessionFacts(session);
  const target = sessionTarget(session, facts);
  const open = target ? () => actions.onSession({ ...session, pane_id: target }) : undefined;
  // On the phone the whole line is the press, a finger's height (`NewSessionLine`), so its name is no press of its own.
  return <NewSessionLine name={<SessionChip session={session} look="marked" card={size === "desktop"} onPress={size === "desktop" ? open : undefined} />} label={facts?.name ?? session.name} project={facts?.card?.project.label || null} onPress={open} link={link} size={size} />;
}

/** A plan row of an opened run, opened (B25): the agent's todo list, or the session's own plan. */
function WorkLine({ line, actions }: { line: ThreadLine; actions: ThreadPartActions }) {
  switch (line.kind) {
    case "plan":
      return <AcpPlan entries={line.entries} />;
    case "hide":
      return <HidePartLine part={line.part} command={line.command} actions={actions} />;
    default:
      // A call and a thought open in the run's own list (`RunList`).
      return null;
  }
}

/**
 * The agent's words (mockup v3 section 2), always shown in the agent's message (`ThreadMessage`): Markdown at chat size, `복사` of
 * the original words on every code block, its file paths as chips once the turn has said them. `lit` is the sentence
 * of it a question Hide found asks, lit for a moment after the question line brought it into view (Doop N3 가), and
 * `wash` the press that brought it there: each press lights the whole message once with the found fill, as a quoted
 * post lights, the sentence lit or not.
 */
function AgentWords({ line, words, lit, wash = null, live, rail, now = false, bare = false, size }: { line: Extract<ThreadLine, { kind: "agent" }>; words: Words; lit: MarkdownMark | null; wash?: number | null; live: boolean; rail?: RailLink; /** The running turn's newest step. */ now?: boolean; /** The turn's one step, off the rail. */ bare?: boolean; size?: RailSize }) {
  // The file paths it names become chips once the turn has said them (feedback 2 frame M [2]), and the sessions and
  // projects it names in Desk's spelling their own chips (operator 2026-12-04).
  const files = useFilePathChips(line.text, words.place, live, words.file);
  const named = useMentionChips(line.text, NO_MENTIONS, words.mention);
  const chips = useMemo(() => (named.chips.length === 0 ? files : [...named.chips, ...files]), [named.chips, files]);
  const markers = { "data-desk-thread-line": "agent", "data-desk-thread-message": line.id, "data-desk-thread-lit": lit ? "true" : undefined };
  const washed = wash === null ? null : <FoundWash press={wash} />;
  if (rail) {
    return <RailProgress link={rail} size={size} now={now} bare={bare} {...markers}><div className="relative isolate -mx-xs min-w-0 rounded-md px-xs">{washed}<MarkdownText text={named.text} chips={chips} copyCode={words.copy} mark={lit} /></div></RailProgress>;
  }
  return (
    <div className="min-w-0 text-subhead leading-relaxed" data-conversation-text="true" {...markers}>
      <div className="relative isolate -mx-xs min-w-0 rounded-md px-xs">
        {washed}
        <MarkdownText text={named.text} size="chat" chips={chips} copyCode={words.copy} mark={lit} />
      </div>
    </div>
  );
}

const NO_MENTIONS: readonly DeskMention[] = [];

/**
 * The words the session was given in their message at the left, as every message stands (`ThreadMessage`; D-75), or on the
 * phone in a bubble at the right (`mine`), the words then the files and pictures they sent; whose message it is, the operator's or the bot's that handed the task,
 * is its writer's (`rowWriter`). `found` lights a find's term in them.
 */
function UserLine({ line, mine, found = null, device, pressOf, size }: { line: Extract<ThreadLine, { kind: "user" }>; /** The operator's own words, not the task a bot handed: on the phone a bubble at the right. */ mine: boolean; found?: string | null; device: string | null; pressOf?: MentionPress; size: RailSize }) {
  const { t } = useInterfaceTranslation();
  // The files a composer sent stand over the words, read from the quoted paths it typed before them (B41); a picture
  // this window holds no thumbnail of is read back from the pane's machine.
  const photo = t("desk.thread.image");
  const sent = useMemo(() => lineFiles(line, photo), [line, photo]);
  // One that answers questions reads as each question over its own answer.
  const said = useMemo<readonly SessionAnswer[] | readonly { head?: undefined; words: string }[]>(() => {
    const answers = splitSessionAnswers(sent.words);
    return answers.length > 0 ? answers.map((one) => ({ ...one, words: unquotedMentions(one.words) })) : [{ words: unquotedMentions(sent.words) }];
  }, [sent.words]);
  const read = useSentPictures(sent.files, device);
  // One the record holds is drawn as the record's own images are once it was read back, and is a file's mark until then.
  const [files, readBack] = useMemo(() => {
    const drawn = (file: SentAttachment) => file.record !== undefined && file.preview !== null;
    return [read.filter((file) => !drawn(file)), read.flatMap((file) => (drawn(file) ? file.preview! : []))] as const;
  }, [read]);
  // Its pictures open large over the window, one after another, held by the conversation rather than this row.
  const pictures = useMemo(() => messagePictures(files, line.images, t("desk.thread.image"), readBack), [files, line.images, t, readBack]);
  const openPicture = useOpenPicture();
  const openAt = openPicture ? (at: number) => openPicture(pictures.images, at) : undefined;
  return (
    <div className={cn(MESSAGE_COLUMN, size === "phone" && mine ? cn(MINE_WIDTH, "items-end gap-xs") : "gap-xxs", line.sending !== undefined && "relative")} data-desk-thread-line="user" data-desk-thread-message={line.id} data-origin={line.origin} data-desk-thread-found={found !== null || undefined}>
      {line.sending === undefined ? null : <SendingRing on={onItsWay(line.sending)} className={RING_BESIDE} />}
      {said.map((one, at) => (
        <Fragment key={at}>
          {one.head === undefined ? null : <QuoteBlock quote={one} className={at > 0 ? "mt-sm" : undefined} />}
          {one.words ? (
            <p data-desk-thread-words="true" className={cn("min-w-0 whitespace-pre-wrap break-keep text-subhead leading-relaxed text-foreground", size === "phone" && mine && MINE_BUBBLE)}><MarkedWords words={one.words} mark={found === null ? null : foundMark(one.words, found)} pressOf={pressOf} /></p>
          ) : null}
        </Fragment>
      ))}
      <SentAttachments files={files} size={size === "phone" ? "phone" : undefined} onOpen={openAt ? (index) => { const at = pictures.files[index]; if (at != null) openAt(at); } : undefined} />
      {pictures.blocks.map(({ src, at }) => <ThreadImage key={at} src={src} onOpen={openAt ? () => openAt(at) : undefined} />)}
      {typeof line.sending === "object" ? <SentChoiceRow choice={line.sending} /> : null}
    </div>
  );
}


/**
 * What one row draws (mockup v3 sections 1-5, the activity rail's option B): the operator's words, a piece of the
 * agent's words, the views a turn opened, a question line, where the agent compacted or the foot; or a step on its message's rail (`link`): a
 * run's thought and counts or one of its opened calls, a new session or a mission, a letter, a session's end, or where
 * background work ended.
 */
function RowBody({ row, writer, link, words, lit, found, actions, open, onToggle, foot, turnViews, size }: { row: ConversationRow; writer: SessionWriter | null; link: RailLink; words: Words; lit: Lit | null; found: Found | null; actions: ThreadPartActions; open: ReadonlySet<string>; onToggle: (key: string, aliases?: readonly string[]) => void; foot: (live: ToolLine | null) => ReactNode; turnViews: TurnViews | undefined; size: RailSize }) {
  // A run, a stopped turn's steps and a background end open on the desktop alone: the phone is sent no call's words.
  const opens = size === "desktop";
  const card = size === "desktop";
  // On the phone a name's press reaches a finger's height above and below without moving the line.
  const reach = size === "phone" ? PHONE_REACH : undefined;
  switch (row.kind) {
    case "user":
      return <UserLine line={row.line} mine={writer?.sender.kind === "me"} found={found?.id === row.line.id ? found.term : null} device={words.machine} pressOf={words.mention} size={size} />;
    case "letter": {
      const peer = row.letter.peer;
      const canOpen = peer?.pane_id || row.letter.direction === "received";
      // A letter a bot's thread sent stands in that bot's message, whose head already names it: the node says its kind
      // and first line alone. Every other letter is a node of the agent's message naming the other session, ← its
      // sender or → its addressee (option A, operator 2026-12-04).
      const name = writer?.sender.kind === "bot" ? false
        : peer && letterPeerName(peer) ? <SessionChip session={peer} look="plain" card={card} className={reach} onPress={canOpen ? () => actions.onSession(peer) : undefined} /> : undefined;
      return <RailLetter letter={row.letter} open={open.has(row.letter.key)} onToggle={() => onToggle(row.letter.key)} link={link} name={name} at={row.at} size={size} words={(text) => <MarkedText text={text} pressOf={words.mention} />} />;
    }
    case "notices":
      // Hide's own notices are its log line, no one's message: the line draws its own face column (`HideNotices`).
      return <HideNotices notices={row.notices} open={row.open} onToggle={(key) => onToggle(key)} onToggleRun={() => onToggle(row.key, row.aliases)} size={size} />;
    case "end":
      // The end stands in the agent's message as a letter from that session does, naming the session that ended.
      return <RailEnd end={row.end} link={link} size={size} name={<SessionChip session={row.end.session} look="plain" card={card} className={reach} onPress={() => actions.onSession(row.end.session)} />} />;
    case "text":
      return <AgentWords line={row.line} words={words} lit={lit?.id === row.line.id ? lit.sentence : found?.id === row.line.id ? foundMark(unquotedMentions(row.line.text), found.term) : null} wash={lit?.id === row.line.id ? lit.press : null} live={row.live} />;
    case "progress":
      return <AgentWords line={row.line} words={words} lit={lit?.id === row.line.id ? lit.sentence : found?.id === row.line.id ? foundMark(unquotedMentions(row.line.text), found.term) : null} wash={lit?.id === row.line.id ? lit.press : null} live={false} rail={link} now={row.now} bare={row.bare} size={size} />;
    case "run": {
      const trail = <RunTrail run={row.run} open={opens && row.open} onToggle={opens ? () => onToggle(row.run.key, row.aliases) : undefined} size={size} onCopy={(text) => void words.copy(text, "command")} other={(line) => <WorkLine line={line} actions={actions} />} />;
      // A finished turn's one run stands off the rail as its one line; any other is a step, or hangs under the words before it.
      return <RailRun row={row} link={link} size={size}>{trail}</RailRun>;
    }
    case "trail":
      // A finished turn's steps in one line; the phone opens it too, its runs inside staying shut (no command is sent there).
      return <TrailLine summary={row.summary} open={row.open} onToggle={() => onToggle(row.key)} size={size} />;
    case "part":
      return <HidePartLine part={row.line.part} command={row.line.command} actions={actions} link={link} size={size} />;
    case "views":
      if (turnViews) return turnViews.draw(row.lines.flatMap((line) => line.part.view_id ?? []));
      return (
        <div data-desk-thread-line="hide" data-desk-hide-part="view">
          <DeskOutputs outputs={row.lines.map((line: HideLine & { part: Extract<ThreadHidePart, { kind: "view" }> }) => actions.outputOf(line.part.output, line.part.view_id))} onOpen={actions.onOutput} />
        </div>
      );
    case "question":
      return <QuestionLineView line={row.line} />;
    case "background":
      return (
        <RailItem mark="step" link={link} size={size}>
          <BackgroundEndLine line={row.line} open={opens && row.open} onToggle={opens ? () => onToggle(row.key) : undefined} lead={false} />
        </RailItem>
      );
    case "new_words":
      return <NewWordsLine />;
    case "compaction":
      return <CompactionLine />;
    case "turn_end":
      return <TurnEndLine reason={row.line.reason} workedMs={row.workedMs} />;
    case "foot":
      return foot(row.live);
  }
}

/**
 * The operator's line that draws nothing: no words, no file it sent and no picture this window can show, as a picture
 * left out for its size is. It takes no message and no room, so a page of them draws nothing and the read goes on past
 * it, and the words after it keep their own head.
 */
function drawsNothing(row: ConversationRow): boolean {
  if (row.kind !== "user") return false;
  const sent = lineFiles(row.line, "");
  return !sent.words && sent.files.length === 0 && !row.line.images.some((block) => threadImageSource(block) !== null);
}

/**
 * What the phone draws nothing for (mission-131 phone-rail, kept as the phone drew it before it drew this conversation): a plan or
 * a mission part, which the computer does not send it.
 */
function phoneSkips(row: ConversationRow): boolean {
  return row.kind === "part" && row.line.part.kind !== "spawn";
}

/**
 * How a screen that keeps its own list of the session's Views draws the ones a turn opened (the phone, mission-177): `listed` says
 * which of them that list holds now, `draw` draws them, one row under the turn's words (`viewsUnderWords`).
 */
export type TurnViews = { listed: (id: string) => boolean; draw: (ids: readonly string[]) => ReactNode };
const NO_TURN_VIEWS: TurnViews = { listed: () => false, draw: () => null };



/** A session's message offers its words copied; its box takes no quote (operator 2026-12-03). */
const COPY_ONLY: readonly PostAction[] = ["copy"];

/** The words a message's `글 복사` puts on the clipboard: the operator's as they read them, the agent's as written. */
function copiedWords(row: ConversationRow): string | null {
  if (row.kind === "user") return answeringWords(sentWords(row.line.text).words) || null;
  return row.kind === "text" || row.kind === "progress" ? row.line.text : null;
}

/** The room above the first row and below the last, `--spacing-md`. */
const LIST_PAD = 12;

/** What a press on a message's words still gives to the message: a chip, a box, a code block's `복사`. */
const PRESSABLE = "a, button, input, textarea, select, label, [role='button'], [contenteditable='true']";

/**
 * Leaves a press on a message's words to the browser, so a drag selects across messages as on any page (issue
 * 3101): a message is a read-only editor, which would otherwise take the press and keep the selection inside itself.
 * The press stops above the editor, so the surface is marked for the open layers, as the terminal's is
 * (`useOutsidePressSurface`); a press on something a message draws to be pressed, and a ⌘- or Ctrl-press that opens a
 * link, still reaches it, and a plain click on a link reaches the message's click, which opens it when the press
 * stayed put (`markdownLive`). A copy of a
 * selection that runs past one message is the browser's too, which copies every message it covers; the browser
 * hands a copy to the message the selection starts in, which would copy only its own part. A selection inside one
 * message is still copied by that message, as its Markdown.
 */
function useBrowserSelection(box: RefObject<HTMLDivElement | null>) {
  const surface = useOutsidePressSurface();
  useEffect(() => {
    const element = box.current;
    if (!element) return undefined;
    surface(element);
    const press = (event: MouseEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      // A ⌘- or Ctrl-press is a message's own: it opens the link under it.
      if (event.button !== 0 || event.metaKey || event.ctrlKey || !target?.closest(".cm-content") || target.closest(PRESSABLE)) return;
      event.stopPropagation();
    };
    const messageOf = (node: Node) => (node instanceof Element ? node : node.parentElement)?.closest(".cm-content") ?? null;
    const copy = (event: ClipboardEvent) => {
      const selection = element.ownerDocument.getSelection();
      if (!selection || selection.isCollapsed || selection.rangeCount === 0) return;
      const range = selection.getRangeAt(0);
      const message = messageOf(range.startContainer);
      if (!message || message !== messageOf(range.endContainer)) event.stopPropagation();
    };
    element.addEventListener("mousedown", press, { capture: true });
    element.addEventListener("copy", copy, { capture: true });
    return () => {
      element.removeEventListener("mousedown", press, { capture: true });
      element.removeEventListener("copy", copy, { capture: true });
      surface(null);
    };
  }, [box, surface]);
}

/**
 * The conversation's rows near its scroll viewport (`useDrawnRows`), and its scrolling (B25, issue 3101). The rows of
 * `keep` are drawn wherever they stand (a selection, the lit question, the place being restored) and so is the foot.
 *
 * While the operator is at its end, what the session writes next is brought into view; a page read in above, or a row
 * above the viewport changing height, leaves the rows they are reading where they were (`anchorTo: "end"`); reaching
 * the top asks for the page before. Left above its end for another screen or another session, `scrollKey`'s
 * conversation comes back to the row the operator was reading (`keptScroll`), held there while the rows around it are
 * measured until the operator scrolls (a wheel, a key, a drag or a touch, never the list's own scrolls) or the list is
 * taken somewhere on purpose (`release`: a find's hit, a lit question, the page before); a row the lines no longer hold
 * leaves it at its end.
 */
function useThreadList(ref: RefObject<HTMLDivElement | null>, rows: readonly ConversationRow[], scrollKey: string | null, onReachTop: (() => void) | undefined, keep: readonly RowSpan[], onReachBottom?: () => void, pages?: readonly HeldPage[] | null, hit?: string | null, phone = false) {
  const list = useRef<HTMLOListElement>(null);
  const [kept] = useState(() => (scrollKey === null ? null : keptScroll(scrollKey)));
  const anchor = useRef<ScrollPlace | null>(kept);
  const atEnd = useRef(kept === null);
  const lastTop = useRef(0);
  /** How tall the box was as its end was last put in view: the phone's keyboard, and what folds over the reply under it, change that. */
  const viewed = useRef(0);
  /**
   * Whether that box showed the conversation's end: as it was last laid out, or as the reader's own scroll or a jump on purpose left it.
   * The phone's box is then kept at the end as it changes, whatever moved the scroll meanwhile and though a place is held: the first step
   * of the iPhone's keyboard takes the home bar's room, so the box grows and shrinks by as much in one frame and the browser scrolls it
   * up by that, and a place come back to can be the end as well.
   */
  const endShown = useRef(false);
  // On a phone, programmatic `scrollTop` writes during an active touch drag or momentum scroll cancel iOS WebKit momentum
  // and cause visible stutter, so a row's new height moves the scroll only once the gesture settles.
  const touching = useRef(false);
  const { virtualizer, indexOf, aliasOf } = useDrawnRows({
    scroller: () => ref.current,
    rows,
    estimate: useCallback((index: number) => rowEstimate(rows[index]), [rows]),
    keep,
    held: anchor.current?.anchor ?? null,
    foot: rows.at(-1)?.kind === "foot" ? rows.length - 1 : null,
    pad: LIST_PAD,
    followsEnd: true,
    still: (scrolling) => phone && (touching.current || scrolling),
  });
  // Which way the reader is reading the record, from their own input only (a wheel, a key, a drag or a touch): the list's
  // own scrolls (following the foot, holding a place as rows join or are measured, bringing a find's hit to the middle)
  // steer nothing, and a find's step or `최신으로` ends it.
  const heading = useRef<"older" | "newer" | null>(null);
  const steeredUntil = useRef(0);
  const pressed = useRef(false);
  const lastHeight = useRef(0);
  const steer = (ms = STEER_MS) => {
    steeredUntil.current = Math.max(steeredUntil.current, performance.now() + ms);
  };
  const onPointerDown = () => {
    pressed.current = true;
    const releasePointer = () => {
      pressed.current = false;
      window.removeEventListener("pointerup", releasePointer);
      window.removeEventListener("pointercancel", releasePointer);
    };
    window.addEventListener("pointerup", releasePointer);
    window.addEventListener("pointercancel", releasePointer);
  };
  const onTouchStart = () => {
    touching.current = true;
    anchor.current = null;
    steer(TOUCH_STEER_MS);
  };
  const onTouchMove = () => {
    touching.current = true;
    steer(TOUCH_STEER_MS);
  };
  const onTouchEnd = () => {
    touching.current = false;
    steer(TOUCH_STEER_MS);
  };
  useLayoutEffect(() => {
    const box = ref.current;
    return () => {
      if (box && scrollKey !== null) keepScroll(scrollKey, atEnd.current ? null : (anchor.current ?? scrollPlace(box)));
    };
  }, [scrollKey]);
  // To the foot by its offset, never by a row: a row's place moves as rows are measured, and a scroll aimed at a row
  // is aimed again for seconds, which would take back a reader who scrolled up meanwhile.
  const follow = useCallback(() => {
    const box = ref.current;
    if (box) virtualizer.scrollToOffset(box.scrollHeight);
  }, [ref, virtualizer]);
  const listed = rows.length > 0;
  useLayoutEffect(() => {
    const box = ref.current;
    const element = list.current;
    if (!box || !element) return undefined;
    // The held row is drawn at its estimated place, then placed again as the rows around it are measured; at the foot,
    // the rows growing as they are measured or as words stream in are followed, never fighting an active touch drag.
    const observer = new ResizeObserver((changes) => {
      if (touching.current) return;
      viewed.current = box.clientHeight;
      // A held place is let go only while the rows stand: ones just measured or joined under it are not what the reader saw.
      const [boxMoved, rowsMoved] = [box, element].map((part) => changes.some((change) => change.target === part));
      if (endShown.current && boxMoved && !(anchor.current && rowsMoved)) {
        anchor.current = null;
        atEnd.current = true;
      }
      if (anchor.current) placeAt(box, anchor.current);
      else if (atEnd.current) follow();
      endShown.current = phone && (atEnd.current || box.scrollHeight - box.scrollTop - box.clientHeight < AT_END);
    });
    viewed.current = box.clientHeight;
    observer.observe(element);
    // The phone's keyboard takes the lower part of the conversation, whose end stays in view above it.
    if (phone) observer.observe(box);
    return () => observer.disconnect();
  }, [listed, ref, follow, phone]);
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box || rows.length === 0) return;
    const moved = anchor.current && !indexOf.has(anchor.current.anchor) ? aliasOf.get(anchor.current.anchor) : undefined;
    if (moved !== undefined && anchor.current) anchor.current = { ...anchor.current, anchor: moved };
    const place = anchor.current;
    if (place && !indexOf.has(place.anchor)) {
      anchor.current = null;
      atEnd.current = true;
    } else if (place) {
      placeAt(box, place);
    }
    if (!anchor.current && atEnd.current && !touching.current) follow();
  }, [rows]);
  // A new row is measured after it was drawn at its estimate: on a phone, where the reader's own words come at the press, the end is
  // followed in that same frame, before the observer above is told a frame later.
  const height = virtualizer.getTotalSize();
  useLayoutEffect(() => {
    if (phone && !anchor.current && atEnd.current && !touching.current) follow();
  }, [phone, height, follow]);
  useLayoutEffect(() => {
    heading.current = null;
  }, [hit]);
  const onScroll = () => {
    const box = ref.current;
    if (!box) return;
    // A box that grew and shrank since is no reader leaving its end: the observer, told after this, puts the end in view again.
    if (phone && atEnd.current && !touching.current && box.clientHeight !== viewed.current) return;
    // The held place goes with the reader's own scroll only. The list's own (its lines read again and the box emptied
    // for a moment, rows measured, a page joining) can reach here a frame after the layout that made it, when the
    // held row stands anywhere, so the place stays held and the next layout places it again.
    const reading = pressed.current || touching.current || performance.now() < steeredUntil.current;
    if (anchor.current && (stillAt(box, anchor.current) || !reading)) return;
    anchor.current = null;
    // A scroll down never leaves the foot: rows above it measured taller than their estimates push it down by as
    // much, and only a reader scrolling up leaves the end.
    const down = box.scrollTop >= lastTop.current;
    const held = box.scrollHeight === lastHeight.current;
    lastHeight.current = box.scrollHeight;
    if (held && box.scrollTop !== lastTop.current && reading) heading.current = down ? "newer" : "older";
    lastTop.current = box.scrollTop;
    atEnd.current = touching.current && !down ? false : box.scrollHeight - box.scrollTop - box.clientHeight < AT_END || (atEnd.current && down);
    // A screen reader's scroll tells of no touch: it is the reader's once more stands below the box's top than the whole page could show,
    // since no box that grew within the page moves its scroll that far.
    if (atEnd.current || reading || box.scrollHeight - box.scrollTop > window.innerHeight) endShown.current = phone && atEnd.current;
    if (box.scrollTop < AT_END) onReachTop?.();
    if (box.scrollHeight - box.scrollTop - box.clientHeight < AT_END) onReachBottom?.();
  };
  // A page read in that drew nothing, or too little to scroll, leaves the list at the edge the reader went to with no
  // scroll to say so: the next page that way is asked for at once, until rows move the list or the record's end is
  // reached. Only a page that joined the held ones on the side the reader is reading toward goes on; pages that
  // replaced them (a find's jump, `최신으로`), or joined while the reader steered nowhere (a find's step), go on
  // nowhere. A passive effect, so the
  // rows the page drew have already moved the list (`anchorTo: "end"`) and its caller's layout effects have taken in
  // the core's answer; a failed read moves no page, so it is asked again only on a scroll.
  const heldBefore = useRef(pages);
  useEffect(() => {
    const before = heldBefore.current;
    heldBefore.current = pages;
    const box = ref.current;
    if (!box || !pages?.length || !before?.length) return;
    const holds = (page: HeldPage) => pages.some((held) => held.start === page.start);
    const above = pages[0]!.start !== before[0]!.start && holds(before[0]!);
    const below = pages.at(-1)!.start !== before.at(-1)!.start && holds(before.at(-1)!);
    if (above && heading.current === "older" && box.scrollTop < AT_END) onReachTop?.();
    else if (below && heading.current === "newer" && box.scrollHeight - box.scrollTop - box.clientHeight < AT_END) onReachBottom?.();
  }, [pages]);
  // A list no taller than its box cannot scroll, so a wheel at its edge is the reader's way on.
  const onWheel = (event: { deltaY: number }) => {
    const box = ref.current;
    if (!box || event.deltaY === 0) return;
    steer();
    heading.current = event.deltaY < 0 ? "older" : "newer";
    if (event.deltaY < 0 && box.scrollTop < AT_END) {
      anchor.current = null;
      atEnd.current = false;
      onReachTop?.();
    } else if (event.deltaY > 0 && box.scrollHeight - box.scrollTop - box.clientHeight < AT_END) {
      atEnd.current = true;
      onReachBottom?.();
    }
  };
  // The list taken somewhere on purpose (a find's hit, a lit question, the page before): the held place is let go.
  const release = useCallback(() => {
    anchor.current = null;
    endShown.current = false;
  }, []);
  // `최신으로`: the reader goes to the foot and stays there while the newest page is read in place of the ones held.
  const toEnd = useCallback(() => {
    anchor.current = null;
    atEnd.current = true;
    heading.current = null;
    follow();
  }, [follow]);
  return { list, onScroll, onWheel, onKeyDown: () => steer(), onPointerDown, onTouchStart, onTouchMove, onTouchEnd, virtualizer, toEnd, release };
}

/** How long after a key the scrolls that follow are the reader's own. */
const STEER_MS = 250;
/** How long after a touch ends momentum scrolls that follow still count as the reader's own. */
const TOUCH_STEER_MS = 1_000;

/** A page the conversation holds, by where it begins in the record. */
type HeldPage = { start: number };

/** How long the sentence a question asks stays lit after the question line brought it into view (Doop N3 가). */
const LIT_MS = 2_000;

const NO_OPEN: ReadonlySet<string> = new Set();
const NO_ROWS: readonly ConversationRow[] = [];

/** The message a pressed tray row went to, the sentence of it lit (none for a question kept without its sentence, or running work), the row (a question or a piece of running work), and which press it was. */
type Lit = { id: string; sentence: MarkdownMark | null; ask: string; press: number };

/** The message a find's hit is in, by its line id, and the term found; `at` names the hit, so each step brings its message into view again. */
export type Found = { id: string; term: string; at: string };

/** The message `id` of the conversation in `box`, its lit stretch when one is drawn. */
function litMessage(box: RefObject<HTMLDivElement | null>, id: string): HTMLElement | null {
  const message = box.current?.querySelector<HTMLElement>(`[data-desk-thread-message="${CSS.escape(id)}"]`);
  return message?.querySelector<HTMLElement>("[data-markdown-lit]") ?? message ?? null;
}


/** The default a caller without questions gets, one array, so nothing reads it as changed. */
const NO_ASKS: readonly AskLine[] = [];

/** The thread's clipboard and file chips, kept stable, so a message's Markdown is drawn again only when its words change. */
function useWords(onCopy: CopyText, place: AnswerPlace | null, onFile: ThreadPartActions["onFile"], machine: string | null, onSession: ThreadPartActions["onSession"], onThread: ThreadPartActions["onThread"]): Words {
  const latest = useRef({ onCopy, onFile, onSession, onThread });
  latest.current = { onCopy, onFile, onSession, onThread };
  const copy = useCallback<CopyText>((text, what) => latest.current.onCopy(text, what), []);
  const file = useCallback((found: FoundAnswerPath, external: boolean) => latest.current.onFile?.(found, external), []);
  // Whether a thread's chip opens is known when it is drawn, so one with nothing to open it reads as words that open nothing.
  const threads = onThread !== undefined;
  const mention = useCallback<MentionPress>((named) => {
    if (named.kind === "session") return () => latest.current.onSession({ name: named.name, mark: named.mark ?? null, agent_kind: named.agent_kind ?? null, pane_id: named.id });
    return named.kind === "thread" && threads ? () => latest.current.onThread?.(Number(named.id)) : undefined;
  }, [threads]);
  return useMemo(() => ({ copy, place: onFile ? place : null, file, machine, mention }), [copy, place, onFile, file, machine, mention]);
}

/**
 * A thread (D-61, D-75, B25-B27, B29): the session's record as turns, what
 * the agent's own screen asks at its end (a choice card answered in place),
 * the questions Hide found in one line above the input box (Doop B4, N 2), and
 * the box that types into its terminal. Its state is in the head, said once.
 * A record that cannot be read says why in one line and offers the
 * terminal; one being read, or with nothing in it yet, says so in one quiet
 * line. A session asleep has no box (`composer` null): its caller dims the
 * record and wakes it from the sleep card over it.
 */
export function ThreadView<C extends RunningChild = AgentRow>({ job, agent = job?.agent_kind ?? null, running = false, unfinished = false, row = null, childRows, lines, reading = false, failure = null, bots = NO_BOTS, composer, inputBox, ask = null, asks = NO_ASKS, onAsk, onAnswer, answering = null, views, trayFold, foot = null, workingSince = null, onTerminal, onReachTop, olderLeft = false, pages = null, scrollKey = null, found = null, onReachBottom, onLatest, machine = null, turnViews, newWords = null, size = "desktop", workingPhase = null, face = ROW_FACE as unknown as SessionFace<C>, ...actions }: {
  job: DeskJob | null;
  /** The session's agent, whose logo is the face of its messages and whose name heads them; its card's when not given. */
  agent?: string | null;
  /** The session's agent works now, as its sidebar row says (`ThreadPanel` decides it): the working line and the live fold follow it. */
  running?: boolean;
  /** The phone's: the lines are a kept copy whose last turn had not ended, so its words stay in view and nothing is drawn as running. */
  unfinished?: boolean;
  /** When the session's running turn started (its row's last prompt), for the working line's time. */
  workingSince?: number | null;
  /** What the working line says the turn does, where the caller knows what the record does not show (a Mac before the turn names a running command); the record's last line decides otherwise. */
  workingPhase?: WorkingPhase | null;
  /** The session's row, whose counts the `도는 중` tray over the input box reads (`runningWork`); none draws no tray. */
  row?: RunningRow | null;
  /** The rows the tray names the session's children from, by pane. */
  childRows?: ReadonlyMap<string, C>;
  /** How the tray draws a running child: from the snapshot's row when not given (`ROW_FACE`), the phone's from its own row. */
  face?: SessionFace<C>;
  lines: readonly ThreadLine[];
  /** The record is still being read: `lines` is not the thread yet. */
  reading?: boolean;
  failure?: ThreadReadFailure | null;
  /** The bots its input can come from: the one that handed it its task heads that first message, a thread's letter is its bot's. */
  bots?: SessionBots;
  /**
   * The input box: its words and files, the `/` and `@` menus Desk's composer has (`useComposerMenus`), and the bar
   * under it (`SessionAgentBar`); over it the pane's waiting line (`queue`, PRD desk-queue D-05), and with `onStop`
   * ■ stands in send's place while the agent works, ↵ still sending (B10). Null while the session sleeps: nothing is
   * typed into it until it is awake.
   */
  composer: null | { value: string; tray: ComposerTray; focused?: boolean; held?: boolean; notice?: string | null; textRef?: Ref<HTMLTextAreaElement>; menus?: ComposerMenus; /** The question the next message answers, at the box's top (`AnswerBand`). */ band?: ReactNode; bar?: ReactNode; queue?: ReactNode; /** The box's key for dictation (`DeskComposer` `voice`). */ voice?: string | null; onStop?: () => void; onChange: (value: string, caret: number) => void; onCaret?: (caret: number) => void; onSend: () => void };
  /**
   * For a screen that draws its own input box (the phone's reply bar), in `composer`'s place: handed the tray over the box, which
   * it stands directly over its field, so the tray reads as one with the box as Desk's does.
   */
  inputBox?: (tray: ReactNode) => ReactNode;
  /** What the agent's own screen asks, at the conversation's end, answered in place (the choice card, PRD desk-2-ui B14). */
  ask?: ReactNode;
  /** The questions Hide found that still wait on the operator, oldest first (`open_asks`, the list 내 차례 reads); a view with none (an ended session's record) draws no question line. */
  asks?: readonly AskLine[];
  /** 무시하기 and 되돌리기 on one of `asks`, as 내 차례 does it for the session; without it (the phone) a question has no `×`. */
  onAsk?: (id: string, status: "open" | "dismissed") => void;
  /** `답하기` on one of `asks`: the box's next message answers it; and the one it answers now (`ThreadAsks`). */
  onAnswer?: (ask: AskLine) => void;
  answering?: string | null;
  /** The Views not looked at yet that the tray over the box lists as 볼 것 (`ThreadAsks`' `views`). */
  views: TrayViews | null;
  /** How that tray folds under the phone's keyboard (`ThreadAsks`' `fold`). */
  trayFold?: BoxFold;
  /** Drawn in the input box's place, as an ended session's `이어서 하기` is. */
  foot?: ReactNode;
  /** The session's terminal, which a record it cannot read points to; none for a session whose pane is gone. */
  onTerminal?: () => void;
  /** The conversation was scrolled to its top: the page before it can be read. */
  onReachTop?: () => void;
  /** The record holds pages before the ones read, which `onReachTop` reads. */
  olderLeft?: boolean;
  /** The pages held, oldest first: a page that joins them and leaves the list still at the edge the reader went to asks for the next page that way. */
  pages?: readonly HeldPage[] | null;
  /** Which conversation this is, so the place it was left at comes back with it; none keeps no place. */
  scrollKey?: string | null;
  /** The message a find's hit is in, kept drawn and lit while the find shows it. */
  found?: Found | null;
  /** The conversation was scrolled to its end: the page after it can be read (a find moved the pages back). */
  onReachBottom?: () => void;
  /** The pages end before the record does: `최신으로` reads it again from its newest page. */
  onLatest?: () => void;
  /** The machine the session runs on, from which a picture the operator sent it is read back; this one when absent. */
  machine?: string | null;
  /** The phone's: the first line that came since the person last had the conversation in sight, over which `여기부터 새 말` stands. */
  newWords?: string | null;
  /** The phone's: the Views a turn opened, drawn from its own list of them; none when not given. The desktop draws its tiles. */
  turnViews?: TurnViews;
  /**
   * The phone's (`phone`): its rail at the phone's reading size, no card on a name, no run or stopped turn that opens (the
   * phone is sent no call's words), and no row for a plan or a mission part, which the phone is not sent.
   */
  size?: RailSize;
} & ThreadPartActions) {
  const { t } = useInterfaceTranslation();
  const phoneViews = turnViews ?? NO_TURN_VIEWS;
  const box = useRef<HTMLDivElement>(null);
  const hover = useMessageHover();
  const selected = useSelectedRows(box);
  useBrowserSelection(box);
  const turns = useMemo(() => conversationTurns(lines), [lines]);
  // What ↑ calls back into the box: the operator's own messages the record holds.
  const sent = useMemo(() => sessionSent(lines), [lines]);
  const words = useWords(actions.onCopy, actions.place ?? null, actions.onFile, machine, actions.onSession, actions.onThread);
  // Which runs, letters and Hide's notices the operator unfolded, by key: the conversation's, so a fold outlives its rows leaving the viewport.
  const [open, setOpen] = useState<ReadonlySet<string>>(NO_OPEN);
  // A run is open by any key it was known by (`runKeys`), so a fold takes them all away and an unfold adds its own.
  const toggle = useCallback((key: string, aliases: readonly string[] = [key]) => setOpen((now) => {
    const next = new Set(now);
    const wasOpen = aliases.some((one) => next.has(one));
    for (const one of aliases) next.delete(one);
    if (!wasOpen) next.add(key);
    return next;
  }), []);
  // Where each question was asked, decided once for the line (`askPlace`): found, not known until the pages before are read, or gone.
  const settled = !reading && failure === null;
  // What the session still runs, and where each piece started: the newest message written by the time it started
  // (`workPlace`); one with no start time has no place to go to.
  const work = useMemo(() => runningWork(row, lines, childRows), [row, lines, childRows]);
  const places = useMemo(() => new Map<string, ReturnType<typeof askPlace> | ReturnType<typeof workPlace>>([
    ...asks.map((ask) => [ask.id, askPlace(turns, ask, { olderLeft, settled })] as const),
    ...(work?.items ?? []).flatMap((item) => (item.since === null ? [] : [[item.id, workPlace(turns, item.since, { olderLeft, settled })] as const])),
  ]), [asks, work, turns, olderLeft, settled]);
  const gone = useMemo(() => new Set(asks.filter((ask) => places.get(ask.id)?.state === "gone").map((ask) => ask.id)), [asks, places]);
  // A pressed question not found yet reads the pages before, one at a time, until it is found or gone; a gone one does nothing.
  const [seek, setSeek] = useState<{ id: string; press: number } | null>(null);
  const [lit, setLit] = useState<Lit | null>(null);
  // The working line Desk's conversation draws too (feedback 1 c3), until the turn ends or waits on the operator, and the agent's own question.
  const working = running && !reading && !failure;
  // Words said here while the record is read stand alone at the foot, where its last message will be.
  const last = lines.at(-1);
  const said = last?.kind === "user" && last.sending !== undefined ? last.id : null;
  const early = reading && said !== null;
  const listed = (settled || early) && lines.length > 0;
  // A row keeps the key it was drawn with while one of its keys still names it (`carryKeys`), so the list keeps its
  // measured height and the place being read when a run grows at its start; only the last drawing's keys are kept.
  const drawnKeys = useRef<ReadonlySet<string>>(new Set());
  // Every row's message is decided in the same pass, over all the rows, so a drawn row groups as it would with every
  // row drawn; the grouping is one constant step a row (0.06 ms for 5,000 rows, review round 2 L1), run only when the
  // rows are built again.
  const { rows, placed } = useMemo(() => {
    const all = listed ? carryKeys(conversationRows(turns, { working, unfinished, open, handed: bots.handed !== null, foot: working || ask !== null }), drawnKeys.current) : NO_ROWS;
    const built = size === "phone" ? viewsUnderWords(all.filter((one) => !phoneSkips(one)), phoneViews.listed) : all;
    const marked = newWords === null ? built : withNewWords(built, turns, newWords);
    return { rows: marked, placed: conversationMessages(marked, bots, drawsNothing) };
  }, [listed, turns, working, unfinished, open, bots, ask !== null, size, phoneViews, newWords]);
  useLayoutEffect(() => {
    drawnKeys.current = new Set(rows.map((row) => row.key));
  }, [rows]);
  const agentName = agentProductName(agent) ?? t("desk.thread.agent");
  // A selection's rows stay drawn while it stands, and so does the message a question lights while it is lit.
  const litId = lit?.id ?? null;
  const shownId = found?.id ?? null;
  const keep = useMemo<RowSpan[]>(() => [...(selected ? [selected] : []), ...(litId ? [[litId, litId] as const] : []), ...(shownId ? [[shownId, shownId] as const] : [])], [selected, litId, shownId]);
  const scroller = useThreadList(box, rows, scrollKey, onReachTop, keep, onReachBottom, pages, found?.at ?? null, size === "phone");
  // Words said here bring the conversation to its end, where they stand, wherever the reader was.
  useLayoutEffect(() => {
    if (said !== null) scroller.toEnd();
  }, [said]);
  // A fold of a turn's one line, a run, a letter or a background end the conversation no longer holds (its page let go)
  // is forgotten with it.
  useEffect(() => {
    if (!settled || open.size === 0) return;
    const held = new Set(turns.flatMap((turn) => [`${turn.key}~trail`, ...(turn.user ? [turn.user.id, noticesKey(turn.user.id)] : []), ...turn.items.flatMap((item) => (item.kind === "run" ? runKeys(item.run) : item.kind === "letter" ? [item.letter.key] : item.kind === "background" ? [item.line.at] : []))]));
    if ([...open].some((key) => !held.has(key))) setOpen(new Set([...open].filter((key) => held.has(key))));
  }, [turns, open, settled]);
  const goTo = ({ id }: AskLine | RunningItem<C>) => {
    const place = places.get(id);
    if (!place || place.state === "gone") return;
    setSeek((now) => ({ id, press: Math.max(now?.press ?? 0, lit?.press ?? 0) + 1 }));
  };
  // A child session's row opens that session, as its chip does.
  const openChild = (item: RunningItem<C>) => {
    if (item.kind !== "session") return;
    actions.onSession(face.ref(item.child));
  };
  const canGo = (item: RunningItem<C>) => {
    const place = places.get(item.id);
    return place !== undefined && place.state !== "gone";
  };
  useEffect(() => {
    if (!seek) return;
    const place = places.get(seek.id);
    if (!place || place.state === "gone") {
      setSeek(null);
      return;
    }
    if (place.state === "found") {
      setSeek(null);
      setLit({ id: place.line.id, sentence: place.sentence, ask: seek.id, press: seek.press });
      return;
    }
    if (olderLeft) {
      // At the top, the page before reads in above, where the operator is taken to look.
      scroller.release();
      if (box.current) box.current.scrollTop = 0;
      onReachTop?.();
    }
  }, [seek, places, olderLeft, onReachTop]);
  useEffect(() => {
    if (!lit) return undefined;
    // The message is drawn wherever it stands while it is lit, then brought to the middle; its sentence is drawn lit a
    // frame later, inside the message's own editor, and is what is brought there once drawn.
    scroller.release();
    const stop = bringToMiddle(() => litMessage(box, lit.id));
    const timer = window.setTimeout(() => setLit(null), LIT_MS);
    return () => {
      stop();
      window.clearTimeout(timer);
    };
  }, [lit]);
  // A find's hit stays lit while the find shows it, and each step brings its message to the middle.
  const foundAt = found?.at ?? null;
  const foundId = found?.id ?? null;
  useEffect(() => {
    if (!foundAt || !foundId) return undefined;
    scroller.release();
    return bringToMiddle(() => litMessage(box, foundId));
  }, [foundAt, foundId]);
  // The one working mark (mockup v3 section 1): the working line, and in it the call that runs now (not on the
  // phone, which is sent no command or path); its time is the turn's, from the one start the core gave it, whatever call runs now.
  const phase = workingPhase ?? conversationPhase(turns.at(-1));
  const footNode = (live: ToolLine | null) => (
    <div className="flex min-w-0 flex-col gap-md">
      {working ? (
        <div className="flex min-w-0 flex-col" data-conversation-working="true">
          <WorkingLine phase={phase} since={workingSince} beside={live && size === "desktop" ? <LiveCall line={live} /> : null} />
        </div>
      ) : null}
      {ask}
    </div>
  );
  // The phone's message form (`ThreadMessage` and `MessageAside`, option B, operator 2026-12-07): its face on the head row.
  const phoneForm = size === "phone" ? ("phone" as const) : undefined;
  // The one tray over the box (Doop B4, N 2): the questions, the Views to look at and what the session still runs.
  const tray = <ThreadAsks tucked={size === "desktop"} fold={trayFold} asks={asks} onGo={goTo} onSet={onAsk} onAnswer={onAnswer} answering={answering} lit={seek?.id ?? lit?.ask ?? null} gone={gone} views={views} running={work ? { work, onGo: goTo, onOpen: openChild, canGo, lit: seek?.id ?? lit?.ask ?? null, face } : null} />;
  return (
    <PicturePreview>
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-thread={job?.id ?? ""} data-thread-size={size}>
      <div ref={box} onScroll={scroller.onScroll} onWheel={scroller.onWheel} onKeyDown={scroller.onKeyDown} onPointerDown={scroller.onPointerDown} onTouchStart={scroller.onTouchStart} onTouchMove={scroller.onTouchMove} onTouchEnd={scroller.onTouchEnd} onTouchCancel={scroller.onTouchEnd} data-desk-thread-conversation="true" className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto overscroll-contain [overflow-anchor:none]">
        {listed ? (
          // Only the rows near the viewport are drawn, each where its measured height puts it (issue 3101).
          // A wide panel reads in a centered column of the editor's measure (mockup v3 section 6); a narrow one fills.
          <ol ref={scroller.list} className={cn("relative mx-auto w-full max-w-(--size-editor-measure) min-w-0 shrink-0", early && "mt-auto")} style={{ height: scroller.virtualizer.getTotalSize() }} data-desk-thread-lines={lines.length}>
            {scroller.virtualizer.getVirtualItems().map((item) => {
              const row = rows[item.index]!;
              const { writer, grouped, ends, at, head, timed, link } = placed[item.index]!;
              // A step that joins the step before keeps its room inside the rail, so the rail runs on unbroken; a
              // message's first row takes the message's own room, and a row that joins it from a turn of its own the
              // joined room, each inside the message, so the message lights unbroken.
              const empty = drawsNothing(row);
              // The phone's conversations are one chat: my words stand at the right in a bubble, as in a bot's.
              const mine = size === "phone" && writer?.sender.kind === "me";
              const body = <RowBody row={row} writer={writer} link={link} words={words} lit={lit} found={found} actions={actions} open={open} onToggle={toggle} foot={footNode} turnViews={size === "phone" ? phoneViews : undefined} size={size} />;
              const copy = copiedWords(row);
              return (
                <li key={item.key} ref={scroller.virtualizer.measureElement} data-index={item.index} data-thread-row={row.key} data-scroll-anchor={row.key} data-desk-thread-turn={row.turn || undefined} className="absolute inset-x-0 flex min-w-0 flex-col" style={{ top: item.start }}>
                  {empty ? null : row.kind === "notices" || row.kind === "new_words" ? body : writer === null ? <MessageAside size={phoneForm}>{body}</MessageAside> : (
                    <ThreadMessage
                      face={writerFace(writer.sender, agent)}
                      name={mine ? null : writerName(writer.sender, { me: t("desk.list.me"), agent: agentName })}
                      at={at}
                      grouped={grouped}
                      ends={ends}
                      room={messageRoom(row, link)}
                      timed={timed}
                      lit={hover.lit(head)}
                      onHover={(on) => hover.hover(head, on)}
                      // A message's `글 복사` lights on a pointer's rest, which a phone has not: there its words are selected and copied.
                      tools={copy && size === "desktop" ? <PostTools actions={COPY_ONLY} onAction={() => void actions.onCopy(copy, "message")} /> : null}
                      size={phoneForm}
                      mine={mine}
                      data-desk-message={writer.sender.kind}
                    >
                      {body}
                    </ThreadMessage>
                  )}
                </li>
              );
            })}
          </ol>
        ) : (
          <div className={cn("mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 shrink-0 flex-col gap-md py-md", size === "phone" ? "px-lg" : "px-md")}>
            {failure ? (
              <p role="alert" className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs text-caption" data-desk-thread-failure={failure}>
                <CircleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-warning" />
                <span className="min-w-0 text-subtle-foreground">{t(failure === "no_record" ? "desk.thread.readFailed.no_record" : "desk.thread.readFailed.refused")}</span>
                {onTerminal ? <Button variant="text-link" size="inline" onClick={onTerminal}>{t("desk.thread.toTerminal")}</Button> : null}
              </p>
            ) : reading ? (
              <p role="status" className={cn("animate-pulse text-muted-foreground", size === "phone" ? "text-body" : "text-caption")} data-desk-thread-reading="true">{t("desk.thread.reading")}</p>
            ) : (
              <p className="text-caption text-muted-foreground" data-desk-thread-empty="true">{t("desk.thread.empty")}</p>
            )}
            {working ? <WorkingLine phase={phase} since={workingSince} /> : null}
            {ask}
          </div>
        )}
      </div>
      {size === "phone" ? <LatestButton box={box} beyond={onLatest !== undefined} onLeave={scroller.release} onLatest={() => { scroller.toEnd(); onLatest?.(); }} /> : onLatest ? (
        <div className="mx-auto flex w-full max-w-(--size-editor-measure) min-w-0 justify-center pb-xs">
          <Button variant="outline" size="sm" className="rounded-full shadow-overlay" onClick={() => { scroller.toEnd(); onLatest(); }} data-thread-latest="true">
            <ArrowDownIcon aria-hidden="true" />
            {t("shell.conversationLatest")}
          </Button>
        </div>
      ) : null}
      {foot ?? (composer ? (
        <div className="mx-auto flex w-full max-w-(--size-editor-measure) shrink-0 flex-col gap-xs px-sm pb-sm">
          {composer.queue}
          <div className="flex min-w-0 flex-col">
            {tray}
            <div className="relative min-w-0">
              <DeskComposer
                value={composer.value}
                label={t("desk.thread.composerLabel", { title: job?.title ?? "" })}
                placeholder={t(composer.band ? "desk.asks.write" : "desk.thread.placeholder")}
                band={composer.band}
                textRef={composer.textRef}
                tray={composer.tray}
                focused={composer.focused || composer.menus?.menuOpen}
                held={composer.held}
                notice={composer.notice}
                menu={composer.menus?.menu}
                menuOpen={composer.menus?.menuOpen}
                menuEmpty={composer.menus?.menuEmpty}
                menuIds={composer.menus?.menuIds}
                onMenuOpenChange={composer.menus?.onMenuOpenChange}
                onKeyDown={composer.menus?.onKeyDown}
                sent={sent}
                voice={composer.voice}
                onChange={composer.onChange}
                onCaret={composer.onCaret}
                onSend={composer.onSend}
                answering={composer.onStop !== undefined}
                stopHint={t("desk.queue.stopHint")}
                onStop={composer.onStop}
              >
                {composer.bar}
              </DeskComposer>
            </div>
          </div>
        </div>
      ) : inputBox ? inputBox(tray) : null)}
    </div>
    </PicturePreview>
  );
}
