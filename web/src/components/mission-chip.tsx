import { useInterfaceTranslation } from "../i18n/client";
import { cellsFromCounts, chipLine, chipWords, conductedBy, missionCells, missionCounts, missionNumber, missionTone, missionToneOf, missionTurn, orderedNodes, turnItems, TURN_WORDS, type CellTone, type ConductorOwner } from "../missions";
import { heldBy, useDelayWords, type MissionDelay } from "./mission-hold";
import { useMissionListed } from "../notices";
import type { DeskMission } from "../desk";
import type { Mission, MissionBrief, MissionTurn } from "../snapshot";
import { cn } from "../lib/utils";
import { CheckIcon, PauseIcon, WaypointsIcon } from "lucide-react";
import type { ComponentProps, ReactNode, Ref } from "react";
import { useRemaining } from "./elapsed";
import { MissionChipFace, ProgressCells, TONE_TEXT } from "./mission-tone";
import { useShellStore } from "../store";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/**
 * The Conductor row's mission mark (PRD software-factory-conductor B14): the
 * mission it conducts as `미션 n/m`, its plan or its merge wait; pressing it
 * opens the map as a card tab on a desk. Its face is the mission icon and,
 * while it runs, `n/m`; its words move to its hint and name. Its colour is the
 * map's state colour (PRD mission-plan-visibility B35, D-23); the operator's
 * turn, a decision or a node raised to them, adds `!` before it
 * (needs-you-cleanup B5), and a mission delay a grey pause. A row that
 * conducts nothing draws nothing, so no other row moves.
 */
export function MissionChip({ agent, onOpen }: { agent: ConductorOwner; onOpen: (missionId: string) => void }) {
  const mission = useShellStore((s) => conductedBy(s.rest, agent));
  return mission ? <HeldMissionChip mission={mission} onOpen={onOpen} /> : null;
}

/** What a hover card puts on the chip that anchors it: its handlers and states, and the ref it is placed by. */
type ChipAnchor = { anchor?: ComponentProps<"button">; ref?: Ref<HTMLButtonElement> };

/** How many lines Desk's mission chip takes: two on a card or a session's head, one where an answer names the mission (Doop Q 가). */
export type ChipLines = 1 | 2;

/** The phone's chip (operator 2026-12-07, mission-135): the same chip at the phone's size, its cells left out and its count kept. */
export type ChipSize = "phone";

/**
 * Desk's mission chip, in two lines (Doop N2 가): the mission's mark, number
 * and name, then its cells, `k/n` or its state's word, and `! 내 차례` while
 * the operator's turn waits, edged in the warning colour then. One rule
 * (`chipLine`, `web/src/missions.ts`) for a job card's mission, a mission an
 * answer names and the session beside Desk that conducts one; the sidebar's
 * Conductor row keeps its one-line chip. Only the name is cut short, its
 * whole in the hint. `lines={1}` draws the same chip on one line, in the
 * place of the mission's name wherever an answer names it (Doop Q 가):
 * its cells on a fixed track so a table's rows line them up, and the
 * operator's turn as the warning edge and `!` alone, its words in the hint.
 */
function MissionChipCard({ id, title, status, done, total, cells, tone, turn, delay, lines = 2, size, onOpen, anchor, ref }: ChipAnchor & { id: string; title: string; status: Mission["status"]; done: number; total: number; cells: readonly CellTone[]; tone: CellTone; turn: MissionTurn | null; delay: MissionDelay | null; lines?: ChipLines; size?: ChipSize; onOpen: (missionId: string) => void }) {
  const { t } = useInterfaceTranslation();
  const held = useDelayWords(delay);
  const left = useRemaining(delay?.until);
  const line = chipLine(status, { done, total }, turn !== null);
  const number = missionNumber(id);
  const word = line.word ? t(line.word) : null;
  const label = [t("mission.chip.open"), title, word, line.counts, turn ? t(TURN_WORDS[turn]) : null, held].filter(Boolean).join(" · ");
  const Mark = status === "done" ? CheckIcon : WaypointsIcon;
  const mark = <Mark aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0", TONE_TEXT[tone])} />;
  const numbered = number ? <span className="shrink-0 font-mono text-micro text-muted-foreground">{number}</span> : null;
  const name = <span className={cn("min-w-0 truncate font-medium", status === "done" ? "text-mission-done" : "text-foreground")}>{title}</span>;
  const counts = line.counts ? <span className={cn("shrink-0 font-mono font-semibold tabular-nums", status === "done" && "text-mission-done")}>{line.counts}</span> : null;
  const wordTone = status === "merge_wait" ? "text-mission-review" : status === "done" ? "text-mission-done" : "text-muted-foreground";
  const paused = (place?: string) => delay ? <span className={cn("flex shrink-0 items-center gap-xxs text-muted-foreground", place)} data-mission-chip-delay="true"><PauseIcon aria-hidden="true" className="size-(--size-icon-sm)" />{left && left !== "past" ? left.text : null}</span> : null;
  const press = (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    onOpen(id);
  };
  const marks = { "aria-label": label, "data-mission-chip": id, "data-mission-chip-status": status, "data-mission-chip-tone": tone, "data-mission-chip-turn": turn ?? undefined } as const;
  const button = lines === 1 ? (
      <Button
        variant="text"
        size="inline"
        ref={ref}
        {...marks}
        data-mission-chip-lines="1"
        className={cn(
          "relative z-10 inline-flex h-auto max-w-full min-w-0 items-center gap-xs rounded-sm border bg-code-block px-xs py-px align-middle text-caption font-normal text-foreground hover:fill-hovered hover:text-foreground",
          turn ? "border-warning" : "border-hairline",
          status === "cancelled" && "opacity-(--opacity-dimmed)",
        )}
        onClick={press}
        {...anchor}
      >
        {mark}
        {numbered}
        {name}
        {line.cells && size !== "phone" ? <ProgressCells tones={cells} size="track" /> : null}
        {counts}
        {turn ? <span aria-hidden="true" className="shrink-0 font-semibold text-warning" data-mission-chip-word="true">!</span> : word ? <span className={cn("shrink-0 text-micro", wordTone)} data-mission-chip-word="true">{word}</span> : null}
        {paused()}
      </Button>
  ) : (
      <Button
        variant="text"
        size="inline"
        ref={ref}
        {...marks}
        data-mission-chip-card="true"
        className={cn(
          "relative z-10 flex h-auto min-w-(--size-mission-card-min) max-w-(--size-mission-card-max) flex-col items-stretch justify-start gap-xxs rounded-sm border bg-card px-xs py-xxs text-left font-normal text-foreground hover:bg-accent hover:text-foreground",
          turn ? "border-warning" : "border-border",
          status === "cancelled" && "opacity-(--opacity-dimmed)",
        )}
        onClick={press}
        {...anchor}
      >
        <span className="flex min-w-0 items-center gap-xs text-caption">
          {mark}
          {numbered}
          {name}
        </span>
        <span className="flex min-w-0 items-center gap-xs text-micro" data-mission-chip-line="true">
          {line.cells && size !== "phone" ? <ProgressCells tones={cells} size="head" className="min-w-(--size-chip-bar)" /> : null}
          {counts}
          {word ? <span className={cn("min-w-0 truncate", turn ? "font-semibold text-warning" : wordTone)} data-mission-chip-word="true">{turn ? `! ${word}` : word}</span> : null}
          {paused("ml-auto")}
        </span>
      </Button>
  );
  // Given the pane's hover card as its anchor, the card is the hover; else the hint says the chip.
  return anchor ? button : <Hint label={label}>{button}</Hint>;
}

/** A mission as its chip draws it: the shared rules' brief, its name and the delay holding it, as the window's store or the phone's holds it. */
export type ChipMission = MissionBrief & Pick<Mission, "title"> & Partial<Pick<Mission, "delay" | "delay_until_unix_ms">>;

/**
 * Desk's chip of a mission from its values (`listed`: whether it stands in 내 차례), wherever they are held: its cells are the
 * nodes', its colour the one every chip wears; `anchor` and `ref` make it the anchor of a hover card (the Conductor pane's).
 */
export function MissionChipOf({ mission, listed, lines, size, onOpen, anchor, ref }: ChipAnchor & { mission: ChipMission; listed: boolean; lines?: ChipLines; size?: ChipSize; onOpen: (missionId: string) => void }) {
  const { done, total } = missionCounts(mission);
  return <MissionChipCard id={mission.id} title={mission.title} status={mission.status} done={done} total={total} cells={missionCells(mission)} tone={missionTone(mission, listed)} turn={missionTurn(mission, listed)} delay={heldBy(mission)} lines={lines} size={size} onOpen={onOpen} anchor={anchor} ref={ref} />;
}

/** Desk's chip of a mission as the window's store holds it now. */
export function StoredMissionChip({ mission, ...chip }: ChipAnchor & { mission: Mission; lines?: ChipLines; onOpen: (missionId: string) => void }) {
  const listed = useMissionListed(mission.id);
  return <MissionChipOf mission={mission} listed={listed} {...chip} />;
}

/** Desk's job card carries a mission's counts, not its nodes' states, so a mission the store does not hold draws its cells from the counts and a running one in the working colour. */
const DESK_NOT_STALLED = false;

/** A job's mission, as the job carries it (B34): the store's mission when the app holds it, else the counts the job carries. */
export function DeskMissionChip({ mission, lines, onOpen }: { mission: DeskMission; lines?: ChipLines; onOpen: (missionId: string) => void }) {
  const held = useShellStore((s) => s.rest?.missions?.items.find((one) => one.id === mission.id) ?? null);
  if (held) return <StoredMissionChip mission={held} lines={lines} onOpen={onOpen} />;
  const delay = mission.delay ? { line: mission.delay, until: mission.delay_until_unix_ms ?? null } : null;
  const counts = { done: mission.done, total: mission.total };
  return <MissionChipCard id={mission.id} title={mission.title} status={mission.status} {...counts} cells={cellsFromCounts(counts)} tone={missionToneOf(mission.status, mission.turn !== null, DESK_NOT_STALLED)} turn={mission.turn} delay={delay} lines={lines} onOpen={onOpen} />;
}

/**
 * What a mission does now, in a few words, for a row that lists it (Doop ⑬): what it asks the operator (the
 * Conductor's decision, or the node raised to them), else the node at work; nothing for a mission the store does not
 * hold, whose card carries only its counts.
 */
function missionNow(mission: Mission): string | null {
  const [first] = turnItems(mission, () => null);
  if (first?.kind === "decision") return mission.decision;
  if (first && "node" in first) return first.node.title;
  return orderedNodes(mission).find((node) => node.status === "working")?.title ?? null;
}

/**
 * A mission as a plain row of 개요 (Hide Bot 2 B50, Doop ⑬), drawn as a session row is, with no box. The part's name
 * carries the mission icon once (operator 2026-12-06, Doop `YGr_N3Z_iL` A), so the row leads with a dot in its state's
 * colour, ✓ once done, in the column under that icon; then its number and name, and under them its cells, `k/n`,
 * `확인하기` while it waits on the operator and what it does now. The row around it is the press; `end` stands at the
 * first line's end (the thread it came from).
 */
export function MissionRowFace({ mission, end = null }: { mission: DeskMission; end?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const held = useShellStore((s) => s.rest?.missions?.items.find((one) => one.id === mission.id) ?? null);
  const counts = held ? missionCounts(held) : { done: mission.done, total: mission.total };
  const status = held?.status ?? mission.status;
  const listed = useMissionListed(mission.id);
  const turn = held ? missionTurn(held, listed) : mission.turn;
  const tone = held ? missionTone(held, listed) : missionToneOf(mission.status, mission.turn !== null, DESK_NOT_STALLED);
  const cells = held ? missionCells(held) : cellsFromCounts(counts);
  const line = chipLine(status, counts, turn !== null);
  const now = held ? missionNow(held) : null;
  const number = missionNumber(mission.id);
  return (
    <span className="grid min-w-0 flex-1 grid-cols-[var(--size-icon)_minmax(0,1fr)] items-center gap-x-sm gap-y-xxs" data-mission-row={mission.id} data-mission-row-turn={turn ?? undefined}>
      <span className={cn("flex justify-center", TONE_TEXT[tone])} data-mission-row-state={status === "done" ? "done" : tone}>
        {status === "done" ? <CheckIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <span aria-hidden="true" className="size-(--size-status-mark) rounded-full bg-current" />}
      </span>
      <span className="flex min-w-0 items-center gap-xs">
        {number ? <span className="shrink-0 font-mono text-micro text-muted-foreground">{number}</span> : null}
        <span className={cn("min-w-0 flex-1 truncate text-body font-semibold", status === "done" ? "text-mission-done" : "text-foreground")}>{mission.title}</span>
        {end}
      </span>
      <span className="col-start-2 flex min-w-0 items-center gap-xs text-caption text-muted-foreground" data-mission-row-line="true">
        {line.cells ? <ProgressCells tones={cells} size="head" className="min-w-(--size-chip-bar)" /> : null}
        {line.counts ? <span className="shrink-0 font-mono tabular-nums">{line.counts}</span> : null}
        {turn ? <span className="shrink-0 rounded-xs bg-warning/15 px-xxs text-micro font-medium text-warning" data-mission-row-ask="true">{t("missionScreen.pill.attention")}</span> : null}
        {now ? <span className="min-w-0 truncate" data-mission-row-now="true">{turn ? now : `· ${now}`}</span> : !line.counts && line.word ? <span className="min-w-0 truncate">{t(line.word)}</span> : null}
      </span>
    </span>
  );
}

function HeldMissionChip({ mission, onOpen }: { mission: Mission; onOpen: (missionId: string) => void }) {
  const { t } = useInterfaceTranslation();
  const { key, counts } = chipWords(mission);
  const listed = useMissionListed(mission.id);
  const tone = missionTone(mission, listed);
  return <MissionChipView id={mission.id} title={mission.title} words={t(key)} counts={counts} tone={tone} turn={missionTurn(mission, listed)} delay={heldBy(mission)} status={mission.status} onOpen={onOpen} />;
}

/** The sidebar's one-line chip itself, from its values alone. */
export function MissionChipView({ id, title, words, counts, tone, turn, delay, status, onOpen }: {
  id: string;
  title: string;
  /** The chip's words, such as `미션`, said by its hint and name. */
  words: string;
  /** `k/n`, or nothing while the mission plans or waits. */
  counts: string | null;
  tone: CellTone;
  /** The operator's turn, marked `!`. */
  turn: MissionTurn | null;
  /** The mission delay holding it, marked by a grey pause and said by its name with how long it still holds. */
  delay: MissionDelay | null;
  status?: string;
  onOpen: (missionId: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const held = useDelayWords(delay);
  const label = [t("mission.chip.open"), title, words, counts, turn ? t(TURN_WORDS[turn]) : null, held].filter(Boolean).join(" · ");
  return (
    <Hint label={label}>
      <button
        type="button"
        aria-label={label}
        data-mission-chip={id}
        data-mission-chip-status={status}
        data-mission-chip-tone={tone}
        data-mission-chip-turn={turn ?? undefined}
        data-mission-chip-delay={delay ? "true" : undefined}
        className={cn("relative z-10 flex shrink-0 items-center gap-xxs rounded-xs bg-secondary px-xs text-micro outline-none hover:fill-hovered focus-visible:ring-1 focus-visible:ring-ring", TONE_TEXT[tone])}
        onClick={(event) => {
          event.stopPropagation();
          onOpen(id);
        }}
      >
        <MissionChipFace turn={turn !== null} delay={delay !== null} status={status} counts={counts} />
      </button>
    </Hint>
  );
}
