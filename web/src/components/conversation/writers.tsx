// Whose message each row of a session's conversation is and which steps share a rail: the one rule a session's
// thread on the desktop (beside Desk, a pane's conversation mode) and the phone's conversation both lay their rows out
// by (mission-131 phone-rail: the phone draws the desktop's messages and rail, never a copy of them).

import type { ReactNode } from "react";
import { letterThread } from "../../desk";
import { AgentMark } from "../../AgentMark";
import { BotFace, MyFace, type DeskBotFaceOf } from "../bot-mark";
import { JOINED_ROOM, messageGroups, type MessageWriter } from "./thread-message";
import { onRail, railLinks, standsApart, type RailLink } from "./rail";
import type { ConversationRow, Letter, RowGap } from "./rows";

/**
 * The bots a session's input can come from (operator 2026-12-04): `handed`, the bot whose thread handed the session its
 * task, null for a session no card names a bot for and while the window holds a later part of the record than its
 * start, whose first message is no handed task; `ofThread`, the bot of the thread a letter came from, null for a thread this
 * window cannot place.
 */
export type SessionBots = { handed: SessionBot | null; ofThread: (thread: number) => SessionBot | null };

/** A bot as a session draws it: its face, and its id, which tells two bots of one name apart. */
export type SessionBot = DeskBotFaceOf & { id: string };

export const NO_BOTS: SessionBots = { handed: null, ofThread: () => null };

/** Whose message a row is: the operator's, the session's agent's, or a bot's. */
export type Sender = { kind: "me" } | { kind: "agent" } | { kind: "bot"; bot: SessionBot };
export type SessionWriter = MessageWriter & { sender: Sender };

const ME: Sender = { kind: "me" };
const AGENT: Sender = { kind: "agent" };

/**
 * Who writes a row of a session's conversation, by where its input came from (operator 2026-12-04): the words the
 * operator typed are mine, the task a bot handed and a letter its thread sent are that bot's, and Hide's own notice is
 * Hide's; another session is never a speaker (option A of the letters in a conversation, operator 2026-12-04), so a
 * letter it sent and the end Hide's doorbell wrote for it are nodes of the agent's message, as the agent's words, its
 * calls and their lines, the letters it sent, what Hide did, the Views, a question and the foot are; Hide's own notices
 * are no one's message either, but Hide's log line (`HideNotices`, operator 2026-12-06); a letter from a
 * thread this window cannot place, where background work ended, where the agent compacted and where a turn was cut
 * short stand in the messages' column as no one's.
 */
export function rowWriter(row: ConversationRow, bots: SessionBots): SessionWriter | null {
  switch (row.kind) {
    case "user":
      return row.handed && bots.handed ? botWriter(bots.handed, row.line.atMs) : { key: "me", at: row.line.atMs, sender: ME };
    case "text":
    case "progress":
      return { key: "agent", at: row.line.atMs, sender: AGENT };
    case "letter":
      return row.letter.direction === "received" ? letterWriter(row.letter, row.at, bots) : { key: "agent", at: null, sender: AGENT };
    case "end":
      return { key: "agent", at: row.end.atMs, sender: AGENT };
    case "notices":
    case "background":
    case "new_words":
    case "compaction":
    case "turn_end":
      return null;
    case "run":
    case "trail":
    case "part":
    case "views":
    case "question":
    case "foot":
      return { key: "agent", at: null, sender: AGENT };
  }
}

/**
 * A received letter's writer: the bot whose thread sent it (no one for a thread this window cannot place), else the agent
 * it came to. A notice Hide itself sent never reaches here: it is its own log line (`notices`).
 */
function letterWriter({ from, peer }: Letter, at: number | null, bots: SessionBots): SessionWriter | null {
  const thread = letterThread(from ?? "") ?? (peer ? letterThread(peer.name) : null);
  if (thread === null) return { key: "agent", at, sender: AGENT };
  const bot = bots.ofThread(thread);
  return bot ? botWriter(bot, at) : null;
}

/** A bot's writer, one message per bot: two bots may share a name, so its id keys it and its name only heads it. */
function botWriter(bot: SessionBot, at: number | null): SessionWriter {
  return { key: `bot:${bot.id}`, at, sender: { kind: "bot", bot } };
}

/** The face a writer's message stands beside: `나`, the session's agent's logo (`agent`) or the bot's face. */
export function writerFace(sender: Sender, agent: string | null): ReactNode {
  switch (sender.kind) {
    case "me":
      return <MyFace />;
    case "agent":
      return <AgentMark kind={agent} className="size-(--size-control)! rounded-md" />;
    case "bot":
      return <BotFace bot={sender.bot} size="message" />;
  }
}

/** The name a writer's message heads with, `me` and `agent` being the operator's and the session's agent's. */
export function writerName(sender: Sender, names: { me: string; agent: string }): ReactNode {
  switch (sender.kind) {
    case "me":
      return names.me;
    case "agent":
      return names.agent;
    case "bot":
      return sender.bot.name;
  }
}

/** A row's place in its conversation's messages: whose message it joins (`messageGroups`) and how it stands on the rail. */
export type RowPlace = ReturnType<typeof messageGroups<ConversationRow, SessionWriter>>[number] & { link: RailLink };

/**
 * Every row's message and rail in one pass over the rows, so a row groups as it would with every row drawn: a turn is
 * one answer, as a bot's reply is, its rows one message however long it took, with no time of their own in the face
 * column (`MessageWriter.message`); the steps that follow one another in one message share one rail (option B), and
 * words and anything else off it break it. `drawsNothing` names a row the screen draws nothing for, which takes no
 * message, so the words after it keep their own head.
 */
export function conversationMessages(rows: readonly ConversationRow[], bots: SessionBots, drawsNothing: (row: ConversationRow) => boolean = () => false): RowPlace[] {
  const groups = messageGroups(rows, (row) => {
    if (drawsNothing(row)) return null;
    const writer = rowWriter(row, bots);
    return writer && { ...writer, message: row.turn };
  });
  const links = railLinks(rows.map((row, index) => ({ rail: onRail(row), joins: groups[index]!.grouped, apart: standsApart(row) })));
  return groups.map((group, index) => ({ ...group, link: links[index]! }));
}

/** The room above a row, the space the conversation keeps between turns, a turn's things and an opened run's lines. */
const GAP: Record<RowGap, string> = { none: "", turn: "pt-lg", part: "pt-sm", foot: "pt-md" };

/**
 * The room a row of a message keeps above itself, inside the message so the message stands unbroken: none for a step
 * that joins the step before on the rail (the rail keeps its room), the joined room for a row that joins its writer's
 * message from a turn of its own, else its row's gap.
 */
export function messageRoom(row: ConversationRow, link: RailLink): string {
  if (link.above) return "";
  return row.gap === "turn" ? JOINED_ROOM : GAP[row.gap];
}
