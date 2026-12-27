// Desk's own conversation as rows (mockup v3 section 8): each reply's words cut where its calls, thoughts and items
// came, and fed to the one row rule a session's conversation is drawn by (`conversationTurns`, `conversationRows`), so
// Desk's words are led by ●, the calls between them fold into gray lines that open in place, and the call running now
// stands in the working line. Desk's own items (the operator's words, cards, notices, marker lines) keep their place: one
// that came while a turn ran stands where it came in that turn, the rest where the record holds them.

import type { DeskCompaction, DeskItem, DeskMention, DeskMissionMention, DeskSessionRef, DeskTurnLine, ThreadLine, TurnEndReason } from "../../desk";
import type { DeskAutomationMention, DeskReplyEnd } from "../../snapshot";
import { answeredLine, chipMention, handedSession, letterKindOf, lineIdOf, threadLines, type AcpSessionUpdate, type AcpToolCallFields } from "../../desk";
import { markdownSyntax } from "../../markdownSyntax";
import { conversationRows, conversationTurns, cutShort, isStep, lastWordsAsAnswer, loneRun, newestStep, trailSummary, type AgentLine, type ConversationRow, type TrailSummary } from "../conversation/rows";

/** A turn of Desk's as its rows are built from it: a reply the record keeps, or the one being written. */
/** A reply's end as its end line says it; a turn that ended of itself has none. */
function cutEnd(end: DeskReplyEnd | undefined): DeskTurnSource["end"] {
  return end && end.reason !== "done" ? { reason: end.reason, worked_ms: end.worked_ms } : null;
}

export type DeskTurnSource = {
  /** Names its lines and rows: `r<id>` for a kept reply, `live<n>` for the one being written (`useHandedTurns`). */
  key: string;
  text: string;
  lines: readonly DeskTurnLine[];
  /** Lines a cap dropped from its front. */
  cut: number;
  /** Where the agent compacted during the turn, beside its lines (`DeskCompaction`). */
  compactions: readonly DeskCompaction[];
  /** How long the agent thought before its first words. */
  thoughtMs: number | null;
  mentions: readonly DeskMention[];
  missions: readonly DeskMissionMention[];
  /** The automations it names (PRD bot-automation B7). */
  automations?: readonly DeskAutomationMention[];
  live: boolean;
  stopped: boolean;
  /** Why a stopped reply ended and how long it worked, as the core wrote it; its end line stands only with it. */
  end?: { reason: TurnEndReason; worked_ms: number } | null;
};

/** What a segment's rows need beyond the rule's: the turn they come from and the items its part and letter rows stand for. */
export type DeskSegment = {
  source: DeskTurnSource;
  rows: ConversationRow[];
  /** The turn's first gray line, which says how long it thought and how many lines were cut. */
  firstRun: string | null;
  /** The turn's last piece of words. */
  lastWords: string | null;
};

export type DeskRow =
  /** One of Desk's own items, drawn as Desk draws it; `turn` is the reply's key when it came inside that reply. */
  | { key: string; kind: "item"; item: DeskItem; index: number; turn?: string }
  /** A run of a turn's words, calls and the sessions and letters it came with, drawn by the row rule. */
  | { key: string; kind: "segment"; segment: DeskSegment }
  /** A turn with no words or calls, its finished command said alone. */
  | { key: string; kind: "end"; source: DeskTurnSource }
  /** Where a turn was stopped or its program ended: one end line, no one's (operator 2026-12-06); its steps open from the reply's one line. */
  | { key: string; kind: "turn_end"; source: DeskTurnSource }
  /**
   * A finished reply's steps, its pieces' and the items that came inside it alike, folded into one line over its answer
   * (Doop frame dqk_SRhC8M ③): its counts, and while `open` the steps stand under it as they were drawn while it worked.
   */
  | { key: string; kind: "trail"; source: DeskTurnSource; summary: TrailSummary; open: boolean }
  /** A turn whose lines a cap took all of: its gray line says so with nothing to open. */
  | { key: string; kind: "cut"; source: DeskTurnSource }
  /** Where the agent compacted during a turn: no one's line between the turn's messages, which it splits. */
  | { key: string; kind: "compaction"; source: DeskTurnSource };

/** Whether an item that came inside a reply is one of its steps, which its rail draws and its finished line folds. */
export function stepItem(item: DeskItem): boolean {
  return item.kind === "letter" || item.kind === "handed" || item.kind === "session_end" || item.kind === "answered" || item.kind === "job";
}

/**
 * A finished reply's steps in one line (frame dqk_SRhC8M ③), its rows from `start` changed in place: its pieces' steps
 * and the step items that came inside it folded under one `trail` row at its start, open while `open` holds its key, or
 * a lone run standing as that line itself (`bare`). Its counts are its runs', its answered asks, the letters it sent and
 * handed and the sessions it started, with how long it thought and the lines a cap left out.
 */
function foldReply(rows: DeskRow[], start: number, source: DeskTurnSource, open: ReadonlySet<string>): void {
  // A reply that wrote no words after its calls keeps its last words in view as its answer (`lastWordsAsAnswer`).
  const segments = rows.slice(start).flatMap((row) => (row.kind === "segment" ? [row.segment] : []));
  const answered = lastWordsAsAnswer(segments.flatMap((segment) => segment.rows));
  let at = 0;
  for (const segment of segments) segment.rows = answered.slice(at, (at += segment.rows.length));
  const own = rows.slice(start);
  const items = own.filter((row): row is Extract<DeskRow, { kind: "item" }> => row.kind === "item" && row.turn === source.key && stepItem(row.item));
  const steps = own.flatMap((row) => (row.kind === "segment" ? row.segment.rows.filter(isStep) : []));
  if (steps.length + items.length === 0) return;
  if (loneRun(steps, items.length)) {
    for (const row of own) if (row.kind === "segment") row.segment.rows = row.segment.rows.map((one) => (one.kind === "run" ? { ...one, bare: true } : one));
    return;
  }
  const count = (kinds: readonly DeskItem["kind"][]) => items.filter((row) => kinds.includes(row.item.kind)).length;
  const base = trailSummary(steps, { thoughtMs: source.thoughtMs, cut: source.cut, asks: count(["answered"]) });
  const summary: TrailSummary = { ...base, letters: base.letters + count(["letter", "handed"]), sessions: base.sessions + count(["job"]) };
  const key = `${source.key}~trail`;
  const unfolded = open.has(key);
  const kept = unfolded ? own : own.flatMap((row): DeskRow[] => {
    if (row.kind === "item" && items.includes(row)) return [];
    if (row.kind !== "segment") return [row];
    const left = row.segment.rows.filter((one) => !isStep(one));
    if (left.length === 0) return [];
    row.segment.rows = left;
    return [row];
  });
  rows.splice(start, own.length, { key, kind: "trail", source, summary, open: unfolded }, ...kept);
}

/**
 * A reply being written, whose pieces each shaped their own steps: across them all its one step stands alone off the
 * rail (`bare`), and from two steps on the newest is `now` on the rail, whichever piece holds it.
 */
function settleLive(rows: readonly DeskRow[], start: number, source: DeskTurnSource): void {
  const segments = rows.slice(start).flatMap((row) => (row.kind === "segment" ? [row.segment] : []));
  const items = rows.slice(start).filter((row) => row.kind === "item" && row.turn === source.key && stepItem(row.item)).length;
  const steps = segments.flatMap((segment) => segment.rows.filter(isStep));
  const last = steps.at(-1);
  for (const segment of segments) {
    segment.rows = segment.rows.map((row) => {
      if (row.kind !== "run" && row.kind !== "progress") return row;
      const rest = { ...row, bare: false, now: false };
      return row === last ? newestStep(rest, steps.length + items) : rest;
    });
  }
}

/** The item a part or a letter row stands for, by the line (a session Desk started) or the letter's peer (one it sent). */
export type DeskRowItems = WeakMap<object, DeskItem>;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

const replyChips = new WeakMap<object, DeskMention[]>();

/** A reply's sessions as mentions, one array per reply value, so its chips are drawn once whatever moves around it. */
export function replyMentions(item: Extract<DeskItem, { kind: "reply" }>): DeskMention[] {
  let mentions = replyChips.get(item);
  if (!mentions) {
    mentions = item.mentions.map(chipMention);
    replyChips.set(item, mentions);
  }
  return mentions;
}

/** The item ids a turn's lines place among its words: drawn there, never again at their own place. */
function placedIds(sources: readonly DeskTurnSource[]): Set<number> {
  const ids = new Set<number>();
  for (const source of sources) for (const line of source.lines) if (line.kind === "item") ids.add(line.id);
  return ids;
}

/** Each call line of Desk's turns as the thread rule reads it. */
type ReadCalls = ReadonlyMap<DeskTurnLine, ThreadLine>;

/**
 * Every call line of Desk's turns, in the order they came, read together by the one thread rule (`threadLines`), so
 * where background work ended joins where it started, the command and how long it ran, whichever turn started it, as a
 * session's conversation joins them over every page it holds. A start draws nothing.
 */
function readCalls(sources: readonly DeskTurnSource[]): ReadCalls {
  const calls = sources.flatMap((source) => source.lines.filter((line): line is Extract<DeskTurnLine, { kind: "tool" }> => line.kind === "tool" && line.call.sessionUpdate !== "agent_message_chunk"));
  const read = threadLines(calls.map((line) => line.call as unknown as AcpSessionUpdate), {}, undefined, calls.map((_, index) => String(index)));
  const byPlace = new Map(calls.map((line, index) => [lineIdOf(String(index)), line]));
  const lines = new Map<DeskTurnLine, ThreadLine>();
  for (const line of read) {
    const call = "at" in line ? byPlace.get(line.at) : undefined;
    if (call) lines.set(call, line);
  }
  return lines;
}

/** Where the agent compacted, as a piece of its turn. */
type Compacted = { compacted: DeskCompaction };

/** A displayed background end inside raw words goes after the whole block.
 *  This also keeps an open fence whole while the next chunk is still coming.
 *  Lezer uses string offsets, so walk its top-level blocks once in byte order. */
function backgroundCuts(source: DeskTurnSource, calls: ReadCalls, byteLength: number): Map<number, number> {
  const cuts = new Map<number, number>();
  const marks = source.lines.filter((line) => line.at > 0 && line.at < byteLength && calls.get(line)?.kind === "background")
    .map((line) => line.at).sort((a, b) => a - b);
  if (!marks.length) return cuts;

  let mark = 0;
  let chars = 0;
  let bytes = 0;
  for (let block = markdownSyntax.parse(source.text).topNode.firstChild; block && mark < marks.length; block = block.nextSibling) {
    const from = bytes + encoder.encode(source.text.slice(chars, block.from)).length;
    bytes = from + encoder.encode(source.text.slice(block.from, block.to)).length;
    chars = block.to;
    while (mark < marks.length && marks[mark]! < bytes) {
      const at = marks[mark++]!;
      if (at > from) cuts.set(at, bytes);
    }
  }
  return cuts;
}

/**
 * A turn's words and lines as lines of the rule, cut into segments wherever one of Desk's own items that the rule does
 * not draw (an approval card, a notice) came, and wherever the agent compacted, before the line the core placed it
 * before (`DeskCompaction.before`): words between two `at`s are one piece, a call is its thread line, a session Desk
 * started a part, a letter it sent a letter.
 */
function turnPieces(source: DeskTurnSource, byId: ReadonlyMap<number, DeskItem>, items: DeskRowItems, calls: ReadCalls): (ThreadLine[] | DeskItem | Compacted)[] {
  const bytes = encoder.encode(source.text);
  const pieces: (ThreadLine[] | DeskItem | Compacted)[] = [];
  let segment: ThreadLine[] = [];
  const compactions = [...source.compactions].sort((one, other) => one.before - other.before || one.at - other.at);
  let at = 0;
  const closing = source.live ? source.lines.findLast((line) => {
    if (line.kind !== "tool" || line.call.sessionUpdate !== "tool_call") return false;
    const meta = (line.call as AcpToolCallFields)._meta?.hide;
    return !meta?.background_end && !meta?.background_start;
  })?.at ?? 0 : 0;
  const words = (until: number) => {
    const end = Math.min(Math.max(until, at), bytes.length);
    const text = decoder.decode(bytes.subarray(at, end)).replace(/^[\r\n]+/, "").trimEnd();
    if (text.trim()) segment.push({ kind: "agent", id: `${source.key}~w${at}`, message: null, text, atMs: null, progress: end <= closing } satisfies AgentLine);
    at = end;
  };
  const place = (line: DeskTurnLine, index: number, cut: number) => {
    switch (line.kind) {
      case "tool": {
        const update = line.call as AcpSessionUpdate;
        if (update.sessionUpdate === "agent_message_chunk" && update.content?.type === "text") {
          words(cut);
          segment.push({ kind: "agent", id: `${source.key}~p${index}`, message: null, text: update.content.text, atMs: update._meta?.hide?.at_ms ?? null, progress: true });
          return;
        }
        const read = calls.get(line);
        // A record that draws no row cannot cut the words around it.
        if (!read) return;
        words(cut);
        // The call's key in the conversation is its place in Desk's record, the reply's key and the call's id.
        const id = `${source.key}~${read.id}`;
        segment.push(read.kind === "tool" || read.kind === "hide" || read.kind === "question" || read.kind === "background" ? { ...read, id, at: id } : { ...read, id });
        return;
      }
      case "thought":
        words(cut);
        segment.push({ kind: "thought", id: `${source.key}~t${index}`, message: null, text: line.text });
        return;
      case "item": {
        const item = byId.get(line.id);
        if (!item) return;
        words(cut);
        const id = `${source.key}~i${item.id}`;
        if (item.kind === "job") {
          const session: DeskSessionRef = { name: item.job_id, mark: null, agent_kind: null };
          const part: ThreadLine = { kind: "hide", id, at: id, part: { kind: "spawn", session, target: item.job_id }, command: null };
          items.set(part, item);
          segment.push(part);
          return;
        }
        if (item.kind === "handed") {
          const peer = handedSession(item);
          items.set(peer, item);
          segment.push({ kind: "hide", id, at: id, part: { kind: "letter", peer, body: item.body || item.line, letterKind: letterKindOf(item.letter_kind), target: id }, command: null });
          return;
        }
        if (segment.length) pieces.push(segment);
        segment = [];
        pieces.push(item);
        return;
      }
    }
  };
  const cuts = backgroundCuts(source, calls, bytes.length);
  const ordered: ({ at: number; line: DeskTurnLine; index: number } | { at: number; mark: DeskCompaction })[] = [];
  let compacted = 0;
  // Combine the lines in the order the core gave them. When a background
  // end moves, include the compaction dividers in that visual ordering.
  const compactUntil = (index: number) => {
    while (compacted < compactions.length && compactions[compacted]!.before <= index) {
      const mark = compactions[compacted++]!;
      ordered.push({ at: mark.at, mark });
    }
  };
  source.lines.forEach((line, index) => {
    compactUntil(index);
    const cut = calls.get(line)?.kind === "background" ? cuts.get(line.at) : undefined;
    ordered.push({ at: cut ?? line.at, line, index });
  });
  compactUntil(Infinity);
  if (cuts.size) ordered.sort((a, b) => a.at - b.at);
  for (const one of ordered) {
    if ("line" in one) {
      place(one.line, one.index, one.at);
    } else {
      words(one.at);
      if (segment.length) pieces.push(segment);
      segment = [];
      pieces.push({ compacted: one.mark });
    }
  }
  words(bytes.length);
  if (segment.length) pieces.push(segment);
  return pieces;
}

/**
 * Desk's conversation as rows: each item at its place, each reply as its turn's segments with the items that came in
 * it, and the turn being written last, its last segment carrying the working foot while `working`. `open` holds the runs
 * and letters the operator unfolded.
 */
export function deskRows(all: readonly DeskItem[], live: DeskTurnSource | null, { open, working, fold = true }: { open: ReadonlySet<string>; working: boolean; /** Whether a finished reply folds its steps into one line (`foldReply`); the steps' own tests read them unfolded. */ fold?: boolean }): { rows: DeskRow[]; items: DeskRowItems } {
  // An answered line kept before 2026-12-04 whose keys only moved the highlight says nothing, so it is no row.
  const items = all.filter((item) => item.kind !== "answered" || answeredLine(item) !== null);
  const byId = new Map(items.map((item) => [item.id, item]));
  const sources = new Map<number, DeskTurnSource>();
  items.forEach((item, index) => {
    if (item.kind !== "reply") return;
    const next = items[index + 1];
    // A stopped reply the failed turn's notice follows says it stopped once, in the notice.
    const failed = next?.kind === "notice" && next.notice === "turn_failed";
    sources.set(item.id, { key: `r${item.id}`, text: item.text, lines: item.lines ?? [], cut: item.lines_cut ?? 0, compactions: item.compactions ?? [], thoughtMs: item.thought_ms, mentions: replyMentions(item), missions: item.missions, automations: item.automations, live: false, stopped: item.state === "stopped" && !failed, end: cutEnd(item.end) });
  });
  const turns = [...sources.values(), ...(live ? [live] : [])];
  const placed = placedIds(turns);
  const calls = readCalls(turns);
  const partItems: DeskRowItems = new WeakMap();
  const rows: DeskRow[] = [];
  const turn = (source: DeskTurnSource, foot: boolean) => {
    // A stopped reply's calls run no more, whatever its record left them as.
    const pieces = turnPieces(source, byId, partItems, calls).map((piece) => (source.stopped && Array.isArray(piece) ? cutShort(piece) : piece));
    if (foot && !Array.isArray(pieces.at(-1))) pieces.push([]);
    const start = rows.length;
    let firstRun: string | null = null;
    let lastWords: string | null = null;
    const segments: DeskSegment[] = [];
    pieces.forEach((piece, at) => {
      if ("compacted" in piece) {
        rows.push({ key: `${source.key}~compacted:${piece.compacted.at_ms ?? "undated"}`, kind: "compaction", source });
        return;
      }
      if (!Array.isArray(piece)) {
        rows.push({ key: `${source.key}~item${piece.id}`, kind: "item", item: piece, index: items.indexOf(piece), turn: source.key });
        return;
      }
      const last = at === pieces.length - 1;
      // A reply folds its steps across its pieces itself (`foldReply`), so no piece folds its own.
      const segmentRows = conversationRows(conversationTurns(piece, false), { working: foot && last, open, handed: false, foot: foot && last, fold: false });
      for (const row of segmentRows) {
        if (row.kind === "run" && firstRun === null) firstRun = row.key;
        if (row.kind === "text") lastWords = row.key;
      }
      const segment: DeskSegment = { source, rows: segmentRows, firstRun: null, lastWords: null };
      segments.push(segment);
      rows.push({ key: `${source.key}~s${at}`, kind: "segment", segment });
    });
    for (const segment of segments) {
      segment.firstRun = firstRun;
      segment.lastWords = lastWords;
    }
    if (!source.live && fold) foldReply(rows, start, source, open);
    if (source.live) settleLive(rows, start, source);
    if (firstRun === null && source.cut > 0) rows.splice(start, 0, { key: `${source.key}~cut`, kind: "cut", source });
    if (source.end && !source.live) {
      rows.push({ key: `${source.key}~turn_end`, kind: "turn_end", source });
    } else if (lastWords === null && !source.live && source.lines.length === 0) rows.push({ key: `${source.key}~end`, kind: "end", source });
    return start;
  };
  items.forEach((item, index) => {
    if (placed.has(item.id)) return;
    if (item.kind === "reply") {
      // A reply's first row keeps the reply's id as its key, which a kept scroll place names it by.
      const start = turn(sources.get(item.id)!, false);
      if (rows[start]) rows[start] = { ...rows[start], key: String(item.id) };
    }
    else rows.push({ key: String(item.id), kind: "item", item, index });
  });
  if (live) {
    // The turn's first row keeps the turn's key, as a reply's keeps its id, so the reply it ends as can take its line.
    const start = turn(live, working);
    if (rows[start]) rows[start] = { ...rows[start], key: live.key };
  }
  return { rows, items: partItems };
}

/**
 * The key of the row that draws Desk item `item`, the one place an item is found among `deskRows`' rows: a reply's
 * first row (keyed by the reply's id), an item's own row, or the row it stands in inside the reply it came in (a card
 * the bot asked with while it answered, keyed `r<reply>~item<id>`); null when no row draws it.
 */
export function deskItemRow(rows: readonly DeskRow[], item: number): string | null {
  const own = String(item);
  return rows.find((row) => row.key === own || (row.kind === "item" && row.item.id === item))?.key ?? null;
}
