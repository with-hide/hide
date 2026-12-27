import { PauseIcon } from "lucide-react";
import { useInterfaceTranslation } from "../i18n/client";
import { missionDelay, missionHalted } from "../missions";
import type { Mission, MissionNodeWait } from "../snapshot";
import { useRemaining } from "./elapsed";

/** What holds a mission as a chip says it: the operator's stop, or the Conductor's delay with its reason and when it ends by itself. */
export type MissionDelay = { line: string; until: number | null } | { halted: true; line: null; until: null };

/** What holds an open mission: the operator's stop (`missionHalted`), else its delay (`missionDelay`) with its end. */
export function heldBy(mission: Pick<Mission, "status"> & Partial<Pick<Mission, "delay" | "delay_until_unix_ms" | "halt">>): MissionDelay | null {
  if (missionHalted(mission)) return { halted: true, line: null, until: null };
  const line = missionDelay(mission);
  return line ? { line, until: mission.delay_until_unix_ms ?? null } : null;
}

/**
 * The words a held mission's state pill says in place of `진행 중`:
 * `보류 · 40분` while its delay holds, `보류` once its end has passed and
 * the core has not lifted it yet. None while nothing holds the mission.
 */
export function useDelayPill(mission: Mission): string | null {
  const { t } = useInterfaceTranslation();
  const delay = heldBy(mission);
  const left = useRemaining(delay?.until);
  if (!delay) return null;
  if (delay.line === null) return t("mission.pill.halted");
  return left && left !== "past" ? t("mission.pill.heldLeft", { left: left.text }) : t("mission.pill.held");
}

/** What a chip's name says of a mission delay: `새 작업 보류 · <why> · 40분`, the time gone once its end has passed. */
export function useDelayWords(delay: MissionDelay | null): string | null {
  const { t } = useInterfaceTranslation();
  const left = useRemaining(delay?.until);
  if (!delay) return null;
  if (delay.line === null) return t("mission.halt.byYou");
  return left && left !== "past" ? t("mission.delayLeft", { line: delay.line, left: left.text }) : t("mission.delay", { line: delay.line });
}

/** The pause mark a held pill leads with. */
export function HeldMark() {
  return <PauseIcon aria-hidden="true" className="size-(--size-icon-sm)" />;
}

/** A waiting node's words: why first, then how long it still waits while the core has not lifted it yet; `full` is the whole sentence for the hover and the card's name. */
/** A Conductor's wait in words: why, how long it still waits, and the two as one line for a hover or a name. */
export type WaitWords = { why: string; left: string | null; full: string };

export function useWaitWords(wait: MissionNodeWait | null | undefined): WaitWords | null {
  const { t } = useInterfaceTranslation();
  const left = useRemaining(wait?.until_unix_ms);
  if (!wait) return null;
  const still = left && left !== "past" ? left.text : null;
  return {
    why: t("mission.wait", { why: wait.why }),
    left: still,
    full: still ? t("mission.waitLeft", { why: wait.why, left: still }) : t("mission.wait", { why: wait.why }),
  };
}

/**
 * A node its Conductor set waiting, by its own hold or the mission's delay
 * (`Mission::wait_of`; PRD letters-missions-simplify B21), as the desktop's
 * and the phone's cards draw it: a grey pause, `기다리는 중 · <why>` cut when
 * it runs long, and how long it still waits whole at the line's end
 * (operator decision 2026-11-11).
 */
export function NodeWaitLine({ wait, words }: { wait: MissionNodeWait; words: WaitWords }) {
  return (
    <span className="flex min-w-0 items-center gap-xxs text-caption text-muted-foreground" title={words.full} data-node-wait={wait.mission ? "mission" : "node"}>
      <HeldMark />
      <span className="min-w-0 truncate">{words.why}</span>
      {words.left ? <span className="shrink-0 whitespace-nowrap" data-node-wait-left="true">· {words.left}</span> : null}
    </span>
  );
}
