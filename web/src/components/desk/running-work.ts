import type { ThreadLine } from "../../desk";
import type { AgentRow } from "../../snapshot";
import { subagentsOf } from "../subagent-row";

/** What the `도는 중` tray reads from a session's row: the counts the core publishes for it. */
export type RunningRow = Pick<AgentRow, "subagents" | "subagent_rows" | "turn">;

/**
 * One piece of work still running, as the tray lists it: a subagent with its kind (`name`) and task (`words`), or a
 * background job with its command (`command`, drawn in the code face) or the description its start gave; `since` is
 * when it started, from the hook or the record, null when neither says.
 */
export type RunningItem = { id: string; kind: "subagent" | "background"; name: string | null; words: string | null; command: boolean; since: number | null };

/**
 * The work a session still runs (Doop page `입력칸 위 · 도는 서브에이전트·백그라운드`, candidate A): how many subagents
 * and background jobs the core counts for its row, the ones it can name oldest first, and since when the oldest runs.
 */
export type RunningWork = { subagents: number; background: number; items: RunningItem[]; since: number | null };

/**
 * The running work of a session, or null when nothing runs. Every count is the core's: the subagents its hooks count
 * (`subagents`, named by `subagent_rows`) and the background jobs its turn left running (`turn.left.background`); an
 * agent whose hooks or record give no count shows nothing, as the sidebar line does. A background job is named by
 * the call whose start the record holds and whose end it has not said in the pages read, the newest of them as many
 * as the core counts (an older one whose end the record never wrote is not running); a subagent the record started
 * in the background is the hooks' to count, not the record's.
 */
export function runningWork(row: RunningRow | null | undefined, lines: readonly ThreadLine[]): RunningWork | null {
  if (!row) return null;
  const subagents = subagentsOf(row);
  const subagentCount = row.subagents ?? 0;
  const backgroundCount = row.turn?.left.background ?? 0;
  if (subagentCount === 0 && backgroundCount === 0) return null;
  const started: RunningItem[] = [];
  for (const line of lines) {
    if (line.kind !== "tool" || !line.background || line.background.ended || line.background.kind === "subagent") continue;
    started.push({ id: line.id, kind: "background", name: null, words: line.input ?? line.background.description ?? line.subject, command: line.input !== null, since: line.startedAtMs });
  }
  const background = backgroundCount === 0 ? [] : started.slice(-backgroundCount);
  const items = [
    ...subagents.rows.map((one): RunningItem => ({ id: `subagent:${one.id}`, kind: "subagent", name: one.kind ?? null, words: one.task ?? null, command: false, since: one.started_unix_ms ?? null })),
    ...background,
  ].sort((a, b) => (a.since ?? Infinity) - (b.since ?? Infinity));
  const times = items.flatMap((item) => (item.since === null ? [] : [item.since]));
  return { subagents: subagentCount, background: backgroundCount, items, since: times.length ? Math.min(...times) : null };
}
