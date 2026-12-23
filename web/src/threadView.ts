// The open session thread as one conversation (PRD session-docs-and-assistant
// B25-B29): the core keeps the pages before the live one in
// `session_thread_history` and the page the session is still writing in
// `session_thread`, each on its own revision; the screen draws them as one.

import type { TFunction } from "i18next";
import { letterKindOf, lineIdOf, threadLines, type AcpSessionUpdate, type DeskOutput, type DeskSessionRef, type ThreadHidePart, type ThreadLine, type ThreadReadFailure } from "./desk";
import { missionCounts, missionTurn } from "./missions";
import { heldBy } from "./components/mission-hold";
import { hasScheme, isHtmlFile } from "./address";
import { fileAddressPath } from "./terminalLinks";
import type { AgentRow, MissionsSnapshot, PlansSnapshot, PlanView, SessionThreadFindSection, SessionThreadHistorySection, SessionThreadSection, ThreadPart, ThreadSession, ThreadUpdate } from "./snapshot";
import { missionListed, type Notices } from "./notices";

export type ThreadConversation = {
  /** Every update the thread holds, oldest first. */
  updates: ThreadUpdate[];
  /** The Hide part of each tool call that made one, by tool call id; a later page's reading of a call wins. */
  parts: Record<string, ThreadPart>;
  /** Where each session the thread names runs, by the name as written; a later page's placing wins. */
  sessions: Record<string, ThreadSession>;
  /**
   * Each update's name, which neither a page read in above, the live page filling and joining the kept ones, nor the
   * oldest kept page being let go moves, and a record replaced at the same path never reuses: its page's record file,
   * where the page begins in it and its place in the page, whatever stands before it. A screen keeps a line's fold, its measured height and the place a reader stands at by it.
   */
  ids: string[];
};

const EMPTY: ThreadConversation = { updates: [], parts: {}, sessions: {}, ids: [] };

/**
 * The thread's conversation. Kept pages of another generation belong to a
 * thread that closed and are left out, so a screen never draws one thread's
 * pages under another's head.
 */
export function threadConversation(thread: SessionThreadSection | null, history: SessionThreadHistorySection | null): ThreadConversation {
  if (!thread || thread.state === "closed") return EMPTY;
  const pages = [...(history?.generation === thread.generation ? history.pages : []), ...(thread.tail ? [thread.tail] : [])];
  if (pages.length === 0) return EMPTY;
  return {
    updates: pages.flatMap((page) => page.updates),
    parts: Object.assign({}, ...pages.map((page) => page.parts)) as Record<string, ThreadPart>,
    sessions: Object.assign({}, ...pages.map((page) => page.sessions)) as Record<string, ThreadSession>,
    ids: pages.flatMap((page) => page.updates.map((_, index) => `${page.record}@${page.start}:${index}`)),
  };
}

/**
 * The line a find's current hit is in, while the pages it is on are held: the operator's or the agent's words whose
 * first update stands at or before the hit's (`threadLines` joins a message's chunks from its first), with the term
 * to light and the hit's name, which each step changes. Null while its page is still being read.
 */
export function threadFound(thread: SessionThreadSection | null, history: SessionThreadHistorySection | null, lines: readonly ThreadLine[], find: SessionThreadFindSection | null): { id: string; term: string; at: string } | null {
  if (!thread || !find?.current || find.generation !== thread.generation || find.term === "") return null;
  const { ids } = threadConversation(thread, history);
  const at = `${find.current.record}@${find.current.start}:${find.current.update}`;
  const id = lineHolding(ids, lines, at);
  return id === null ? null : { id, term: find.term, at };
}

/** The line of words that update `at` of `ids` is part of; null while the updates do not hold it. */
export function lineHolding(ids: readonly string[], lines: readonly ThreadLine[], at: string): string | null {
  const place = ids.indexOf(at);
  if (place < 0) return null;
  const index = new Map(ids.map((id, position) => [lineIdOf(id), position]));
  let id: string | null = null;
  for (const line of lines) {
    if (line.kind !== "user" && line.kind !== "agent") continue;
    const first = index.get(line.id);
    if (first === undefined) continue;
    if (first > place) break;
    id = line.id;
  }
  return id;
}

/**
 * Why the input box cannot send now, or null when it can: the pane no longer
 * runs the thread's session, or the last words are still on their way (one
 * input at a time).
 */
export function threadInputHeld(thread: SessionThreadSection | null): "pane_changed" | "pane_gone" | "in_flight" | "closed" | null {
  if (!thread || thread.state === "closed" || !thread.pane_id) return "closed";
  if (thread.pane === "changed") return "pane_changed";
  if (thread.pane === "gone") return "pane_gone";
  if (thread.input?.state === "sending") return "in_flight";
  return null;
}

/** The sections a thread's parts are found in, apart from the rows: a screen redraws the thread when only these move. */
export type ThreadHeld = { plans?: PlansSnapshot; missions?: MissionsSnapshot; notices?: Notices };

/** What a thread's screen draws from the core's sections: its lines, and whether its record is still being read or could not be read. */
export type ThreadScreen = { lines: ThreadLine[]; reading: boolean; failure: ThreadReadFailure | null };

/**
 * The thread as its screen draws it (B25-B27): the conversation's lines with
 * each `hide` call drawn as the Hide part it made, found in Hide's own state
 * by the names the record wrote (B26). A part Hide cannot draw truly (a
 * mission it does not hold, a diff View, a call with no target) stays the
 * command it was. A plan is drawn once, at its last change, as it is now;
 * the plan calls before it stay commands.
 */
export function threadScreen(thread: SessionThreadSection | null, history: SessionThreadHistorySection | null, held: ThreadHeld, rows: readonly AgentRow[]): ThreadScreen {
  const conversation = threadConversation(thread, history);
  const byPane = new Map(rows.map((row) => [row.pane_id, row]));
  const session = (name: string): DeskSessionRef => {
    const place = conversation.sessions[name];
    const row = place ? byPane.get(place.pane_id) : undefined;
    if (row) return { name: row.identity_label, mark: row.mark, agent_kind: row.agent_kind, pane_id: row.pane_id };
    return { name: place?.name ?? name, mark: null, agent_kind: null, pane_id: place?.pane_id || null };
  };
  const plan = thread?.pane_id ? (held.plans?.items.find((one) => one.pane_id === thread.pane_id) ?? null) : null;
  const lastPlan = [...conversation.updates].reverse().find((update) => update.sessionUpdate === "tool_call" && conversation.parts[update.toolCallId as string]?.kind === "plan")?.toolCallId as string | undefined;
  const parts: Record<string, ThreadHidePart> = {};
  for (const [id, part] of Object.entries(conversation.parts)) {
    const drawn = hidePart(part, { session, plan: id === lastPlan ? plan : null, missions: held.missions, notices: held.notices });
    if (drawn) parts[id] = drawn;
  }
  return {
    lines: threadLines(conversation.updates as unknown as AcpSessionUpdate[], parts, session, conversation.ids),
    reading: thread?.state === "loading",
    failure: thread?.state === "failed" ? thread.failure : null,
  };
}

export function hidePart(part: ThreadPart, found: { session: (name: string) => DeskSessionRef; plan: PlanView | null; missions: MissionsSnapshot | undefined; notices?: Notices }): ThreadHidePart | null {
  switch (part.kind) {
    case "plan":
      return found.plan ? { kind: "plan", plan: found.plan, target: "plan" } : null;
    case "spawn": {
      const named = part.agent_id ?? part.name;
      if (!named) return null;
      // A spawn receipt identifies the session. The requested name only labels the line until Hide places it.
      const placed = part.agent_id ? found.session(part.agent_id) : { name: named, mark: null, agent_kind: null };
      const session = { ...placed, name: placed.mark === null ? (part.name ?? placed.name) : placed.name, nameIsLabel: true };
      return { kind: "spawn", session, target: `spawn:${named}` };
    }
    case "letter": {
      // The core takes the addressee from the command's answer or from the exact reply's ledger entry.
      const peer = part.to === null ? null : found.session(part.to);
      return { kind: "letter", peer, body: (part.body ?? "").trim(), letterKind: letterKindOf(part.letter_kind), target: `letter:${peer?.pane_id ?? part.to ?? part.reply_to ?? ""}` };
    }
    case "view": {
      const output = viewOutput(part.view, part.target, part.view_id ?? null);
      // The View its answer named is the one thing opened, however its path was typed.
      return output ? { kind: "view", output, view_id: part.view_id ?? null, target: `view:${part.view_id ?? part.target}` } : null;
    }
    case "mission": {
      const mission = part.mission ? (found.missions?.items.find((one) => one.id === part.mission) ?? null) : null;
      if (!mission) return null;
      const { done, total } = missionCounts(mission);
      const delay = heldBy(mission);
      return { kind: "mission", target: `mission:${mission.id}`, mission: { id: mission.id, title: mission.title, status: mission.status, done, total, turn: missionTurn(mission, found.notices ? missionListed(found.notices, mission.id) : false), delay: delay?.line ?? null, delay_until_unix_ms: delay?.until ?? null } };
    }
  }
}

const IMAGE = /\.(png|jpe?g|gif|webp|svg|avif)$/i;
/** A path from a root, a folder, home or a drive, which `hide browser open` never reads as a host. */
const PATH_START = /^(?:[/\\.~]|[a-z]:[/\\])/iu;

/**
 * An opened View as 결과물 draws it (D-65): a page or a file by its target; a
 * diff is not an output. Whether the operator saw it is not in the record, so
 * it carries no unseen dot. A page's target is what the call typed, which
 * `hide browser open` read as written when it names its scheme, else as a
 * file when one is there and as a host otherwise: a page of a file is the
 * file it shows, drawn and opened as a file is. `id` is the View the call's
 * answer named, else the target.
 */
function viewOutput(view: "browser" | "file" | "diff", target: string, viewId: string | null): DeskOutput | null {
  if (view === "diff") return null;
  const output = { id: viewId ?? target, thumb: null, seen: true, pr_state: null, device_id: null, checkout: null };
  const file = view === "file" ? target : fileOfPage(target);
  // Where the session's call named it: a page's address, or a file as typed, read on this machine (D-65, B31).
  if (file === null) return { ...output, kind: "page", label: target.replace(/^[a-z]+:\/\//i, ""), path: null, url: target };
  const kind = view === "browser" ? "page" : IMAGE.test(file) ? "image" : "doc";
  return { ...output, kind, label: file.split(/[\\/]/).filter(Boolean).at(-1) ?? file, path: file, url: null };
}

/**
 * The file a page's typed target names, or null for a web address (or a
 * `file:` address of another host). The call read a target with no scheme as
 * a file only when one was there, which the record does not keep, so such a
 * target is a file only where it can name nothing else: a path from a root, a
 * folder, home or a drive, or a page file (`out/mockup.html`); `example.com`
 * and `github.com/o/r/pull/1` stay the addresses they were. A host whose path
 * ends in a page file (`example.com/index.html`) reads as that file: only the
 * call's own look at its folder could tell the two apart, and a page file is
 * what an agent opens by far the most.
 */
function fileOfPage(target: string): string | null {
  if (/^file:/iu.test(target)) return fileAddressPath(target);
  if (hasScheme(target)) return null;
  return PATH_START.test(target) || isHtmlFile(target) ? target : null;
}

/**
 * What a conversation's find bar counts for `term`: `찾는 중` while the core reads the record, why it stopped short, or
 * the hit shown of all it found (`+` when the record holds more than was searched); nothing before the term is searched,
 * nor while the find section is another conversation's (`ours`).
 */
export function threadFindCount(find: SessionThreadFindSection | null, ours: (find: SessionThreadFindSection) => boolean, term: string, t: TFunction<"translation">): string {
  if (!find || !ours(find) || find.term !== term || term.trim() === "") return "";
  if (find.searching) return t("shell.findSearching");
  const count = `${find.index}/${find.total}${find.truncated ? "+" : ""}`;
  if (find.unavailable_reason === "record_changed") return t("shell.findRecordChanged");
  if (find.unavailable_reason) return `${count} · ${t("shell.findUnavailable")}`;
  return count;
}
