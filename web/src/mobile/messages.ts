// A session's conversation as the phone is sent it (docs/UI_BEHAVIOR.md, The phone app; mission-135 tray-phone): the lines the
// desktop's reader makes of the computer's updates, which the desktop's conversation (`ThreadView`) draws at the phone's size, and
// the bots its letters can name. Pure, so a practice chapter and a scene read the same lines as the phone's detail.
import { threadLines, type DeskOutput, type DeskSessionRef, type ThreadHidePart, type ThreadLine } from "../desk";
import { hidePart } from "../threadView";
import { NO_BOTS, type SessionBots } from "../components/conversation/writers";
import { MESSAGE_CHARS, messageUpdates, type AgentKey, type Conversation, type PhoneAgent, type PhoneBot, type PhoneThreadRow } from "./protocol";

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
    // An opened View is known by its id alone, whatever it shows (a change too, which the desktop's conversation leaves the command it
    // was): the phone is sent no path, and draws the row its own list holds of it (`TurnViews`).
    if (part.kind === "view" && part.view_id) {
      parts[id] = { kind: "view", output: UNREAD_VIEW, view_id: part.view_id, target: `view:${part.view_id}` };
      continue;
    }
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

/** What a View's part holds beside its id, which nothing on the phone draws. */
const UNREAD_VIEW: DeskOutput = { id: "", kind: "doc", label: "", thumb: null, seen: true, pr_state: null, device_id: null, checkout: null, path: null, url: null };

/** Words within `MESSAGE_CHARS` characters, counted as hided counts them, with `…` once cut. */
function cutWords(text: string): string {
  const characters = Array.from(text);
  return characters.length > MESSAGE_CHARS ? `${characters.slice(0, MESSAGE_CHARS).join("")}…` : text;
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
