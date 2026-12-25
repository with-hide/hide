// The one rule every conversation screen draws its rows by (mockup v3 sections 1, 2, 5): the agent's words always
// show, with words before a later call on the activity rail and the closing words in the reply body. Tools fold into one gray
// line per run that counts them by kind; a letter, a new session, an opened View, the agent's own question and where
// its background work ended stand in their place between them, and so does Hide's line for a delegated session's end,
// the divider where the agent compacted its conversation and the one where a turn was cut short. A session beside Desk, the pane conversation mode,
// Desk's own conversation and the phone all feed this rule `ThreadLine`s and draw its rows with the parts beside it,
// so the same record reads the same everywhere. Nothing here reads the store, a pane or a Desk job.

import { letterFromHide, type DeskSessionRef, type LetterKind, type SessionEnd, type ThreadHidePart, type ThreadLine, type WorkingPhase } from "../../desk";
import { diffCounts } from "./diff";

export type UserLine = Extract<ThreadLine, { kind: "user" }>;
export type AgentLine = Extract<ThreadLine, { kind: "agent" }>;
export type ToolLine = Extract<ThreadLine, { kind: "tool" }>;
export type QuestionLine = Extract<ThreadLine, { kind: "question" }>;
export type HideLine = Extract<ThreadLine, { kind: "hide" }>;
export type BackgroundLine = Extract<ThreadLine, { kind: "background" }>;
export type CompactedLine = Extract<ThreadLine, { kind: "compaction" }>;
export type TurnEndLine = Extract<ThreadLine, { kind: "turn_end" }>;
/** Views opened one after another, which share one row of tiles. */
export type ViewLine = HideLine & { part: Extract<ThreadHidePart, { kind: "view" }> };

/** The kind a tool line, or a run's gray line, is marked with: gray icons, told apart before the words are read. */
export type ToolMark = "command" | "edit" | "read" | "web" | "question" | "other";

/**
 * What one run of tools did, as its gray line counts it: commands run and how many of its calls failed, files read
 * (each file once), searches, web reads, files changed (each once) with the lines added and taken away, other calls,
 * and the thoughts it kept in clear.
 */
export type RunCounts = { commands: number; failed: number; read: number; searched: number; fetched: number; edited: number; added: number; removed: number; other: number; thoughts: number };

/**
 * The tools between two pieces of the agent's words, folded into one gray line (`ToolRunLine`): its calls, thoughts
 * and plan changes in order, what they did by kind, and the mark its line leads with (an edit before a command
 * before a web read before a read).
 */
export type ToolRun = { key: string; lines: ThreadLine[]; counts: RunCounts; mark: ToolMark };

/**
 * Every key a run is known by: the key its each line would give it as its first. A run grows at its end while the
 * session works and at its start when the page before is read, so its key moves; its open state and a reading place
 * held on it follow it by any of these.
 */
export const runKeys = (run: Pick<ToolRun, "lines">): string[] => run.lines.map((line) => `${placeOf(line)}~run`);

/**
 * A letter as its rail node draws it (`RailLetter`): sent by this session (a `hide letter send`) or received (a letter
 * delivered as a prompt), the other session when the record names it, its kind, its first line and its whole text.
 * `command` is what the session typed to send it.
 */
export type Letter = { key: string; direction: "sent" | "received"; from?: string; peer: DeskSessionRef | null; kind: LetterKind | null; first: string; text: string; command: string | null };

/** One thing a turn holds, in the order the session wrote it. */
export type TurnItem =
  | { kind: "text" | "progress"; line: AgentLine }
  | { kind: "run"; run: ToolRun }
  | { kind: "letter"; letter: Letter }
  /** A new session or a mission the turn reached, drawn once per target where it first reached it. */
  | { kind: "part"; line: HideLine }
  | { kind: "views"; lines: ViewLine[] }
  | { kind: "question"; line: QuestionLine }
  /** Where background work ended: its own line, never counted in a run (`BackgroundEndLine`). */
  | { kind: "background"; line: BackgroundLine }
  /** Where the agent compacted its conversation: a divider between messages (`CompactionLine`). */
  | { kind: "compaction"; line: CompactedLine }
  /** Where the turn was cut short: the operator's stop, an error or the usage limit, a divider of its own (`TurnEndLine`). */
  | { kind: "turn_end"; line: TurnEndLine };

/**
 * One turn (B25): the message that began it (the operator's words or a letter delivered as a prompt; the first turn may
 * have none), what it holds in order, every piece of its words, and its newest line as the
 * session wrote it, which says what a running turn does now.
 */
export type ConversationTurn = { key: string; user: UserLine | null; items: TurnItem[]; texts: AgentLine[]; last: ThreadLine | null };

const NO_COUNTS: RunCounts = { commands: 0, failed: 0, read: 0, searched: 0, fetched: 0, edited: 0, added: 0, removed: 0, other: 0, thoughts: 0 };

/** The mark a call's line leads with, by its kind. */
export function toolMark(kind: ToolLine["toolKind"]): ToolMark {
  switch (kind) {
    case "execute":
      return "command";
    case "edit":
    case "delete":
    case "move":
      return "edit";
    case "read":
    case "search":
      return "read";
    case "fetch":
      return "web";
    default:
      return "other";
  }
}

/** What a run's lines did, by kind. */
export function runCounts(lines: readonly ThreadLine[]): RunCounts {
  const counts = { ...NO_COUNTS };
  const read = new Set<string>();
  const edited = new Set<string>();
  for (const line of lines) {
    if (line.kind === "thought") counts.thoughts += 1;
    if (line.kind !== "tool") continue;
    if (line.status === "failed") counts.failed += 1;
    switch (toolMark(line.toolKind)) {
      case "command":
        counts.commands += 1;
        break;
      case "edit": {
        // A file changed twice is one file changed; a call that names none counts on its own.
        for (const path of line.diffs.length ? line.diffs.map((diff) => diff.path) : [line.subject ?? line.id]) edited.add(path);
        const { added, removed } = diffCounts(line.diffs);
        counts.added += added;
        counts.removed += removed;
        break;
      }
      case "read":
        if (line.toolKind === "search") counts.searched += 1;
        else read.add(line.subject ?? line.id);
        break;
      case "web":
        counts.fetched += 1;
        break;
      default:
        counts.other += 1;
    }
  }
  counts.read = read.size;
  counts.edited = edited.size;
  return counts;
}

function runMark(counts: RunCounts): ToolMark {
  if (counts.edited) return "edit";
  if (counts.commands) return "command";
  if (counts.fetched) return "web";
  if (counts.read || counts.searched) return "read";
  return "other";
}

/**
 * A line's lasting place in its record: a call's `at`, a message line's `id`. It never names the turn the line stands
 * in, whose start moves when the page before it is read, so a run or a letter keeps its key, and its open state, then.
 */
const placeOf = (line: ThreadLine) => (line.kind === "tool" || line.kind === "hide" || line.kind === "question" || line.kind === "background" || line.kind === "compaction" || line.kind === "turn_end" ? line.at : line.id);

/** A run by its first line's lasting place. */
function runOf(lines: ThreadLine[]): ToolRun {
  const counts = runCounts(lines);
  return { key: `${placeOf(lines[0]!)}~run`, lines, counts, mark: runMark(counts) };
}

/** A letter the session sent, as its band draws it. */
function sentLetter(line: HideLine & { part: Extract<ThreadHidePart, { kind: "letter" }> }): Letter {
  const text = line.part.body;
  return { key: `${line.at}~letter`, direction: "sent", peer: line.part.peer, kind: line.part.letterKind, first: firstLine(text), text, command: line.command };
}

/** A letter delivered to the session as a prompt, as its band draws it: a doorbell's line by the first line it names. */
export function receivedLetter(line: UserLine): Letter {
  const text = line.text.trim();
  return { key: line.id, direction: "received", from: line.from, peer: line.peer, kind: line.letterKind, first: line.summary ?? firstLine(text), text, command: null };
}

/**
 * A notice Hide itself sent the session (its notifier's doorbell line, `🦉 Hide 진행: …`), drawn as Hide's own log line and
 * never as a speaker's message (operator 2026-12-06): its kind, its line, its whole text and when it came. `key` is the
 * line's own, which its whole text unfolds by; `open` says it is unfolded.
 */
export type Notice = { key: string; kind: LetterKind | null; first: string; text: string; at: number | null; open: boolean };

/** Whether a message that reached the session is a notice Hide itself sent: a letter from Hide that is not a session's end. */
export const isHideNotice = (line: UserLine): boolean => line.origin === "letter" && line.end === null && letterFromHide(line.from);

/** The key a run of notices folds and unfolds by, apart from its first notice's own key, which unfolds that notice's text. */
export const noticesKey = (id: string): string => `${id}~notices`;

/** A notice as its log line draws it: a doorbell's line is its summary alone, an envelope its words. */
function noticeOf(line: UserLine, open: ReadonlySet<string>): Notice {
  const text = line.summary ?? line.text.trim();
  return { key: line.id, kind: line.letterKind, first: line.summary ?? firstLine(text), text, at: line.atMs, open: open.has(line.id) };
}

/** The first line of `text` that is not empty, for a place one line tall. */
export const firstLine = (text: string) => text.trim().split("\n", 1)[0] ?? "";

const isLetter = (line: ThreadLine): line is HideLine & { part: Extract<ThreadHidePart, { kind: "letter" }> } => line.kind === "hide" && line.part.kind === "letter";
const isView = (line: ThreadLine): line is ViewLine => line.kind === "hide" && line.part.kind === "view";
/** What folds into a run: the calls, the thoughts and the plan changes. Everything else stands on its own. */
const folds = (line: ThreadLine) => line.kind === "tool" || line.kind === "thought" || line.kind === "plan" || (line.kind === "hide" && line.part.kind === "plan");

/**
 * A turn's lines with each new session, View or mission drawn once, where the turn first reached it, with its newest
 * call's state and command (six `hide mission` calls are one chip). Every letter is its own: two letters to one
 * session are two bands.
 */
function onePerTarget(lines: readonly ThreadLine[]): ThreadLine[] {
  const merged = (line: ThreadLine): line is HideLine => line.kind === "hide" && line.part.kind !== "letter" && line.part.kind !== "plan";
  const newest = new Map<string, HideLine>();
  for (const line of lines) if (merged(line)) newest.set(line.part.target, line);
  const drawn = new Set<string>();
  const kept: ThreadLine[] = [];
  for (const line of lines) {
    if (!merged(line)) {
      kept.push(line);
      continue;
    }
    const target = line.part.target;
    if (drawn.has(target)) continue;
    drawn.add(target);
    const last = newest.get(target)!;
    kept.push(last === line ? line : { ...line, part: last.part, command: last.command });
  }
  return kept;
}

/** A turn's lines as the items it draws, in the order the session wrote them. */
function turnItems(body: readonly ThreadLine[], placeProgress: boolean): TurnItem[] {
  const items: TurnItem[] = [];
  const interim = new Set<AgentLine>();
  if (placeProgress) {
    let laterCall = false;
    for (let index = body.length - 1; index >= 0; index--) {
      const line = body[index]!;
      if (line.kind === "compaction") laterCall = false;
      else if (line.kind === "tool" || line.kind === "question" || line.kind === "hide") laterCall = true;
      else if (line.kind === "agent" && laterCall) interim.add(line);
    }
  }
  let run: ThreadLine[] = [];
  const close = () => {
    if (run.length) items.push({ kind: "run", run: runOf(run) });
    run = [];
  };
  for (const line of onePerTarget(body)) {
    if (folds(line)) {
      run.push(line);
      continue;
    }
    close();
    if (line.kind === "agent") items.push({ kind: line.progress || interim.has(line) ? "progress" : "text", line });
    else if (line.kind === "question") items.push({ kind: "question", line });
    else if (line.kind === "background") items.push({ kind: "background", line });
    else if (line.kind === "compaction") items.push({ kind: "compaction", line });
    else if (line.kind === "turn_end") items.push({ kind: "turn_end", line });
    else if (isLetter(line)) items.push({ kind: "letter", letter: sentLetter(line) });
    else if (isView(line)) {
      const last = items.at(-1);
      if (last?.kind === "views") last.lines.push(line);
      else items.push({ kind: "views", lines: [line] });
    } else if (line.kind === "hide") items.push({ kind: "part", line });
  }
  close();
  return endOnce(items);
}

/**
 * Each end of a turn stands once. The operator's stop always stands: no agent tries a stopped turn again. An error or
 * a limit the agent went on after with its own output, with nothing between, was retried (Pi and agy write an error and
 * then try again), and so was one a newer end follows directly; where background work ended woke the agent to new
 * work, so the end before it stands, and where the agent compacted is passed over. A wake that draws nothing (Claude
 * Code's quota resume, a watched command's event) cannot be told from a retry here and drops the end before it
 * (`docs/ui-behavior/turn-end.md`). Calls before an end that stands ran no more.
 */
function endOnce(items: TurnItem[]): TurnItem[] {
  const retried = (at: number) => {
    const next = items.slice(at + 1).find((item) => item.kind !== "compaction");
    return next !== undefined && next.kind !== "background";
  };
  const kept = items.filter((item, at) => item.kind !== "turn_end" || item.line.reason === "interrupted" || !retried(at));
  const lastEnd = kept.findLastIndex((item) => item.kind === "turn_end");
  return kept.map((item, at) => (item.kind === "run" && at < lastEnd ? { ...item, run: { ...runOf(cutShort(item.run.lines)), key: item.run.key } } : item));
}

/**
 * A turn's lines once the turn was cut short: a call its record left without a result (Codex writes none for the
 * command the stop ended) runs no more, so it is marked `cut` and shows no `실행 중` clock and never stands as the live
 * call; what the record says of a call is kept.
 */
export function cutShort<T extends ThreadLine>(lines: readonly T[]): T[] {
  return lines.map((line) => (line.kind === "tool" && (line.status === "pending" || line.status === "in_progress") ? { ...line, cut: true } : line));
}

/**
 * A thread's lines as turns (B25): each message or letter that reached the session starts one; what
 * follows it is its items. A turn that wrote its summary and then asked its question keeps the summary on the rail.
 * Bot replies already carry their progress separately, so they supply their saved roles directly.
 */
export function conversationTurns(lines: readonly ThreadLine[], placeProgress = true): ConversationTurn[] {
  const turns: ConversationTurn[] = [];
  let open: { user: UserLine | null; body: ThreadLine[]; key: string } | null = null;
  const close = () => {
    if (!open) return;
    const texts = open.body.filter((line): line is AgentLine => line.kind === "agent");
    turns.push({ key: open.key, user: open.user, items: turnItems(open.body, placeProgress), texts, last: open.body.at(-1) ?? null });
  };
  for (const line of lines) {
    if (line.kind === "user") {
      close();
      open = { user: line, body: [], key: line.id };
      continue;
    }
    open ??= { user: null, body: [], key: line.id };
    open.body.push(line);
  }
  close();
  return turns;
}

/** What the working line says a session's running turn does now, from its newest line: its words, else its newest call or Hide part. */
export function conversationPhase(turn: ConversationTurn | undefined): WorkingPhase {
  const last = turn?.last;
  switch (last?.kind) {
    case "agent":
      return "answering";
    case "tool":
      switch (last.toolKind) {
        case "read":
        case "search":
        case "fetch":
          return "files";
        case "edit":
        case "delete":
        case "move":
          return "editing";
        case "execute":
          return "other";
        default:
          return "thinking";
      }
    case "hide":
      return last.part.kind === "letter" ? "letters" : last.part.kind === "spawn" ? "starts" : "sessions";
    default:
      return "thinking";
  }
}

/**
 * The room a row keeps above it: `turn` between turns, `part` between the things of one turn, `foot` above the
 * working line and the question card, `none` first.
 */
export type RowGap = "none" | "turn" | "part" | "foot";

/** A row's own part: what it draws, by its kind (`ConversationRows` in `thread-view.tsx`, and the phone's list). */
type RowOf =
  /** The operator's words; `handed` when Desk handed the session its task. */
  | { kind: "user"; line: UserLine; handed: boolean }
  /** A letter's band; `at` is when a received one came, the time its writer's message heads with. */
  | { kind: "letter"; letter: Letter; open: boolean; at: number | null }
  /**
   * Notices Hide itself sent, one after another with nothing between (`HideNotices`): one is its log line, several fold
   * into one line that `open` unfolds into theirs.
   */
  | { kind: "notices"; notices: Notice[]; open: boolean }
  /** Hide's doorbell line for a delegated session's end, drawn as that end's line (`SessionEndLine`). */
  | { kind: "end"; end: SessionEnd }
  | { kind: "text"; line: AgentLine; live: boolean }
  /** Words before a later call: a step's title on the rail; `now` while it is the running turn's newest step. */
  | { kind: "progress"; line: AgentLine; now?: boolean; /** The running turn's one step: its line alone, no rail. */ bare?: boolean }
  /**
   * A run's line: a step of its own on the rail, or hung under the words right before it (`under`), the running turn's
   * newest step `now`; `bare` when the turn has no other step, working or finished, so it stands off the rail as its
   * one line (a rail starts at two steps).
   */
  | { kind: "run"; run: ToolRun; open: boolean; under?: boolean; now?: boolean; bare?: boolean }
  /**
   * A finished turn's steps folded into one quiet line over its answer (Doop frame dqk_SRhC8M ③, operator 2026-12-18):
   * its counts, and while `open` the steps stand under it on their rail as they were drawn while it worked.
   */
  | { kind: "trail"; summary: TrailSummary; open: boolean }
  | { kind: "part"; line: HideLine }
  | { kind: "views"; lines: ViewLine[] }
  | { kind: "question"; line: QuestionLine }
  /** Where background work ended, opened in place to its command and exit code or what a subagent handed back. */
  | { kind: "background"; line: BackgroundLine; open: boolean }
  /** Over the first words that came since the person last had the conversation in sight (`withNewWords`): no one's message. */
  | { kind: "new_words" }
  /** Where the agent compacted its conversation: no one's message, a divider that ends the group before it. */
  | { kind: "compaction"; line: CompactedLine }
  /**
   * Where the turn was cut short, a divider as a compaction is: `workedMs` from when the turn's message was sent to its
   * end, where both are known; `steps` the turn's calls, thoughts and plan changes in order, which it unfolds under it
   * while `open`.
   */
  | { kind: "turn_end"; line: TurnEndLine; workedMs: number | null }
  /** Where the working line and the question card stand; `live` is the running turn's call still running, drawn under the owl. */
  | { kind: "foot"; live: ToolLine | null };

/**
 * What a finished turn's one line says (`TrailLine`): its calls counted as a run's line counts them, how long it
 * thought before them where the screen knows it, the lines a cap left out, and, each only when there were any, the
 * asks it put to the operator, the letters and the sessions or missions it started.
 */
export type TrailSummary = { counts: RunCounts; thoughtMs: number | null; cut: number; asks: number; letters: number; sessions: number };

/** Whether a row is one of a turn's steps, which its rail draws and its finished line folds. */
export function isStep(row: ConversationRow): boolean {
  switch (row.kind) {
    case "run":
    case "progress":
    case "letter":
    case "background":
    case "end":
      return true;
    case "part":
      return row.line.part.kind === "spawn" || row.line.part.kind === "mission";
    default:
      return false;
  }
}

/** A finished turn's line from its steps: what its runs did, the letters and sessions among them, and what `extra` adds. */
export function trailSummary(steps: readonly ConversationRow[], extra: Pick<TrailSummary, "thoughtMs" | "cut" | "asks">): TrailSummary {
  return {
    counts: runCounts(steps.flatMap((row) => (row.kind === "run" ? row.run.lines : []))),
    ...extra,
    letters: steps.filter((row) => row.kind === "letter").length,
    sessions: steps.filter((row) => row.kind === "part").length,
  };
}

/**
 * A finished turn's last words as its answer when they are its last step and it wrote no closing words (the words
 * before its question, a stopped turn's words): they stay in view as its words, never folded away.
 */
export function lastWordsAsAnswer<Row extends ConversationRow>(rows: readonly Row[]): Row[] {
  if (rows.some((row) => row.kind === "text")) return [...rows];
  const at = rows.findLastIndex(isStep);
  if (at < 0 || rows[at]!.kind !== "progress") return [...rows];
  return rows.map((row, index) => (index === at && row.kind === "progress" ? { ...row, kind: "text", live: false } : row)) as Row[];
}

/** A run's line or a step's title: the steps a working turn marks as its newest. */
type StepLine = Extract<ConversationRow, { kind: "run" | "progress" }>;

/**
 * The running turn's newest step as its rail draws it, `steps` counting the turn's steps with it: the turn's one step
 * stands alone off the rail (`bare`; a rail starts at two steps), and from two on the newest is `now` on the rail.
 */
export function newestStep(row: StepLine, steps: number): StepLine {
  return steps === 1 ? { ...row, bare: true } : { ...row, now: true };
}

/**
 * Whether a finished turn's steps are one run and nothing else (`others` counting the turn's steps its rows do not
 * hold, Desk's items): that run's line stands as the turn's one line (`bare`) instead of folding into a `trail`.
 */
export function loneRun(steps: readonly ConversationRow[], others = 0): boolean {
  return others === 0 && steps.length === 1 && steps[0]!.kind === "run";
}

/** Marks a run right after words as hung under them (`under`), their step's calls on the rail (frame dqk_SRhC8M ②). */
export function hangRuns<Row extends ConversationRow>(rows: readonly Row[]): Row[] {
  return rows.map((row, index) => (row.kind === "run" && rows[index - 1]?.kind === "progress" ? { ...row, under: true } : row));
}

/**
 * A turn's agent rows as its rail draws them (frame dqk_SRhC8M): a run right after words hangs under them, and while
 * the turn works (`working`) its newest step is `now`, or with no other step `bare`, off the rail. A finished turn's steps fold into one line (`trail`, keyed
 * `<key>~trail`, open while `open` holds the key) at the first step's place, unless its one step is a run, which then
 * stands as that line itself (`bare`).
 */
export function shapeSteps(rows: readonly ConversationRow[], { working, open, key }: { working: boolean; open: ReadonlySet<string>; key: string }): ConversationRow[] {
  const shaped = hangRuns(rows);
  const steps = shaped.filter(isStep);
  if (working) {
    const last = steps.at(-1);
    if (!last || (last.kind !== "run" && last.kind !== "progress")) return shaped;
    // One step draws no rail, no dot and no line: its line alone, the working line under it (operator 2026-12-18).
    return shaped.map((row) => (row === last ? newestStep(last, steps.length) : row));
  }
  return foldSteps(lastWordsAsAnswer(shaped), open, key);
}

/** A finished turn's rows with its steps folded into one line (`shapeSteps`), or its one run standing as that line. */
function foldSteps(shaped: readonly ConversationRow[], open: ReadonlySet<string>, key: string): ConversationRow[] {
  const steps = shaped.filter(isStep);
  if (steps.length === 0) return [...shaped];
  if (loneRun(steps)) return shaped.map((row) => (row.kind === "run" ? { ...row, bare: true } : row));
  const first = shaped.indexOf(steps[0]!);
  const trailKey = `${key}~trail`;
  const unfolded = open.has(trailKey);
  const at = shaped[first]!;
  const trail: ConversationRow = { key: trailKey, turn: at.turn, gap: at.gap, kind: "trail", summary: trailSummary(steps, { thoughtMs: null, cut: 0, asks: 0 }), open: unfolded };
  const out: ConversationRow[] = [];
  shaped.forEach((row, index) => {
    if (index === first) out.push(trail);
    if (unfolded) out.push(index === first ? { ...row, gap: "part" } : row);
    else if (!isStep(row)) out.push(row);
  });
  return out;
}

/**
 * `aliases` are the other keys the row answers to: a run's and a row of Views' members', as they grow at either end
 * (`runKeys`), and a question's call id.
 */
export type ConversationRow = { key: string; turn: string; gap: RowGap; aliases?: readonly string[] } & RowOf;

/**
 * The rows with each that grew keeping the key it was drawn with: a row whose own key `drawn` does not hold but one of
 * whose `aliases` it does (a run the page before extended at its start) takes that key back and keeps its own among
 * its aliases, so a list keyed by row keeps its measured height and the place being read. A key goes to one row only.
 */
export function carryKeys(rows: readonly ConversationRow[], drawn: ReadonlySet<string>): ConversationRow[] {
  const taken = new Set(rows.map((row) => row.key));
  return rows.map((row) => {
    if (drawn.has(row.key) || !row.aliases) return row;
    const kept = row.aliases.find((alias) => drawn.has(alias) && !taken.has(alias));
    if (kept === undefined) return row;
    taken.add(kept);
    return { ...row, key: kept, aliases: [row.key, ...row.aliases] };
  });
}

const running = (line: ThreadLine): line is ToolLine => line.kind === "tool" && !line.cut && (line.status === "pending" || line.status === "in_progress");

/**
 * The rows of a conversation's turns (mockup v3 sections 1, 2, 5), one at a time so a long turn is never one row
 * (issue 3101). Each turn draws its message (a letter as its band), then its items in order: each piece of words, each
 * run as its gray line with its lines under it while open, each letter as its band and its whole text in it while
 * open, a new session or a mission, the views it opened as one row of tiles, and each question line.
 *
 * `open` holds what the operator unfolded, runs and letters by key, outside any row, so a fold outlives its rows
 * leaving the viewport. While the session works (`working`), the running turn's call still running leaves its run's
 * gray line for the foot, under the owl, and a run left with nothing draws no gray line; the foot stands while
 * `foot`. A line's row is keyed by the line's id, a run's by its first line's, so nothing moves as the session writes.
 */
export function conversationRows(turns: readonly ConversationTurn[], { working, open, handed, foot, fold = true, unfinished = false }: { working: boolean; /** The last turn had not ended as these words were kept, and nothing says it runs now (the phone's copy): its steps stay unfolded, none of them the running one. */ unfinished?: boolean; open: ReadonlySet<string>; handed: boolean; foot: boolean; /** Whether a finished turn folds its steps into one line; Desk folds a reply's across its pieces itself (`deskRows`). */ fold?: boolean }): ConversationRow[] {
  const rows: ConversationRow[] = [];
  let live: ToolLine | null = null;
  // Words said here since stand under the turn, and end nothing of it.
  const left = unfinished ? turns.findLastIndex((turn) => turn.user?.sending === undefined) : -1;
  turns.forEach((turn, index) => {
    let first = true;
    const push = (row: { key: string; aliases?: readonly string[] } & RowOf) => {
      const gap: RowGap = first ? (rows.length === 0 ? "none" : "turn") : "part";
      first = false;
      rows.push({ ...row, turn: turn.key, gap });
    };
    if (turn.user && isHideNotice(turn.user)) {
      // A notice right after a notice, with nothing between, joins its line; the run is known by each notice's fold key.
      const notice = noticeOf(turn.user, open);
      const last = rows.at(-1);
      if (last?.kind === "notices") {
        const aliases = [...(last.aliases ?? []), noticesKey(notice.key)];
        rows[rows.length - 1] = { ...last, notices: [...last.notices, notice], aliases, open: aliases.some((key) => open.has(key)) };
        first = false;
      } else {
        const key = noticesKey(notice.key);
        push({ key, kind: "notices", notices: [notice], open: open.has(key), aliases: [key] });
      }
    } else if (turn.user) {
      if (turn.user.end) push({ key: turn.user.id, kind: "end", end: turn.user.end });
      else if (turn.user.origin === "letter") {
        const letter = receivedLetter(turn.user);
        push({ key: letter.key, kind: "letter", letter, open: open.has(letter.key), at: turn.user.atMs });
      } else push({ key: turn.user.id, kind: "user", line: turn.user, handed: handed && index === 0 });
    }
    const current = working && index === turns.length - 1;
    // The call running now is the newest running call anywhere in the running turn, wherever it stands: a call that
    // started after it may have ended first, and the agent may have written since.
    const runningNow = current ? turn.items.flatMap((item) => (item.kind === "run" ? item.run.lines : [])).findLast((line): line is ToolLine => line.kind === "tool" && running(line)) : undefined;
    const itemsAt = rows.length;
    turn.items.forEach((item) => {
      switch (item.kind) {
        case "text":
          push({ key: item.line.id, kind: "text", line: item.line, live: current });
          return;
        case "progress":
          push({ key: item.line.id, kind: "progress", line: item.line });
          return;
        case "run": {
          let run = item.run;
          if (runningNow && run.lines.includes(runningNow)) {
            live = runningNow;
            const rest = run.lines.filter((line) => line !== runningNow);
            if (rest.length === 0) return;
            run = { ...runOf(rest), key: run.key };
          }
          const aliases = runKeys(item.run);
          const unfolded = aliases.some((key) => open.has(key));
          // An opened run draws its calls in its own list under its line (`RunTrail`), no rows of their own.
          push({ key: run.key, kind: "run", run, open: unfolded, aliases });
          return;
        }
        case "letter":
          push({ key: item.letter.key, kind: "letter", letter: item.letter, open: open.has(item.letter.key), at: null });
          return;
        case "part":
          push({ key: placeOf(item.line), kind: "part", line: item.line });
          return;
        case "views":
          push({ key: `${placeOf(item.lines[0]!)}~views`, kind: "views", lines: item.lines, aliases: item.lines.map((line) => `${placeOf(line)}~views`) });
          return;
        case "background": {
          const key = placeOf(item.line);
          push({ key, kind: "background", line: item.line, open: open.has(key) });
          return;
        }
        case "compaction":
          push({ key: placeOf(item.line), kind: "compaction", line: item.line });
          return;
        case "turn_end": {
          // An error or a limit while the session still works is being retried; it stands once the turn rests.
          if (working && index === turns.length - 1 && item.line.reason !== "interrupted") return;
          const key = placeOf(item.line);
          const sent = turn.user?.atMs ?? null;
          const ended = item.line.atMs;
          const workedMs = sent !== null && ended !== null && ended >= sent ? ended - sent : null;
          // The turn's steps open from its one line (`trail`) or its one run's, never a second time from here.
          push({ key, kind: "turn_end", line: item.line, workedMs });
          return;
        }
        case "question":
          // Keyed by its place, as a call is; its call id stays one of its keys for what finds a question by it.
          push({ key: placeOf(item.line), kind: "question", line: item.line, aliases: [item.line.id] });
          return;
      }
    });
    // The turn's steps as its rail draws them: hung runs, the newest step while it works, folded once it rests.
    const own = rows.slice(itemsAt);
    const kept = !current && index === left;
    const shaped = fold || current ? shapeSteps(own, { working: current || kept, open, key: turn.key }) : hangRuns(own);
    rows.splice(itemsAt, own.length, ...(kept ? shaped.map((row) => ((row.kind === "run" || row.kind === "progress") && row.now ? { ...row, now: false } : row)) : shaped));
  });
  if (foot) rows.push({ key: "~foot", turn: "", gap: rows.length ? "foot" : "none", kind: "foot", live });
  return rows;
}

/**
 * A conversation's rows with each turn's opened Views as one row right under its words (mission-177, frame ①), where the desktop
 * draws them as tiles at the place each was opened: `listed` are the Views there are to open, by id, so one closed since leaves no
 * row. A turn that said nothing has them at its end, before the line that cut it short.
 */
export function viewsUnderWords(rows: readonly ConversationRow[], listed: (id: string) => boolean): ConversationRow[] {
  const out: ConversationRow[] = [];
  let turn: ConversationRow[] = [];
  const close = () => {
    const views = turn.filter((row) => row.kind === "views");
    const rest = turn.filter((row) => row.kind !== "views");
    const seen = new Set<string>();
    const lines = views.flatMap((row) => row.lines).filter((line) => line.part.view_id !== null && listed(line.part.view_id) && !seen.has(line.part.view_id) && seen.add(line.part.view_id));
    turn = [];
    if (lines.length === 0) { out.push(...rest); return; }
    const words = rest.findLastIndex((row) => row.kind === "text");
    const cut = rest.findIndex((row) => row.kind === "turn_end");
    const at = words >= 0 ? words + 1 : cut >= 0 ? cut : rest.length;
    out.push(...rest.slice(0, at), { ...views[0]!, gap: at === 0 ? views[0]!.gap : "part", lines }, ...rest.slice(at));
  };
  for (const row of rows) {
    if (turn.length > 0 && turn[0]!.turn !== row.turn) close();
    turn.push(row);
  }
  close();
  return out;
}

/**
 * A conversation's rows with the line of its new words over the one that holds the line `id`, their first: its own row, or its turn's one
 * line while a finished turn folds it in.
 */
export function withNewWords(rows: readonly ConversationRow[], turns: readonly ConversationTurn[], id: string | null): ConversationRow[] {
  if (id === null) return [...rows];
  const own = rows.findIndex((row) => row.key === id);
  const turn = own < 0 ? turns.find((one) => one.items.some((item) => (item.kind === "text" || item.kind === "progress") && item.line.id === id)) : undefined;
  const at = turn ? rows.findIndex((row) => row.key === `${turn.key}~trail`) : own;
  return at < 0 ? [...rows] : [...rows.slice(0, at), { key: "~new-words", turn: rows[at]!.turn, gap: "none", kind: "new_words" }, { ...rows[at]!, gap: "none" }, ...rows.slice(at + 1)];
}

/** The Views a conversation's turns draw as rows, by id, from its top: the order `viewsUnderWords` stands them in. */
export function viewsInOrder(lines: readonly ThreadLine[]): string[] {
  return conversationTurns(lines).flatMap((turn) => turn.items).flatMap((item) => (item.kind === "views" ? item.lines.flatMap((line) => line.part.view_id ?? []) : []));
}

/** How tall a row is taken to be before it is drawn and measured, in pixels: close enough that a jump lands near. */
export function rowEstimate(row: ConversationRow | undefined): number {
  if (!row) return 0;
  const gap = { none: 0, turn: 16, part: 8, foot: 12 }[row.gap];
  switch (row.kind) {
    case "user":
      return gap + 22 * Math.max(1, Math.ceil(row.line.text.length / 60)) + 16;
    case "text":
    case "progress": {
      const lines = row.line.text.split("\n").reduce((sum, line) => sum + Math.max(1, Math.ceil(line.length / 80)), 0);
      return gap + 26 * lines;
    }
    case "notices":
      return gap + 24 * (row.notices.length > 1 && row.open ? row.notices.length + 1 : 1) + row.notices.reduce((sum, notice) => sum + (notice.open ? 24 * notice.text.split("\n").length : 0), 0);
    case "letter":
      return gap + 28 + (row.open ? 24 * Math.max(1, row.letter.text.split("\n").length) : 0);
    case "views":
      return gap + 124;
    case "question":
      return gap + 22 + 22 * row.line.questions.length;
    case "foot":
      return gap + 22 + (row.live ? 22 : 0);
    case "background":
      return gap + 22 + (row.open ? 22 * Math.max(2, (row.line.output ?? "").split("\n").length) : 0);
    default:
      return gap + 22;
  }
}
