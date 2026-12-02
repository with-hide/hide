import type { TFunction } from "i18next";
import { useMemo, useState } from "react";
import { agentProductName } from "../agentAdapters";
import { agentMarkOf } from "../agentLogos";
import { useMinuteClock } from "../components/elapsed";
import { useWaitWords } from "../components/mission-hold";
import { MissionGraphReport } from "../components/mission-graph-card";
import { gateWords, MissionNodeBox, MissionNodeCard, TurnTag, type NodeCardFacts, type NodeCardRun } from "../components/mission-node-card";
import { SatelliteGroup, SatelliteMark } from "../components/mission-satellites";
import { TooltipProvider } from "../components/ui/tooltip";
import { useInterfaceTranslation } from "../i18n/translator";
import { MissionGraph } from "../MissionGraph";
import { MissionMapCanvas } from "../MissionMapCanvas";
import { branchLine, branchLineWords, resultLine, resultLineWords, waitCard, waitCardWords } from "../missionLine";
import { useNodeTimes } from "../missionParts";
import { checkerState, checkerWords, failedVerdict, gateWaitedLong, holdReason } from "../missions";
import type { MissionMapFlow } from "../snapshot";
import { openDetail } from "./connection";
import { phoneLineNode, stepState, workerOf } from "./missionModel";
import type { PhoneChecker, PhoneMission, PhoneMissionNode } from "./protocol";
import { agentOf, usePhone } from "./store";

/** Only the PRs actually sent to the phone, with no invented desktop metadata. */
function graphNode(node: PhoneMissionNode) {
  return { ...node, prs: node.pr === null ? [] : [{ number: node.pr }] };
}

export function PhoneMissionMap({ mission }: { mission: PhoneMission }) {
  const { t } = useInterfaceTranslation();
  const [flow, setFlow] = useState<MissionMapFlow>("down");
  const nodes = useMemo(() => mission.nodes.map(graphNode), [mission.nodes]);
  const graph = useMemo(() => ({ status: mission.status, nodes }), [mission.status, nodes]);
  const focus = nodes.filter((node) => node.status === "working" || node.merge?.state === "due" || holdReason(mission, node, workerOf) !== null).map((node) => node.key);
  const note = t(mission.status === "done" ? "mission.report.done" : mission.status === "cancelled" ? "mission.cancelled" : "mission.report.waiting");
  const omitted = mission.nodes_omitted ?? 0;
  return (
    <TooltipProvider><section className="pt-lg" data-phone-mission-steps="true">
      <h2 className="pb-xs text-body text-muted-foreground">{t("mobile.mission.steps")}</h2>
      {omitted > 0 ? (
        <p className="text-body text-muted-foreground" data-phone-mission-steps-omitted={omitted}>{t("mobile.mission.stepsOmitted", { count: omitted })}</p>
      ) : nodes.length === 0 ? (
        <p className="text-body text-muted-foreground" data-phone-mission-empty="true">{t(mission.status === "done" ? "mission.report.done" : mission.status === "cancelled" ? "mission.cancelled" : "mission.planning")}</p>
      ) : (
        <div className="flex h-[50svh] min-w-0 flex-col" data-phone-mission-map="true">
          <MissionMapCanvas wide page={null} flow={flow} onFlow={setFlow} touch focusNodes={focus}>
            <MissionGraph
              mission={graph} flow={flow} selected={null} onSelect={() => {}}
              drawNode={(node) => <PhoneNode mission={mission} node={node} />}
              report={(dimmed) => <MissionGraphReport status={mission.status} note={note} look={mission.status === "done" ? "done" : mission.status === "cancelled" ? "cancelled" : "waiting"} dimmed={dimmed} />}
            />
          </MissionMapCanvas>
        </div>
      )}
    </section></TooltipProvider>
  );
}

/**
 * A step's card on the phone: the desktop's card (`MissionNodeCard`, PRD
 * mission-destination D-51-D-55, B59) read from what the phone's frame
 * carries, its checkers beside it. What differs is the phone's alone: a tap
 * opens the worker's conversation and a satellite's tap its checker's, while
 * the phone lists that row (no popover, D-38); what the desktop says on hover
 * is in the card's name; a passed gate says how it was passed under its band;
 * and with no model known the worker row names the agent, as from a Mac
 * before the model was sent.
 */
function PhoneNode({ mission, node }: { mission: PhoneMission; node: PhoneMissionNode }) {
  const { t } = useInterfaceTranslation();
  // Where it stands, by the one rule the step list reads too (`stepState`); a start gate once passed is the desktop panel's alone (PRD node-presets D-09).
  const { look, pace, gate, attention, turn, mergeDue, stopped, asleep, why: detail, word } = stepState(mission, node, t);
  const minute = useMinuteClock();
  const long = gateWaitedLong(gate, minute);
  const agent = usePhone((s) => node.agent && agentOf(s.groups, node.agent) ? node.agent : null);
  const line = useMemo(() => phoneLineNode(node, mission.nodes), [node, mission.nodes]);
  const branch = useMemo(() => branchLine(line, mission.destination ?? null), [line, mission.destination]);
  // A waiting step says what it waits for and how that stands, as the desktop's card does (option A, operator decision on with-hide/hide pull request 2848; PRD core-wait B22); a step a Mac before waits sent with nothing it watches has none.
  const waits = useMemo(() => waitCard(line, look, minute), [line, look, minute]);
  const result = branch || waits || line.kind === "wait" ? null : resultLine(line);
  const waitLine = useWaitWords(node.wait);
  // The time as the desktop's card counts it (`nodeTook`); a stopped step's time since it stopped stays on the Mac (operator decision 2026-11-13).
  const times = useNodeTimes(mission, node, mission.closed_at_unix_ms ?? minute);
  const took = node.kind === "wait" || stopped ? null : times?.took ? { text: t(times.running ? "mission.elapsed.running" : "mission.elapsed.total", { elapsed: times.took }), state: times.running ? "running" as const : "total" as const } : null;
  const run = phoneRun(node, t);
  const bar = node.step_bar ?? null;
  const done = bar ? bar.tones.filter((tone) => tone === "done").length : 0;
  // `내 차례` stands at the right end of the line's first row as the desktop's marks do (D-56).
  const marks = turn ? <span className="flex min-w-0 items-center justify-end gap-x-xs overflow-hidden" data-node-foot-end="true"><TurnTag tag={gate?.state ?? "turn"} long={long} /></span> : null;
  const facts: NodeCardFacts = {
    look, word, yours: mergeDue || turn, pace, failed: failedVerdict(node), gate, mergeDue, run, took,
    doing: stopped ? { text: stopped, state: node.work?.state ?? "stopped", stopped: true } : asleep ? { text: asleep, state: "asleep", stopped: false } : null,
    wait: node.wait && waitLine ? { wait: node.wait, words: waitLine } : null,
    human: null,
    // A waiting step's foot says how its wait failed and whose turn that is, so the reason is not said twice.
    reason: detail && !waits ? detail : null,
    steps: bar ? { source: bar.source, tones: bar.tones, now: bar.now ?? null, planned: null } : null,
    waits, branch, result, marks,
  };
  const checkers = node.checkers ?? [];
  const card = (
    <MissionNodeCard
      node={node} facts={facts}
      gateVia={gate?.state === "passed" && gate.via ? `${t(`mission.gate.via.${gate.via}`)}${gate.said ? ` · “${gate.said}”` : ""}` : null}
      aria-label={[
        node.title, word, run ? [run.model, run.mark].filter(Boolean).join(" ") : null, took?.text ?? null,
        bar ? (bar.source === "worker" ? t("plan.chip", { progress: `${done}/${bar.tones.length}` }) : t("mission.steps.planned", { count: bar.tones.length })) : null,
        bar?.now && node.status === "working" ? `${t(pace === "stopped" ? "mission.steps.stoppedAt" : "mission.steps.now")} ${bar.now}` : null,
        asleep, detail, waitLine?.full ?? null,
        // The lines are drawn for the eye, so their words and states are said here (B28).
        branch ? `${t("mission.foot.where")}: ${branchLineWords(branch, t)}` : null,
        waits ? waitCardWords(waits, t) : null,
        result ? resultLineWords(result, t) : null,
        gate ? gateWords(gate, long, t) : null,
        mergeDue && !branch?.person ? t("mission.merge.turn") : null,
      ].filter(Boolean).join(" · ")}
      aria-disabled={!agent} onClick={agent ? () => openDetail(agent) : undefined}
      data-node-attention={attention?.to}
    />
  );
  return (
    <MissionNodeBox
      nodeKey={node.key}
      card={card}
      satellites={checkers.length > 0 ? (
        <SatelliteGroup count={checkers.length} dimmed={false}>
          {checkers.map((checker, index) => <PhoneSatellite key={index} checker={checker} />)}
        </SatelliteGroup>
      ) : null}
    />
  );
}

/**
 * The worker row's run as the desktop's card names it (`useNodeRun`): the
 * proven launch's model, the CLI's default when the launch named none, else
 * the plan's marked planned while the step is not finished. With no model
 * known, the agent's name stands in its place, as the phone drew it before
 * the Mac sent the model.
 */
function phoneRun(node: PhoneMissionNode, t: TFunction<"translation">): NodeCardRun | null {
  if (node.launched) return { agent: node.launched.agent, model: node.launched.model ?? t("conductor.defaultModel"), mark: null, from: "launch" };
  if (!node.worker_agent) return null;
  const planned = node.status !== "done" && node.status !== "dropped" && node.worker_model != null;
  return { agent: node.worker_agent, model: (planned ? node.worker_model : null) ?? agentProductName(node.worker_agent), mark: planned ? t("mission.plannedMark") : null, from: "plan" };
}

/** A checker beside the card: its tap opens its conversation while the phone lists its row, as the card's tap opens the worker's. */
function PhoneSatellite({ checker }: { checker: PhoneChecker }) {
  const { t } = useInterfaceTranslation();
  const row = usePhone((s) => checker.row && agentOf(s.groups, checker.row) ? checker.row : null);
  const state = checkerState(checker.state, checker.bound === true);
  const label = [agentMarkOf(checker.agent)?.label ?? checker.agent, checkerWords(checker.kind, state, t)].join(" · ");
  return (
    <SatelliteMark
      agent={checker.agent} state={state} label={label} role={t(`mission.role.${checker.kind}`)}
      aria-disabled={!row} onClick={row ? () => openDetail(row) : undefined}
    />
  );
}
