import type { ThreadLine } from "../../desk";
import type { AgentRow, SubagentRow } from "../../snapshot";
import { subagentsOf } from "../subagent-row";

/** What the `도는 중` tray reads from a session's row: the counts the core publishes for it, and its children. */
export type RunningRow = Pick<AgentRow, "subagents" | "subagent_rows" | "turn" | "lineage_child_pane_ids" | "direct_child_counts">;

/**
 * One piece of work still running, as the tray lists it: a session this one started, drawn as the sidebar draws its
 * row (`child`); a subagent as the sidebar lists it under its agent (`subagent`); or a background job in a subagent's
 * line, its command or the description its start gave as the task. `since` is when it started, from the core, the
 * hook or the record, null when none says.
 */
export type RunningItem =
  | { id: string; kind: "session"; since: number | null; child: AgentRow }
  | { id: string; kind: "subagent"; since: number | null; subagent: SubagentRow }
  | { id: string; kind: "background"; since: number | null; subagent: SubagentRow };

/**
 * The work a session still runs (Doop page `입력칸 위 · 도는 서브에이전트·백그라운드`, candidate A): how many sessions
 * it started, subagents and background jobs the core counts for its row, the ones it can name (sessions, subagents,
 * then background jobs, as its line counts them, each oldest first), and since when the oldest runs.
 */
export type RunningWork = { sessions: number; subagents: number; background: number; items: RunningItem[]; since: number | null };

/** A child whose turn has not finished: it works, or it waits on work it started, as the core's count of them reads it. */
const childRuns = (child: AgentRow) => child.turn?.phase === "working" || child.turn?.phase === "waiting";

/**
 * The running work of a session, or null when nothing runs. Every count is the core's: its direct children whose turn
 * has not finished (`direct_child_counts.working`, named by the child rows the snapshot holds), the subagents its hooks
 * count (`subagents`, named by `subagent_rows`) and the background jobs its turn left running
 * (`turn.left.background`); an agent whose hooks or record give no count shows nothing, as the sidebar line does. A
 * background job is named by the call whose start the record holds and whose end it has not said in the pages read,
 * the newest of them as many as the core counts (an older one whose end the record never wrote is not running); a
 * subagent the record started in the background is the hooks' to count, not the record's.
 */
export function runningWork(row: RunningRow | null | undefined, lines: readonly ThreadLine[], rows: ReadonlyMap<string, AgentRow> = new Map()): RunningWork | null {
  if (!row) return null;
  const subagents = subagentsOf(row);
  const sessionCount = row.direct_child_counts?.working ?? 0;
  const subagentCount = row.subagents ?? 0;
  const backgroundCount = row.turn?.left.background ?? 0;
  if (sessionCount === 0 && subagentCount === 0 && backgroundCount === 0) return null;
  const sessions = sessionCount === 0 ? [] : (row.lineage_child_pane_ids ?? [])
    .flatMap((pane) => {
      const child = rows.get(pane);
      return child && childRuns(child) ? [child] : [];
    })
    .map((child): RunningItem => ({ id: `session:${child.pane_id}`, kind: "session", since: child.turn?.started_at_unix_ms ?? child.last_prompt_at_unix_ms ?? null, child }))
    .sort(byStart)
    .slice(0, sessionCount);
  const started: RunningItem[] = [];
  for (const line of lines) {
    if (line.kind !== "tool" || !line.background || line.background.ended || line.background.kind === "subagent") continue;
    const words = (line.input ?? line.background.description ?? line.subject ?? "").trim().split("\n", 1)[0];
    started.push({ id: line.id, kind: "background", since: line.startedAtMs, subagent: { id: line.id, task: words, started_unix_ms: line.startedAtMs ?? undefined } });
  }
  const background = backgroundCount === 0 ? [] : started.slice(-backgroundCount);
  // The kinds in the order the tray's line counts them, each oldest first.
  const items = [
    ...sessions,
    ...subagents.rows.map((one): RunningItem => ({ id: `subagent:${one.id}`, kind: "subagent", since: one.started_unix_ms ?? null, subagent: one })).sort(byStart),
    ...background.sort(byStart),
  ];
  const times = items.flatMap((item) => (item.since === null ? [] : [item.since]));
  return { sessions: sessionCount, subagents: subagentCount, background: backgroundCount, items, since: times.length ? Math.min(...times) : null };
}

/** Oldest first, the ones with no start time last. */
const byStart = (a: RunningItem, b: RunningItem) => (a.since ?? Infinity) - (b.since ?? Infinity);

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
