// A conversation as the phone draws it (docs/UI_BEHAVIOR.md, The phone app; mockup v3 sections 1, 2, 4, 5): the same lines,
// turns and rows as the desktop's conversation (`conversationTurns`, `conversationRows`), drawn with the same parts at the
// phone's width, and the operator's bubble with the files this phone sent. Drawn only, with no connection, so a practice
// chapter draws the same rows as the phone's detail.
import { memo, useMemo } from "react";
import { threadLines, type DeskSessionRef, type ThreadHidePart, type ThreadLine } from "../desk";
import { hidePart } from "../threadView";
import { AgentText } from "../components/conversation/agent-text";
import { LetterBand } from "../components/conversation/letter-band";
import { SessionEndLine } from "../components/conversation/session-end-line";
import { CompactionLine } from "../components/conversation/compaction-line";
import { QuestionLineView } from "../components/conversation/question-line";
import { RAIL_ALONE, RailProgress } from "../components/conversation/rail";
import { BackgroundEndLine, ToolRunLine } from "../components/conversation/tool-lines";
import { Button } from "../components/ui/button";
import type { ConversationRow, RowGap, UserLine } from "../components/conversation/rows";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { renderMarkdown } from "./markdown";
import { MESSAGE_CHARS, messageTime, messageUpdates, type AgentKey, type Conversation, type ConversationMessage, type PhoneAgent } from "./protocol";
import { SentFiles } from "./Attachments";
import type { NamedFile } from "./sentReplies";
import type { SentFile } from "./uploads";

/** Memoized: a message never changes once it arrived, so its Markdown is parsed once. */
export const MessageItem = memo(function MessageItem({ message, timed, files }: {
  message: ConversationMessage;
  timed: boolean;
  /** The files an operator's message attached (Doop 09), drawn over its bubble; its `text` is then the words after them. */
  files?: readonly (SentFile | NamedFile)[];
}) {
  const { t } = useInterfaceTranslation();
  const time = timed && message.at_ms > 0 ? (
    <time dateTime={new Date(message.at_ms).toISOString()} className={cn("block pt-xs font-mono text-body text-muted-foreground", message.who === "you" && "text-right")}>
      {messageTime(message.at_ms)}
    </time>
  ) : null;
  if (message.who === "stopped") {
    return (
      <li data-phone-message="stopped" className="text-body text-muted-foreground">
        {t("mobile.stopped")}
      </li>
    );
  }
  if (message.who === "you") {
    return (
      <li data-phone-message="you" className="flex flex-col items-end">
        {files ? <SentFiles files={files} /> : null}
        {/* The operator's words stand right, in a rounded bubble, as Doop 02 draws them; a message of files alone draws none. */}
        {message.text.trim().length > 0 || !files?.length ? (
          <p className={OPERATOR_BUBBLE}>{message.text}</p>
        ) : null}
        {time}
      </li>
    );
  }
  return <AgentMessage message={message} time={time} />;
});

/** The operator's words on the phone, standing right in a rounded bubble (Doop 02): an agent's conversation and a bot's thread. */
export const OPERATOR_BUBBLE = "max-w-5/6 whitespace-pre-wrap break-keep rounded-xl bg-secondary px-lg py-sm text-body leading-normal text-foreground wrap-anywhere";

function AgentMessage({ message, time }: { message: ConversationMessage; time: React.ReactNode }) {
  const { t } = useInterfaceTranslation();
  const body = useMemo(() => renderMarkdown(message.text), [message.text]);
  return (
    <li data-phone-message="agent">
      <div className="space-y-sm break-keep wrap-anywhere text-body leading-normal text-foreground">
        {body}
        {message.truncated ? <p className="text-muted-foreground">{t("mobile.truncated")}</p> : null}
      </div>
      {time}
    </li>
  );
}


/** The room above a row, as the desktop's conversation keeps it between turns, a turn's things and its foot. */
const GAP: Record<RowGap, string> = { none: "", turn: "pt-lg", part: "pt-sm", member: "pt-xs", foot: "pt-md" };

/**
 * What the phone draws of a conversation (mockup v3 sections 1, 2, 4, 5): the lines the desktop's reader makes of the same
 * updates (`threadLines`) with each `hide` call as its part (`hidePart`), and the session a letter names placed among this
 * phone's agents. A computer before the thread sends words alone, which become the same updates (`messageUpdates`).
 */
export function phoneLines(conversation: Conversation, agents: readonly PhoneAgent[]): { lines: ThreadLine[]; at: ReadonlyMap<string, number>; keys: ReadonlyMap<string, AgentKey> } {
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
  const at = new Map(updates.flatMap(({ id, update }) => ("_meta" in update && update._meta?.hide?.at_ms ? [[`u${id}`, update._meta.hide.at_ms] as const] : [])));
  // The pieces of one message, which may come in several frames, are joined above; the joined words keep what a message
  // keeps on every computer (`MESSAGE_CHARS`), the rest cut and `…` saying so.
  const lines = threadLines(pieces, parts, session, updates.map(({ id }) => String(id))).map((line) => ((line.kind === "agent" || line.kind === "user") && line.text.length > MESSAGE_CHARS ? { ...line, text: cutWords(line.text) } : line));
  return { lines, at, keys };
}

/** Words within `MESSAGE_CHARS` characters, counted as hided counts them, with `…` once cut. */
function cutWords(text: string): string {
  const characters = Array.from(text);
  return characters.length > MESSAGE_CHARS ? `${characters.slice(0, MESSAGE_CHARS).join("")}…` : text;
}

/** An operator's line as the message the phone's bubble draws: its words, its photos by count and its files by name. */
function userMessage(line: UserLine, at: number): ConversationMessage {
  return {
    id: 0,
    who: line.origin === "interrupted" ? "stopped" : "you",
    text: line.text,
    truncated: false,
    at_ms: at,
    images: line.images.filter((block) => block.type === "image" && !block.uri).length,
    files: line.images.flatMap((block) => (block.type === "image" && block.uri ? [block.uri] : [])),
  };
}

/** The agent's words, led by ●, in the phone's Markdown at its reading size; the time closes a turn's last words. */
const PhoneAgentText = memo(function PhoneAgentText({ text, at, progress = false }: { text: string; at: number | null; progress?: boolean }) {
  const body = useMemo(() => renderMarkdown(text), [text]);
  if (progress) return <RailProgress link={RAIL_ALONE}><div className="space-y-sm">{body}</div></RailProgress>;
  return (
    <div data-phone-message="agent">
      <AgentText className="text-body leading-normal">
        <div className="space-y-sm break-keep wrap-anywhere text-foreground">{body}</div>
      </AgentText>
      {at ? <time dateTime={new Date(at).toISOString()} className="block pt-xs font-mono text-body text-muted-foreground">{messageTime(at)}</time> : null}
    </div>
  );
});

/**
 * One row of the phone's conversation, drawn with the desktop's parts: the operator's bubble with its files (`files`), a
 * letter's band that opens in place and whose name opens that session's detail, the agent's words, a run's gray line (it does
 * not open: what ran stays on the computer), background work that failed, where the agent compacted, the agent's own question line, or the foot
 * (`foot`). A new session, a mission and
 * an opened View are drawn on the head and on 볼 것, not here.
 */
export function PhoneConversationRow({ row, timed, at, open, onToggle, onSession, files, foot }: {
  row: ConversationRow;
  /** The turn's last words, which the time closes. */
  timed: boolean;
  at: ReadonlyMap<string, number>;
  open: ReadonlySet<string>;
  onToggle: (key: string) => void;
  onSession: (name: string) => (() => void) | null;
  files: (message: ConversationMessage) => { message: ConversationMessage; files?: readonly (SentFile | NamedFile)[] } | null;
  foot: React.ReactNode;
}) {
  const body = (() => {
    switch (row.kind) {
      case "user": {
        const shown = files(userMessage(row.line, at.get(row.line.id) ?? 0));
        return shown ? <ol><MessageItem message={shown.message} files={shown.files} timed /></ol> : null;
      }
      case "letter": {
        const name = row.letter.peer?.name ?? null;
        const press = name ? onSession(name) : null;
        return <LetterBand className="-mx-md" letter={row.letter} open={open.has(row.letter.key)} onToggle={() => onToggle(row.letter.key)} name={press && name ? <Button variant="text" size="inline" className="pointer-events-auto min-w-0 truncate font-semibold underline-offset-2 hover:underline" data-phone-letter-session onClick={press}>{name}</Button> : undefined} />;
      }
      case "end": {
        const press = onSession(row.end.session.name);
        return <SessionEndLine end={row.end} name={press ? <Button variant="text" size="inline" className="min-w-0 truncate underline-offset-2 hover:underline" data-phone-end-session onClick={press}>{row.end.session.name}</Button> : undefined} />;
      }
      case "text":
        return <PhoneAgentText text={row.line.text} at={timed ? row.line.atMs : null} />;
      case "progress":
        return <PhoneAgentText text={row.line.text} at={null} progress />;
      case "run":
        return <ToolRunLine run={row.run} open={false} />;
      case "question":
        return <QuestionLineView line={row.line} />;
      // A background failure, by its kind and result alone: the Mac sends no other end, and nothing of what ran.
      case "background":
        return <BackgroundEndLine line={row.line} open={false} />;
      case "compaction":
        return <CompactionLine />;
      case "foot":
        return foot;
      default:
        return null;
    }
  })();
  if (body === null) return null;
  return <li className={cn("min-w-0", GAP[row.gap])} data-phone-row={row.kind}>{body}</li>;
}
