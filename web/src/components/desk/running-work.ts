import type { ThreadLine } from "../../desk";
import type { AgentRow, DescendantCounts, DeskThreadRow, RowTurn, SubagentRow } from "../../snapshot";
import { subagentsOf } from "../subagent-row";

/** What the `도는 중` tray reads from a session's row: the counts the core publishes for it, and its children. */
export type RunningRow = Pick<AgentRow, "subagents" | "subagent_rows" | "lineage_child_pane_ids"> & { turn?: RowTurn | null; direct_child_counts?: Pick<DescendantCounts, "working"> };

/**
 * What the tray reads of a session it names as running: its pane, its turn and its latest prompt. Desk's and a pane's
 * conversation hand the snapshot's row (`AgentRow`), the phone its own row of the same agent, each drawn by the
 * screen's own row part (`SessionFace` in `thread-asks.tsx`).
 */
export type RunningChild = { pane_id: string; turn?: RowTurn | null; last_prompt_at_unix_ms?: number | null };

/**
 * One piece of work still running, as the tray lists it: a session this one started, drawn as the sidebar draws its
 * row (`child`); a subagent as the sidebar lists it under its agent (`subagent`); or a background job in a subagent's
 * line, its command or the description its start gave as the task. `since` is when it started, from the core, the
 * hook or the record, null when none says.
 */
export type RunningItem<C extends RunningChild = AgentRow> =
  | { id: string; kind: "session"; since: number | null; child: C }
  | { id: string; kind: "subagent"; since: number | null; subagent: SubagentRow }
  | { id: string; kind: "background"; since: number | null; subagent: SubagentRow };

/**
 * The work a session still runs (Doop page `입력칸 위 · 도는 서브에이전트·백그라운드`, candidate A): how many sessions
 * it started, subagents and background jobs the core counts for its row, the ones it can name (sessions, subagents,
 * then background jobs, as its line counts them, each oldest first), and since when the oldest runs.
 */
export type RunningWork<C extends RunningChild = AgentRow> = { sessions: number; subagents: number; background: number; items: RunningItem<C>[]; since: number | null };

/** A child whose turn has not finished: it works, or it waits on work it started, as the core's count of them reads it. */
const childRuns = (child: RunningChild) => child.turn?.phase === "working" || child.turn?.phase === "waiting";

/**
 * The running work of a session, or null when nothing runs. Every count is the core's: its direct children whose turn
 * has not finished (`direct_child_counts.working`, named by the child rows the snapshot holds), the subagents its hooks
 * count (`subagents`, named by `subagent_rows`) and the background jobs its turn left running
 * (`turn.left.background`); an agent whose hooks or record give no count shows nothing, as the sidebar line does. A
 * background job is named by the call whose start the record holds and whose end it has not said in the pages read,
 * the newest of them as many as the core counts (an older one whose end the record never wrote is not running); a
 * subagent the record started in the background is the hooks' to count, not the record's.
 */
export function runningWork<C extends RunningChild = AgentRow>(row: RunningRow | null | undefined, lines: readonly ThreadLine[], rows: ReadonlyMap<string, C> = new Map()): RunningWork<C> | null {
  if (!row) return null;
  const subagents = subagentsOf(row);
  const sessionCount = row.direct_child_counts?.working ?? 0;
  const subagentCount = row.subagents ?? 0;
  const backgroundCount = row.turn?.left.background ?? 0;
  if (sessionCount === 0 && subagentCount === 0 && backgroundCount === 0) return null;
  const children = sessionCount === 0 ? [] : (row.lineage_child_pane_ids ?? []).flatMap((pane) => {
    const child = rows.get(pane);
    return child ? [child] : [];
  });
  const started: RunningItem<C>[] = [];
  for (const line of lines) {
    if (line.kind !== "tool" || !line.background || line.background.ended || line.background.kind === "subagent") continue;
    const words = (line.input ?? line.background.description ?? line.subject ?? "").trim().split("\n", 1)[0];
    started.push({ id: line.id, kind: "background", since: line.startedAtMs, subagent: { id: line.id, task: words, started_unix_ms: line.startedAtMs ?? undefined } });
  }
  const background = backgroundCount === 0 ? [] : started.slice(-backgroundCount);
  return gathered({ sessions: sessionCount, subagents: subagentCount, background: backgroundCount }, children, subagents.rows, background);
}

/** What the tray reads from a Hide Bot thread's row: the work its agent still runs in the background, the core's counts and names from its record. */
export type RunningThread = Pick<DeskThreadRow, "subagents" | "subagent_rows" | "background" | "background_rows">;

/**
 * The running work of a Hide Bot thread, or null when nothing runs, in the shape a session's is (`runningWork`): the
 * sessions it started whose turn has not finished (`sessions`, its sessions' rows), then the subagents and the
 * background jobs its agent started and its record has not said ended, as the core counts them (`subagents`,
 * `background`) and names them (`subagent_rows`, `background_rows`), the ones counted and not named being `외 n개`.
 */
export function threadRunningWork(row: RunningThread | null | undefined, sessions: readonly AgentRow[]): RunningWork | null {
  if (!row) return null;
  const children = sessions.filter(childRuns);
  const subagents = row.subagent_rows ?? [];
  const background = (row.background_rows ?? []).map((one): RunningItem => ({ id: `background:${one.id}`, kind: "background", since: one.started_unix_ms ?? null, subagent: one }));
  const counts = { sessions: children.length, subagents: Math.max(row.subagents ?? 0, subagents.length), background: Math.max(row.background ?? 0, background.length) };
  if (counts.sessions === 0 && counts.subagents === 0 && counts.background === 0) return null;
  return gathered(counts, children, subagents, background);
}

/**
 * The work in the tray's order: the kinds as its line counts them, each oldest first, no more sessions than counted, a
 * session's start its turn's, and since when the oldest runs.
 */
function gathered<C extends RunningChild>(counts: Pick<RunningWork, "sessions" | "subagents" | "background">, children: readonly C[], subagents: readonly SubagentRow[], background: readonly RunningItem<C>[]): RunningWork<C> {
  const sessions = children
    .filter(childRuns)
    .map((child): RunningItem<C> => ({ id: `session:${child.pane_id}`, kind: "session", since: child.turn?.started_at_unix_ms ?? child.last_prompt_at_unix_ms ?? null, child }))
    .sort(byStart)
    .slice(0, counts.sessions);
  const items = [
    ...sessions,
    ...subagents.map((one): RunningItem<C> => ({ id: `subagent:${one.id}`, kind: "subagent", since: one.started_unix_ms ?? null, subagent: one })).sort(byStart),
    ...[...background].sort(byStart),
  ];
  const times = items.flatMap((item) => (item.since === null ? [] : [item.since]));
  return { ...counts, items, since: times.length ? Math.min(...times) : null };
}

/** Oldest first, the ones with no start time last. */
const byStart = (a: { since: number | null }, b: { since: number | null }) => (a.since ?? Infinity) - (b.since ?? Infinity);

/** A turn as `workPlace` looks in it: the operator's message and every piece of the agent's words (`ConversationTurn`). */
type MessagesOfTurn = { user: Extract<ThreadLine, { kind: "user" }> | null; texts: readonly Extract<ThreadLine, { kind: "agent" }>[] };

/**
 * Where a piece of running work started in the conversation, as the `도는 중` tray's row goes to it: the newest message
 * written by the time it started, the agent's words or, when the agent called before it wrote anything, the operator's
 * message that asked for it; `unknown` while the record is being read or holds pages before the ones read, which a
 * press reads first; `gone` once every page is read and none was written by then. Time decides, as it does for a
 * question (`askPlace`), so it holds for every agent whatever its calls are named.
 */
export function workPlace(turns: readonly MessagesOfTurn[], since: number, { olderLeft, settled }: { olderLeft: boolean; settled: boolean }):
  | { state: "found"; line: Extract<ThreadLine, { kind: "user" | "agent" }>; sentence: null }
  | { state: "unknown" | "gone" } {
  let found: Extract<ThreadLine, { kind: "user" | "agent" }> | null = null;
  for (const turn of turns) {
    for (const line of [...(turn.user ? [turn.user] : []), ...turn.texts]) {
      // The later in the conversation wins among lines of one time.
      if (line.atMs !== null && line.atMs <= since && (found === null || line.atMs >= (found.atMs ?? 0))) found = line;
    }
  }
  if (found) return { state: "found", line: found, sentence: null };
  return { state: olderLeft || !settled ? "unknown" : "gone" };
}

/** A message of a Hide Bot thread as `threadWorkItem` looks in it: its item and when it was written. */
type ThreadMessageAt = { id: number; at_ms: number };

/**
 * Where a piece of a Hide Bot thread's running work started, as the tray's row goes to it: the newest message written
 * by the time it started, the operator's (its first post among them) or the bot's reply, as `workPlace` decides for a
 * session; null when none of the messages held was written by then.
 */
export function threadWorkItem(messages: readonly ThreadMessageAt[], since: number): number | null {
  let found: ThreadMessageAt | null = null;
  // The later in the conversation wins among messages of one time.
  for (const message of messages) if (message.at_ms <= since && (found === null || message.at_ms >= found.at_ms)) found = message;
  return found?.id ?? null;
}
