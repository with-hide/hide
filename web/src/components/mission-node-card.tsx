import { StatusMark } from "./status-mark";
import type { TFunction } from "i18next";
import { CheckIcon, UserRoundIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { AgentMark } from "../AgentMark";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { branchLineWords, linePrLabel, resultLineWords, waitCardWords, type BranchLine, type ResultLine, type WaitCard } from "../missionLine";
import { nodeTook, pacedSteps, type NodeLook, type NodePace, type StepTone } from "../missions";
import type { Mission, MissionGate, MissionIssue, MissionNode, MissionNodeWait } from "../snapshot";
import { formatElapsed } from "./elapsed";
import { OperatorBand } from "./mission-gate";
import { MissionGraphCard } from "./mission-graph-card";
import { NodeIssueLine } from "./mission-issues";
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
 * is already worded, and a row with nothing to hold is not drawn. The phone's
 * small card draws `SmallCardFacts` of them.
 */
export type NodeCardFacts = {
  look: NodeLook;
  word: string;
  /** The card waits on the operator: 내 차례's thick border and ring. */
  yours: boolean;
  /** The issues the node works on, as their hosts named them (issue 3466): one quiet line under the title. */
  issues: readonly MissionIssue[];
  pace: NodePace | null;
  failed: boolean;
  gate: Pick<MissionGate, "state" | "look" | "pin"> | null;
  mergeDue: boolean;
  run: NodeCardRun | null;
  /** `n분째` while it runs, `n 걸림` once it ended, `멈춘 지 n분` while stopped. */
  took: { text: string; state: "running" | "total" | "stopped" } | null;
  /** What its worker does when that is not work: resting on something or asleep, else stopped in the stopped colour. */
  doing: { text: string; full?: string; state: string; stopped: boolean } | null;
  wait: { wait: MissionNodeWait; words: WaitWords } | null;
  /** A worker's person's turn: a key and what and where. */
  human: string | null;
  steps: NodeCardSteps | null;
  /** The bottom line: a waiting node's condition, else the branch line, else the result line, with the marks at its first row's end. */
  waits: WaitCard | null;
  branch: BranchLine | null;
  result: ResultLine | null;
  marks: ReactNode;
};

/** What the phone's small card draws: the title, who works it, its pull request and the one state that asks for a look. The rest is in its accessible name and in the step list. */
export type SmallCardFacts = Pick<NodeCardFacts, "look" | "word" | "yours" | "pace" | "failed" | "mergeDue" | "doing" | "waits" | "branch"> & { agent: string | null };

/**
 * A node on a mission's map, the same card on the desktop and the phone (PRD
 * mission-node-simple D-07, B1-B3; PRD mission-destination D-51-D-55,
 * B54-B60), its rows apart by one spacing token: its title, after a waiting
 * node's mark, on one line that ends in an ellipsis before anything else does;
 * the issues it works on in grey (issue 3466); the
 * band of what the operator does, its gate's `볼 것` and a merge that is
 * theirs now; its worker's agent mark, model and how long it has taken; why
 * its worker does not work, the wait its Conductor set, a person's turn or
 * why it waits on someone; a bar of one cell per step of how its work goes
 * (done, being worked, or only planned) with the step being worked under it,
 * or `계획 n단계 · 시작 전` before a worker starts; and under a hairline its
 * bottom line: for a node that changes code where its branch goes, for one
 * that does not its result, its marks at the end of its first row. A line
 * with nothing to hold is not drawn. On the phone (`size="phone"`) the same
 * card shows less (`SmallCardRows`, mission-184 M1): its title on two lines, the
 * state that asks for a look, and its worker's mark with its pull request. What a press does, the hover, a remote
 * device's tab and Hide's own mark are the map's (`MissionMap`, `PhoneMissionMap`).
 */
export function MissionNodeCard({ node, accessory, tab, remote = false, ...card }: {
  node: Pick<MissionNode, "key" | "title" | "kind" | "status" | "blocked">;
  accessory?: ReactNode;
  tab?: ReactNode;
  /** The worker runs on another device: a stripe down the card's left edge. */
  remote?: boolean;
} & ({ size?: undefined; facts: NodeCardFacts } | { size: "phone"; facts: SmallCardFacts }) & Omit<ComponentProps<typeof MissionGraphCard>, "size" | "node" | "look" | "yours" | "pace" | "failed" | "mark" | "title" | "accessory" | "tab" | "children">) {
  const { size, facts, ...props } = card;
  const { look, word, yours, pace, failed, waits } = facts;
  return (
    <MissionGraphCard
      size={size} node={node} look={look} yours={yours} pace={pace} failed={failed}
      mark={waits ? <WaitStateMark state={waits.state} label={word} /> : undefined}
      title={(
        <span className={cn("min-w-0 flex-1 font-semibold", size === "phone" ? "line-clamp-2 text-micro break-keep" : "truncate text-body", waits ? "text-subtle-foreground" : (look === "external" || look === "cancelled" || look === "waiting") && "text-muted-foreground", look === "dropped" && "text-muted-foreground line-through")} data-node-title="true">
          {node.title}
        </span>
      )}
      accessory={accessory}
      tab={tab}
      {...props}
    >
      {remote ? <span aria-hidden="true" className="absolute inset-y-xs left-0 w-xs rounded-r-xs bg-device-remote" data-node-remote="true" /> : null}
      {card.size === "phone" ? <SmallCardRows facts={card.facts} /> : <CardRows node={node} facts={card.facts} />}
    </MissionGraphCard>
  );
}

/**
 * The small card's rows under its title: the one state that asks for a look, in its colour, and at the card's foot its worker's mark, its
 * pull request and `✓` once it is done, all in the smallest text, which the phone draws at 13.75 px. Work in progress, planned work and work left out are the card's border's to say, as on the desktop.
 */
function SmallCardRows({ facts: { look, word, yours, failed, mergeDue, doing, waits, branch, agent } }: { facts: SmallCardFacts }) {
  const { t } = useInterfaceTranslation();
  const fails = failed || waits?.state === "failed";
  const state = mergeDue ? { text: t("mission.merge.turn"), tone: "text-mission-hold" }
    : yours ? { text: t("agents.mark.turn"), tone: "text-mission-hold" }
      : fails ? { text: t("mission.checker.fail"), tone: "text-mission-failed" }
        : doing ? { text: doing.text, tone: doing.stopped ? "text-mission-stopped" : "text-muted-foreground" } : null;
  const done = look === "done" && !state;
  // On a mission that works in several repositories a number alone is two pull requests' (PRD mission-multi-repo D-18).
  const repo = branch?.pr ? branch.repo : null;
  return (
    <>
      {state ? <span className={cn("min-w-0 line-clamp-2 text-micro font-semibold break-keep", state.tone)} data-node-state="true">{state.text}</span> : null}
      {repo ? <span className="mt-auto min-w-0 truncate text-micro text-muted-foreground" data-line-repo="true">{repo}</span> : null}
      {agent || branch?.pr || done ? (
        <span className={cn("flex min-w-0 items-center gap-xs text-micro text-muted-foreground", !repo && "mt-auto")} data-node-foot="true">
          {agent ? <span className="flex shrink-0" aria-hidden="true" data-node-worker-mark="true"><AgentMark kind={agent} /></span> : null}
          {branch?.pr ? <span className="shrink-0" data-line-pr="true">{linePrLabel(branch.pr)}</span> : null}
          {done ? <CheckIcon aria-label={word} className="ml-auto size-(--size-icon) shrink-0 text-mission-done" data-node-done="true" /> : null}
        </span>
      ) : null}
    </>
  );
}

function CardRows({ node, facts }: { node: Pick<MissionNode, "status">; facts: NodeCardFacts }) {
  const { t } = useInterfaceTranslation();
  const { pace, gate, mergeDue, issues, run, took, doing, wait, human, steps, waits, branch, result, marks } = facts;
  return (
    <>
      {/* The issues it works on, right under its title, apart from it (issue 3466). */}
      <NodeIssueLine issues={issues} />
      {/* What the operator does on this node, right under its title (D-51): the gate's strip and a merge that is theirs now. */}
      <OperatorBand gate={gate} mergeDue={mergeDue} />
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
          <StatusMark mark="turn" />
          <span className="min-w-0 truncate">{human}</span>
        </span>
      ) : null}
      {steps ? (
        <span className="flex min-w-0 flex-col gap-xxs" data-node-steps={steps.source}>
          <StepCells tones={steps.tones} pace={pace} pin={gate} className="flex-none" />
          {steps.now && node.status === "working" ? (
            <StepNow now={steps.now} pace={pace} className="min-w-0 truncate text-caption" data-node-steps-now={pace === "stopped" ? "stopped" : "true"} />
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
    </>
  );
}

/**
 * A node's steps as one bar of cells, on its card and in its hover, with its gate's 👤 pin between the cells where the core put
 * it (`MissionGate.pin`): in the hold colour, faint while ahead and full once it is the operator's turn, and a check in the done
 * colour once passed. The bar leaves room above and below for the pin.
 */
export function StepCells({ tones, pace, pin, className }: { tones: readonly StepTone[]; pace: NodePace | null; pin?: Pick<MissionGate, "state" | "pin"> | null; className?: string }) {
  const at = pin?.pin;
  const mark = pin && at != null ? {
    at,
    node: (
      <span className={cn("flex w-(--size-icon-sm) shrink-0 items-center justify-center self-center", PIN_TONE[pin.state])} data-step-pin={pin.state}>
        {pin.state === "passed" ? <CheckIcon className="size-(--size-icon-sm) shrink-0" /> : <UserRoundIcon className="size-(--size-icon-sm) shrink-0" />}
      </span>
    ),
  } : null;
  return <ProgressCells tones={pacedSteps(tones, pace)} fill={STEP_FILL} size="head" mark={mark} className={cn("h-(--size-mission-step-h)", mark && "my-xs", className)} />;
}

/** A gate pin's colour by where its gate stands. */
const PIN_TONE: Record<MissionGate["state"], string> = {
  ahead: "text-mission-hold/50",
  open: "text-mission-hold",
  passed: "text-mission-done",
};

/** The step being worked, or the one its worker stopped at. */
export function StepNow({ now, pace, className, ...props }: { now: string; pace: NodePace | null } & ComponentProps<"span">) {
  const { t } = useInterfaceTranslation();
  return <span {...props} className={cn("text-subtle-foreground", className)}>{t(pace === "stopped" ? "mission.steps.stoppedAt" : "mission.steps.now")} <span className="font-medium text-foreground">{now}</span></span>;
}

/** How long a node took (`nodeTook`, B28); nothing moves while its device does not answer (B35). */
export function useNodeTimes(mission: Pick<Mission, "stale">, node: Parameters<typeof nodeTook>[0], end: number) {
  const { i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const times = nodeTook(node, end);
  if (!times || (times.running && mission.stale)) return null;
  return { took: times.took > 0 ? formatElapsed(language, times.took) : null, running: times.running };
}

/** A node's time as its card says it (D-51, B58): `n분째` while it runs, `n 걸림` once it ended; a waiting node has no worker to time. */
export function nodeTimeWords(node: Pick<MissionNode, "kind">, times: ReturnType<typeof useNodeTimes>, t: TFunction<"translation">): NodeCardFacts["took"] {
  if (node.kind === "wait" || !times?.took) return null;
  return { text: t(times.running ? "mission.elapsed.running" : "mission.elapsed.total", { elapsed: times.took }), state: times.running ? "running" : "total" };
}

/** A card's bottom line in words for its accessible name: the lines are drawn for the eye (B28). */
export function footWords({ branch, waits, result }: Pick<NodeCardFacts, "branch" | "waits" | "result">, t: TFunction<"translation">): string[] {
  return [
    ...(branch ? [`${t("mission.foot.where")}: ${branchLineWords(branch, t)}`] : []),
    ...(waits ? [waitCardWords(waits, t)] : []),
    ...(result ? [resultLineWords(result, t)] : []),
  ];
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

/** A card's gate in words for its accessible name: `볼 곳 · <what>`, where its pin stands on the steps bar, then passed, the operator's turn and a long wait. */
export function gateWords(gate: Pick<MissionGate, "state" | "look" | "pin">, long: boolean, t: TFunction<"translation">): string {
  const place = gate.pin == null ? "" : ` · ${gate.pin === 0 ? t("mission.gate.pin.start") : t("mission.gate.pin.after", { count: gate.pin })}`;
  return `${t("mission.gate.title")} · ${gate.look}${place}${gate.state === "passed" ? ` · ${t("mission.gate.passed")}` : gate.state === "open" ? ` · ${t("agents.mark.turn")}` : ""}${long ? ` · ${t("mission.gate.long")}` : ""}`;
}

/**
 * A node's card and the agents checking it, one box to the map's layout: the
 * card centred, so edges meet its middle, and the satellites tethered to its
 * right side, an empty column as wide as them on its left.
 */
export function MissionNodeBox({ nodeKey, card, satellites, menu = null }: { nodeKey: string; card: ReactNode; satellites: ReactNode; menu?: ReactNode }) {
  if (!satellites) return <div data-dependency-node={nodeKey} className="flex">{card}{menu}</div>;
  return (
    <div data-dependency-node={nodeKey} className="grid grid-cols-[var(--spacing-xl)_auto_var(--spacing-xl)] items-center">
      <span aria-hidden="true" />
      {card}
      {satellites}
      {menu}
    </div>
  );
}
