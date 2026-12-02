import type { Actions } from "../actions";
import { agentMarkOf } from "../agentLogos";
import { useInterfaceTranslation } from "../i18n/client";
import { useMissionDeviceName, useRunWords } from "../missionParts";
import { checkerState, checkerWords } from "../missions";
import type { Mission, MissionChecker, MissionCriterion } from "../snapshot";
import { CheckerPopover } from "./mission-checker";
import { SatelliteGroup, SatelliteMark } from "./mission-satellite-mark";

// The other agents checking a node, each a round mark tethered to its card's
// right side (PRD mission-tool D-05, B17): the checker's agent mark inside a
// ring whose colour is where its check is (reviewing or verifying in the
// review colour, passed green with a small check, failed red with a small
// x, not started dashed). Several stack top down. Hovering one, and its
// accessible name, say the agent, the model and effort its pane was launched
// with (or the plan's, marked planned) and its state; pressing one opens its
// popover: the answer, the reason the agent gave the operator, and the ways to
// its terminal, its record and the node's panel.

export type SatelliteLine = { kind: "review" | "verify"; checker: MissionChecker };

/** A node's checkers in order, each with the kind of line it checks. */
export function satelliteLines(criteria: MissionCriterion[]): SatelliteLine[] {
  return criteria.flatMap((line) => (line.kind === "review" || line.kind === "verify" ? (line.checkers ?? []).map((checker) => ({ kind: line.kind as "review" | "verify", checker })) : []));
}

/** The desktop map's satellites: each mark opens its checker's popover. */
export function Satellites({ mission, lines, dimmed, onSelect, actions }: { mission: Mission; lines: SatelliteLine[]; dimmed: boolean; onSelect: () => void; actions: Actions }) {
  return (
    <SatelliteGroup count={lines.length} dimmed={dimmed}>
      {lines.map((line, index) => <Satellite key={index} mission={mission} line={line} onSelect={onSelect} actions={actions} />)}
    </SatelliteGroup>
  );
}

function Satellite({ mission, line, onSelect, actions }: { mission: Mission; line: SatelliteLine; onSelect: () => void; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const { checker, kind } = line;
  const state = checkerState(checker.state, !!checker.agent_id);
  const run = useRunWords(mission, checker.pane_id, checker.machine, checker.worker, checker.worker.agent);
  const status = checkerWords(kind, state, t);
  const device = useMissionDeviceName(checker.machine);
  const label = [agentMarkOf(checker.worker.agent)?.label ?? checker.worker.agent, run?.text, device, status].filter(Boolean).join(" · ");
  // The hover names the role under the agent and its state; a reader of the name hears the same name as its description.
  const role = t(`mission.role.${kind}`);
  return (
    <CheckerPopover mission={mission} kind={kind} checker={checker} actions={actions} hint={`${label}\n${role}`} onNode={onSelect}>
      <SatelliteMark agent={checker.worker.agent} state={state} profile={run?.profile} label={label} role={role} />
    </CheckerPopover>
  );
}
