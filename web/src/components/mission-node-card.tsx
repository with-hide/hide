import type { TFunction } from "i18next";
import { KeyRoundIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { AgentMark } from "../AgentMark";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { BranchLine, ResultLine, WaitCard } from "../missionLine";
import { pacedSteps, type NodeLook, type NodePace, type StepTone } from "../missions";
import type { MissionGate, MissionNode, MissionNodeWait } from "../snapshot";
import { OperatorBand } from "./mission-gate";
import { MissionGraphCard } from "./mission-graph-card";
import { NodeWaitLine, type WaitWords } from "./mission-hold";
import { BranchLineView, ResultLineView, WaitCardLines, WaitStateMark } from "./mission-line";
import { ProgressCells, STEP_FILL } from "./mission-tone";

/** Who works a node as its card's worker row names them: the agent, the model alone, and the mark a planned run carries (D-51). */
export type NodeCardRun = { agent: string | null; model: string | null; profile?: string | null; mark: string | null; from: "launch" | "plan" };

/** How a node's work goes, as its card's bar draws it: each step's tone, the step being worked, and a planned node's line before a worker starts. */
export type NodeCardSteps = { source: "worker" | "plan"; tones: readonly StepTone[]; now: string | null; planned: string | null };

/**
 * What a node's card draws, read by each map from its own node (`MissionMap`'s
 * desktop node, `PhoneMissionMap`'s frame) so both draw one card: every value
 * is already worded, and a row with nothing to hold is not drawn.
 */
export type NodeCardFacts = {
  look: NodeLook;
  word: string;
  /** The card waits on the operator: 내 차례's border, ring and dot. */
  yours: boolean;
  pace: NodePace | null;
  failed: boolean;
  gate: Pick<MissionGate, "state" | "look"> | null;
  mergeDue: boolean;
  run: NodeCardRun | null;
  /** `n분째` while it runs, `n 걸림` once it ended, `멈춘 지 n분` while stopped. */
  took: { text: string; state: "running" | "total" | "stopped" } | null;
  /** What its worker does when that is not work: resting on something or asleep, else stopped in the stopped colour. */
  doing: { text: string; full?: string; state: string; stopped: boolean } | null;
  wait: { wait: MissionNodeWait; words: WaitWords } | null;
  /** A worker's person's turn: a key and what and where. */
  human: string | null;
  /** Why it waits on someone, where no hover says it (the phone). */
  reason: string | null;
  steps: NodeCardSteps | null;
  /** The bottom line: a waiting node's condition, else the branch line, else the result line, with the marks at its first row's end. */
  waits: WaitCard | null;
  branch: BranchLine | null;
  result: ResultLine | null;
  marks: ReactNode;
};

/**
 * A node on a mission's map, the same card on the desktop and the phone (PRD
 * mission-node-simple D-07, B1-B3; PRD mission-destination D-51-D-55,
 * B54-B60), five rows apart by one spacing token: its state's mark and its
 * title on one line that ends in an ellipsis before anything else does; the
 * band of what the operator does, its gate's `볼 것` and a merge that is
 * theirs now; its worker's agent mark, model and how long it has taken; why
 * its worker does not work, the wait its Conductor set, a person's turn or
 * why it waits on someone; a bar of one cell per step of how its work goes
 * (done, being worked, or only planned) with the step being worked under it,
 * or `계획 n단계 · 시작 전` before a worker starts; and under a hairline its
 * bottom line: for a node that changes code where its branch goes, for one
 * that does not its result, its marks at the end of its first row. A line
 * with nothing to hold is not drawn. What a press does, the hover, a remote
 * device's tab and Hide's own mark are the map's (`MissionMap`, `PhoneMissionMap`).
 */
export function MissionNodeCard({ node, facts, accessory, tab, remote = false, gateVia = null, ...props }: {
  node: Pick<MissionNode, "key" | "title" | "kind" | "status" | "blocked">;
  facts: NodeCardFacts;
  accessory?: ReactNode;
  tab?: ReactNode;
  /** The worker runs on another device: a stripe down the card's left edge. */
  remote?: boolean;
  /** How a passed gate was passed, said under the band where no hover says it (the phone). */
  gateVia?: string | null;
} & Omit<ComponentProps<typeof MissionGraphCard>, "node" | "look" | "word" | "yours" | "pace" | "failed" | "mark" | "title" | "accessory" | "tab" | "children">) {
  const { t } = useInterfaceTranslation();
  const { look, word, yours, pace, failed, gate, mergeDue, run, took, doing, wait, human, reason, steps, waits, branch, result, marks } = facts;
  return (
    <MissionGraphCard
      node={node} look={look} word={word} yours={yours} pace={pace} failed={failed}
      mark={waits ? <WaitStateMark state={waits.state} label={word} /> : undefined}
      title={(
        <span className={cn("min-w-0 flex-1 truncate text-body font-semibold", waits ? "text-subtle-foreground" : (look === "external" || look === "cancelled" || look === "waiting") && "text-muted-foreground", look === "dropped" && "text-muted-foreground line-through")} data-node-title="true">
          {node.title}
        </span>
      )}
      accessory={accessory}
      tab={tab}
      {...props}
    >
      {remote ? <span aria-hidden="true" className="absolute inset-y-xs left-0 w-xs rounded-r-xs bg-device-remote" data-node-remote="true" /> : null}
      {/* What the operator does on this node, right under its title (D-51): the gate's strip and a merge that is theirs now. */}
      <OperatorBand gate={gate} mergeDue={mergeDue} />
      {gateVia ? <span className="text-caption text-muted-foreground" data-node-gate-via="true">{gateVia}</span> : null}
      {/* Its worker: the agent's mark, the model and how long; a waiting node has no worker, its head's mark and its condition say what it waits for. */}
      {run?.agent || run?.model || took ? (
        <span className="flex min-w-0 items-center gap-xxs text-caption text-muted-foreground" data-node-run={run?.from ?? "none"}>
          {run?.agent ? <span className="flex shrink-0" aria-hidden="true" data-node-worker-mark="true"><AgentMark kind={run.agent} profile={run.profile ?? undefined} /></span> : null}
          {run?.model ? <span className="min-w-0 truncate text-subtle-foreground" data-node-model={run.from}>{run.model}</span> : null}
          {run?.mark ? <span className="shrink-0" data-run-planned="true">{run.mark}</span> : null}
          {took ? <span className="shrink-0 whitespace-nowrap" data-node-took={took.state}>{run?.model || run?.agent ? "· " : ""}{took.text}</span> : null}
        </span>
      ) : null}
      {/* A worker resting or asleep says on what in grey; one stopped with nothing to wait on, or with no worker, says why in the stopped colour, cut when it runs long (operator decisions 2026-11-11, 2026-11-13). */}
      {doing ? (
        <span className={cn("min-w-0 truncate text-caption", doing.stopped ? "text-mission-stopped" : "text-muted-foreground")} title={doing.full} data-node-work={doing.state}>
          {doing.text}
        </span>
      ) : null}
      {/* A node its Conductor set waiting says why in grey and keeps how long it still waits whole at the line's end (PRD letters-missions-simplify B21). */}
      {wait ? <NodeWaitLine wait={wait.wait} words={wait.words} /> : null}
      {human ? (
        <span className="flex min-w-0 items-center gap-xxs text-caption text-warning" title={human} data-node-human-turn="true">
          <KeyRoundIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
          <span className="min-w-0 truncate">{human}</span>
        </span>
      ) : null}
      {reason ? <span className="truncate text-caption text-muted-foreground" title={reason} data-node-reason="true">{reason}</span> : null}
      {steps ? (
        <span className="flex min-w-0 flex-col gap-xxs" data-node-steps={steps.source}>
          <ProgressCells tones={pacedSteps(steps.tones, pace)} fill={STEP_FILL} size="head" className="h-(--size-mission-step-h) flex-none" />
          {steps.now && node.status === "working" ? (
            <span className="min-w-0 truncate text-caption text-subtle-foreground" data-node-steps-now={pace === "stopped" ? "stopped" : "true"}>{t(pace === "stopped" ? "mission.steps.stoppedAt" : "mission.steps.now")} <span className="font-medium text-foreground">{steps.now}</span></span>
          ) : null}
          {steps.source === "plan" && node.status === "planned" ? (
            <span className="min-w-0 truncate text-caption text-muted-foreground" data-node-steps-waiting="true">{t("mission.steps.planned", { count: steps.tones.length })} · {steps.planned ?? t("mission.steps.notStarted")}</span>
          ) : null}
        </span>
      ) : null}
      {/* The bottom line, under a hairline (D-51): a waiting node's condition and foot; else the branch line for a change, the result line for a general node (D-52, D-54; PRD node-presets D-08), `⚠`, 내 차례 and `!` at the right end of its first row, taking only the width the line leaves there (D-56). With neither line, the marks alone stand at the right end; with nothing at all, there is no foot. */}
      {waits ? <WaitCardLines card={waits} /> : branch || result || marks ? (
        <span className={cn("min-w-0 border-t border-border pt-xs text-caption text-muted-foreground", branch ? "block" : "flex items-center justify-end gap-x-xs")} data-node-foot="true">
          {branch ? <BranchLineView line={branch} end={marks} /> : (
            <>
              {result ? <ResultLineView line={result} className="flex-1" /> : null}
              {marks}
            </>
          )}
        </span>
      ) : null}
    </MissionGraphCard>
  );
}

/** 내 차례 at the foot's end, with a long wait's words that give way first; the tag's own word never does (D-56). */
export function TurnTag({ tag, long }: { tag: string; long: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex items-center gap-x-xxs font-semibold text-mission-hold" data-node-gate-tag={tag}>
      <span className="shrink-0">{t("agents.mark.turn")}</span>
      {long ? <span className="min-w-0 shrink-[10] truncate font-normal text-muted-foreground" data-node-gate-long="true"> · {t("mission.gate.long")}</span> : null}
    </span>
  );
}

/** A card's gate in words for its accessible name: `볼 곳 · <what>`, then passed, the operator's turn and a long wait. */
export function gateWords(gate: Pick<MissionGate, "state" | "look">, long: boolean, t: TFunction<"translation">): string {
  return `${t("mission.gate.title")} · ${gate.look}${gate.state === "passed" ? ` · ${t("mission.gate.passed")}` : gate.state === "open" ? ` · ${t("agents.mark.turn")}` : ""}${long ? ` · ${t("mission.gate.long")}` : ""}`;
}

/**
 * A node's card and the agents checking it, one box to the map's layout: the
 * card centred, so edges meet its middle, and the satellites tethered to its
 * right side, an empty column as wide as them on its left.
 */
export function MissionNodeBox({ nodeKey, card, satellites }: { nodeKey: string; card: ReactNode; satellites: ReactNode }) {
  if (!satellites) return <div data-dependency-node={nodeKey} className="flex">{card}</div>;
  return (
    <div data-dependency-node={nodeKey} className="grid grid-cols-[var(--spacing-xl)_auto_var(--spacing-xl)] items-center">
      <span aria-hidden="true" />
      {card}
      {satellites}
    </div>
  );
}
