// A conversation as the phone draws it (docs/UI_BEHAVIOR.md, The phone app; mission-131 phone-rail): the desktop's
// conversation, laid out by its rule (`conversationTurns`, `conversationRows`, `conversationMessages`) and drawn with its
// parts at the phone's width: each writer's message under its face, name and time (`ThreadMessage`), a message's steps on
// one activity rail (`RailRun`, `NewSessionLine`, `RailLetter`, `RailEnd`) at the phone's reading size (`size="phone"`),
// and the agent's words in the phone's Markdown. Drawn only, with no connection, so a practice chapter draws the same
// rows as the phone's detail.
import { useMemo, type ReactNode } from "react";
import { threadLines, type DeskSessionRef, type ThreadHidePart, type ThreadLine } from "../desk";
import { hidePart } from "../threadView";
import { AgentMark } from "../AgentMark";
import { agentProductName } from "../agentAdapters";
import { CompactionLine } from "../components/conversation/compaction-line";
import { TurnEndLine } from "../components/conversation/turn-end-line";
import { NewSessionLine } from "../components/conversation/new-session-line";
import { QuestionLineView } from "../components/conversation/question-line";
import { RailEnd, RailItem, RailLetter, RailProgress, RailRun } from "../components/conversation/rail";
import { MessageAside, ThreadMessage } from "../components/conversation/thread-message";
import { conversationMessages, messageRoom, NO_BOTS, writerFace, writerName, type RowPlace, type SessionBots } from "../components/conversation/writers";
import { BackgroundEndLine } from "../components/conversation/tool-lines";
import { SessionChip } from "../components/desk/session-chip";
import { conversationRows, conversationTurns, type ConversationRow, type UserLine } from "../components/conversation/rows";
import { HideNotices } from "../components/conversation/hide-notice";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { renderMarkdown } from "./markdown";
import { MESSAGE_CHARS, messageUpdates, type AgentKey, type Conversation, type ConversationMessage, type PhoneAgent, type PhoneBot, type PhoneThreadRow, type PhoneThreadUpdate } from "./protocol";
import { SentFiles } from "./Attachments";
import type { NamedFile } from "./sentReplies";
import type { SentFile } from "./uploads";
import { MarkedWords } from "../components/desk/desk-chat";

/** The operator's words on the phone, standing right in a rounded bubble (Doop 02): a bot's thread. */
export const OPERATOR_BUBBLE = "max-w-5/6 whitespace-pre-wrap break-keep rounded-xl bg-secondary px-lg py-sm text-body leading-normal text-foreground wrap-anywhere";

/**
 * What the phone draws of a conversation (mockup v3 sections 1, 2, 4, 5): the lines the desktop's reader makes of the same
 * updates (`threadLines`) with each `hide` call as its part (`hidePart`), and the session a letter names placed among this
 * phone's agents. A computer before the thread sends words alone, which become the same updates (`messageUpdates`).
 */
export function phoneLines(conversation: Conversation, agents: readonly PhoneAgent[]): { lines: ThreadLine[]; keys: ReadonlyMap<string, AgentKey> } {
  const updates = conversation.updates.length > 0 ? conversation.updates : messageUpdates(conversation.messages);
  const keys = new Map<string, AgentKey>();
  const session = (name: string): DeskSessionRef => {
    const place = conversation.sessions[name];
    const agent = place ? agents.find((one) => one.pane_id === place.pane_id && one.device_id === place.machine) : undefined;
    if (place?.pane_id) keys.set(agent?.title ?? name, { device_id: place.machine, pane_id: place.pane_id });
    if (agent) return { name: agent.title, mark: agent.mark, agent_kind: agent.agent_kind, pane_id: agent.pane_id };
    return { name: place?.name ?? name, mark: null, agent_kind: null, pane_id: place?.pane_id || null };
  };
  const parts: Record<string, ThreadHidePart> = {};
  for (const [id, part] of Object.entries(conversation.parts)) {
    const drawn = hidePart(part, { session, plan: null, missions: undefined });
    if (drawn) parts[id] = drawn;
  }
  // A file the operator's message names by its path stays one of its pieces, by its name: the reader keeps images alone.
  const pieces = updates.map(({ update }) => (update.sessionUpdate === "user_message_chunk" && update.content.type === "resource_link" ? { ...update, content: { type: "image" as const, data: "", mimeType: "", uri: update.content.name } } : update));
  // The pieces of one message, which may come in several frames, are joined above; the joined words keep what a message
  // keeps on every computer (`MESSAGE_CHARS`), the rest cut and `…` saying so.
  const lines = threadLines(pieces, parts, session, updates.map(({ id }) => String(id))).map((line) => ((line.kind === "agent" || line.kind === "user") && line.text.length > MESSAGE_CHARS ? { ...line, text: cutWords(line.text) } : line));
  return { lines, keys };
}

/** Words within `MESSAGE_CHARS` characters, counted as hided counts them, with `…` once cut. */
function cutWords(text: string): string {
  const characters = Array.from(text);
  return characters.length > MESSAGE_CHARS ? `${characters.slice(0, MESSAGE_CHARS).join("")}…` : text;
}

/** An operator's line as the message `files` reads: its words, its photos by count and its files by name. */
function userMessage(line: UserLine): ConversationMessage {
  return {
    id: 0,
    who: "you",
    text: line.text,
    truncated: false,
    at_ms: line.atMs ?? 0,
    images: line.images.filter((block) => block.type === "image" && !block.uri).length,
    files: line.images.flatMap((block) => (block.type === "image" && block.uri ? [block.uri] : [])),
  };
}

/** The files an operator's message attached as this phone shows them, with the words after them; null for a message that shows nothing. */
export type ShownFiles = (message: ConversationMessage) => { message: ConversationMessage; files?: readonly (SentFile | NamedFile)[] } | null;

/**
 * A row the phone draws nothing for, which then takes no message and no rail: the Views a turn opened (볼 것 shows them),
 * a plan or a mission part (the computer sends the phone neither), an opened run's call (the phone opens no run), and the
 * operator's message with no words and no file this phone can show.
 */
export function phoneDrawsNothing(row: ConversationRow, files: ShownFiles): boolean {
  switch (row.kind) {
    case "views":
    case "work":
      return true;
    case "part":
      return row.line.part.kind !== "spawn";
    case "user":
      return files(userMessage(row.line)) === null;
    default:
      return false;
  }
}

/**
 * The bots a session's conversation on the phone can name, from the bots and thread rows the phone already holds
 * (mission-135 hide-notice, verify F1): a letter from a thread it lists is that thread's bot's message, under its face
 * and name, as on the desktop; one from a thread outside its rows is no one's, as the desktop draws a thread it cannot
 * place. The phone is sent no card, so it knows no bot that handed the session its task.
 */
export function phoneBots(held: { bots: readonly PhoneBot[]; rows: readonly PhoneThreadRow[] } | null): SessionBots {
  if (!held) return NO_BOTS;
  return {
    handed: null,
    ofThread: (thread) => {
      const row = held.rows.find((one) => one.number === thread);
      const bot = row ? held.bots.find((one) => one.id === row.bot) : undefined;
      return bot ? { id: bot.id, name: bot.name, default: bot.default, look: bot.look, photo: null } : null;
    },
  };
}

/** The rows the phone draws, each with its message and rail by the desktop's rule (`conversationMessages`), with the bots it can name (`phoneBots`). */
export function phoneMessages(rows: readonly ConversationRow[], files: ShownFiles, bots: SessionBots = NO_BOTS): { rows: ConversationRow[]; places: RowPlace[] } {
  const drawn = rows.filter((row) => !phoneDrawsNothing(row, files));
  return { rows: drawn, places: conversationMessages(drawn, bots) };
}

/** The agent's words in the phone's Markdown, at the desktop conversation's reading size unless a rail step sets its own. */
function PhoneWords({ text, rail = false }: { text: string; rail?: boolean }) {
  const body = useMemo(() => renderMarkdown(text), [text]);
  return <div className={rail ? "min-w-0 space-y-sm break-keep wrap-anywhere" : "min-w-0 space-y-sm break-keep text-subhead leading-relaxed wrap-anywhere text-foreground"} data-phone-message="agent">{body}</div>;
}

/**
 * A session's name in a rail step's line that opens its detail: the desktop's plain chip, with no card on a screen with
 * no pointer, reaching a finger's height above and below without moving the line (`--size-touch-target`).
 */
function SessionPress({ session, onPress }: { session: DeskSessionRef; onPress: () => void }) {
  return <SessionChip session={session} look="plain" card={false} onPress={onPress} className="-my-[calc((var(--size-touch-target)_-_1lh)_/_2)] py-[calc((var(--size-touch-target)_-_1lh)_/_2)]" />;
}

/** What one row draws inside its message: the desktop's part for it at the phone's size, or the phone's own words and files. */
function PhoneRowBody({ row, place, open, onToggle, onSession, files, foot }: Omit<PhoneRowProps, "agent">) {
  const { link } = place;
  switch (row.kind) {
    case "user": {
      const shown = files(userMessage(row.line));
      if (!shown) return null;
      return (
        <div className="flex min-w-0 flex-col items-start gap-xs" data-phone-message="you">
          {shown.message.text.trim() ? <p className="min-w-0 whitespace-pre-wrap break-keep text-subhead leading-relaxed text-foreground wrap-anywhere"><MarkedWords words={shown.message.text} /></p> : null}
          {shown.files ? <SentFiles files={shown.files} /> : null}
        </div>
      );
    }
    case "text":
      return <PhoneWords text={row.line.text} />;
    case "progress":
      return <RailProgress link={link} size="phone"><PhoneWords text={row.line.text} rail /></RailProgress>;
    case "run":
      // A run does not open on the phone: what ran stays on the computer.
      return <RailRun run={row.run} open={false} link={link} size="phone" />;
    case "part": {
      if (row.line.part.kind !== "spawn") return null;
      const session = row.line.part.session;
      const press = onSession(session.name);
      const name = (
        <span className="inline-flex min-w-0 items-baseline gap-xs">
          {session.agent_kind ? <AgentMark kind={session.agent_kind} className="size-(--size-icon-sm)! self-center" /> : null}
          <span className="min-w-0 truncate">{session.name}</span>
        </span>
      );
      return <NewSessionLine name={name} label={session.name} project={null} onPress={press ?? undefined} link={link} size="phone" data-phone-spawn={session.name} />;
    }
    case "letter": {
      const peer = row.letter.peer;
      const press = peer ? onSession(peer.name) : null;
      // A letter a bot sent stands in that bot's message, whose head already names it.
      const name = place.writer?.sender.kind === "bot" ? false : press && peer ? <SessionPress session={peer} onPress={press} /> : undefined;
      return <RailLetter letter={row.letter} open={open.has(row.letter.key)} onToggle={() => onToggle(row.letter.key)} link={link} name={name} at={row.at} size="phone" />;
    }
    case "notices":
      return <HideNotices notices={row.notices} open={row.open} onToggle={onToggle} onToggleRun={() => onToggle(row.key)} size="phone" />;
    case "end": {
      const press = onSession(row.end.session.name);
      return <RailEnd end={row.end} link={link} size="phone" name={press ? <SessionPress session={row.end.session} onPress={press} /> : undefined} />;
    }
    case "question":
      return <QuestionLineView line={row.line} />;
    // A background failure, by its kind and result alone: the computer sends no other end, and nothing of what ran.
    case "background":
      return (
        <RailItem mark="step" link={link} size="phone">
          <BackgroundEndLine line={row.line} open={false} lead={false} />
        </RailItem>
      );
    case "compaction":
      return <CompactionLine />;
    // The turn's steps do not open on the phone, as a run does not: what ran stays on the computer.
    case "turn_end":
      return <TurnEndLine reason={row.line.reason} workedMs={row.workedMs} />;
    case "foot":
      return foot;
    case "views":
    case "work":
      return null;
  }
}

type PhoneRowProps = {
  row: ConversationRow;
  /** Its message and rail, from every row the phone draws (`conversationMessages`). */
  place: RowPlace;
  /** The session's agent kind, whose logo and name head the agent's messages. */
  agent: string | null;
  open: ReadonlySet<string>;
  onToggle: (key: string) => void;
  onSession: (name: string) => (() => void) | null;
  files: ShownFiles;
  foot: ReactNode;
};

/**
 * One row of the phone's conversation in its message (`ThreadMessage`, under its writer's face, name and time) or, for a
 * row that is no one's (where the agent compacted, a background end, a stopped turn's word), beside the messages
 * (`MessageAside`): the operator's words with the files this phone sent, the agent's words, a run, a new session, a
 * letter that opens in place and whose name opens that session's detail, a session's end, a question line, or the foot.
 */
export function PhoneConversationRow({ agent, className, ...props }: PhoneRowProps & { className?: string }) {
  const { t } = useInterfaceTranslation();
  const { row, place } = props;
  const body = <PhoneRowBody {...props} />;
  const { writer } = place;
  return (
    <li className={cn("min-w-0", className)} data-phone-row={row.kind}>
      {row.kind === "notices" ? body : writer === null ? <MessageAside>{body}</MessageAside> : (
        <ThreadMessage
          face={writerFace(writer.sender, agent)}
          name={writerName(writer.sender, { me: t("desk.list.me"), agent: agentProductName(agent) ?? t("desk.thread.agent") })}
          // No message is written at the epoch: a scene's message with no time (0) heads with none.
          at={place.at || null}
          grouped={place.grouped}
          ends={place.ends}
          room={messageRoom(row, place.link)}
          data-phone-writer={writer.sender.kind}
        >
          {body}
        </ThreadMessage>
      )}
    </li>
  );
}

const NONE_OPEN: ReadonlySet<string> = new Set();
const NO_UPDATES: readonly PhoneThreadUpdate[] = [];
const noop = () => {};

/**
 * A few messages as the phone's conversation draws them, for a scene that shows the phone (What's new, a practice
 * chapter): the same rows, messages and parts as a session's conversation, read from the words alone as a computer
 * before the thread sends them, or from `updates`, the thread a computer sends, whose calls stand on the activity rail.
 * `files` are the files each operator's message attached, by its place in `messages`; each row takes `rowClassName`, so a
 * scene can move a row in as it comes.
 */
export function PhoneMessages({ messages, updates = NO_UPDATES, agent, files = [], className, rowClassName }: { messages: readonly ConversationMessage[]; updates?: readonly PhoneThreadUpdate[]; agent: string | null; files?: readonly (readonly (SentFile | NamedFile)[] | undefined)[]; className?: string; rowClassName?: string }) {
  const { t } = useInterfaceTranslation();
  const shown = useMemo<ShownFiles>(() => (message) => {
    const at = messages.findIndex((one) => one.who === "you" && one.text === message.text);
    const attached = files[at];
    if (attached?.length) return { message, files: attached };
    return message.text.trim() ? { message } : null;
  }, [messages, files]);
  const { rows, places } = useMemo(() => {
    const { lines } = phoneLines({ messages: [...messages], updates: [...updates], parts: {}, sessions: {}, before: null }, []);
    return phoneMessages(conversationRows(conversationTurns(lines), { working: false, open: NONE_OPEN, handed: false, foot: false }), shown);
  }, [messages, updates, shown]);
  return (
    <ol aria-label={t("mobile.tab.conversation")} className={cn("flex flex-col", className)}>
      {rows.map((row, index) => (
        <PhoneConversationRow key={row.key} className={rowClassName} row={row} place={places[index]!} agent={agent} open={NONE_OPEN} onToggle={noop} onSession={() => null} files={shown} foot={null} />
      ))}
    </ol>
  );
}
