import { useMemo } from "react";
import type { TFunction } from "i18next";
import { agentProductName } from "../agentAdapters";
import { agentMarkOf } from "../agentLogos";
import { useMinuteClock } from "../components/elapsed";
import { useWaitWords } from "../components/mission-hold";
import { issueName } from "../components/mission-issues";
import { footWords, gateWords, MissionNodeBox, MissionNodeCard, nodeTimeWords, useNodeTimes, type SmallCardFacts } from "../components/mission-node-card";
import { useInterfaceTranslation } from "../i18n/translator";
import { MissionGraph } from "../MissionGraph";
import { MissionMapCanvas } from "../MissionMapCanvas";
import { resultLine, waitCard } from "../missionLine";
import { checkerState, checkerWords, failedVerdict, gateWaitedLong } from "../missions";
import { openDetail } from "./connection";
import { stepState, usePhoneBranchLine } from "./missionModel";
import type { PhoneMission, PhoneMissionNode } from "./protocol";
import { agentOf, usePhone } from "./store";

/** Only the PRs actually sent to the phone, with no invented desktop metadata. */
function graphNode(node: PhoneMissionNode) {
  return { ...node, prs: node.pr === null ? [] : [{ number: node.pr }] };
}

/** The mission's steps as the desktop's graph in small cards: all of the page under its head, from its top (mission-184 M1). */
export function PhoneMissionMap({ mission }: { mission: PhoneMission }) {
  const nodes = useMemo(() => mission.nodes.map(graphNode), [mission.nodes]);
  const graph = useMemo(() => ({ status: mission.status, nodes }), [mission.status, nodes]);
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-phone-mission-map="true">
      <MissionMapCanvas size="phone">
        <MissionGraph mission={graph} size="phone" flow="down" selected={null} onSelect={() => {}} drawNode={(node) => <PhoneNode mission={mission} node={node} />} />
      </MissionMapCanvas>
    </div>
  );
}

/**
 * A step's card on the phone: the desktop's card at `size="phone"`, read from what the phone's frame carries. It draws the title, the
 * state that asks for a look and the worker's mark with the pull request; everything else the frame carries, its checkers included, is
 * in the card's name and on its row of the step list. A tap opens the worker's conversation while the phone lists that row.
 */
function PhoneNode({ mission, node }: { mission: PhoneMission; node: PhoneMissionNode }) {
  const { t } = useInterfaceTranslation();
  // Where it stands, by the one rule the step list reads too (`stepState`).
  const { look, pace, gate, attention, turn, mergeDue, stopped, asleep, why: detail, word } = stepState(mission, node, t);
  const minute = useMinuteClock();
  const agent = usePhone((s) => node.agent && agentOf(s.groups, node.agent, s.folded) ? node.agent : null);
  const { line, branch, repo } = usePhoneBranchLine(mission, node);
  const waits = useMemo(() => waitCard(line, look, minute, repo), [line, look, minute, repo]);
  const result = branch || waits || line.kind === "wait" ? null : resultLine(line);
  const waitLine = useWaitWords(node.wait);
  // A stopped step's time since it stopped stays on the Mac (operator decision 2026-11-13).
  const times = useNodeTimes(mission, node, mission.closed_at_unix_ms ?? minute);
  const took = stopped ? null : nodeTimeWords(node, times, t);
  const run = phoneRun(node, t);
  const bar = node.step_bar ?? null;
  const done = bar ? bar.tones.filter((tone) => tone === "done").length : 0;
  const checkers = (node.checkers ?? []).map((checker) => ({ checker, state: checkerState(checker.state, checker.bound === true) }));
  const checking = checkers.find(({ state }) => state === "running");
  const facts: SmallCardFacts = {
    look, word, yours: mergeDue || turn, pace, failed: failedVerdict(node), mergeDue, waits, branch, agent: run?.agent ?? null,
    doing: stopped ? { text: stopped, state: node.work?.state ?? "stopped", stopped: true }
      : asleep ? { text: asleep, state: "asleep", stopped: false }
        : look === "working" && checking ? { text: checkerWords(checking.checker.kind, checking.state, t), state: "checking", stopped: false } : null,
  };
  return (
    <MissionNodeBox
      nodeKey={node.key}
      satellites={null}
      card={(
        <MissionNodeCard
          size="phone" node={node} facts={facts}
          aria-label={[
            node.title, word, node.issues?.length ? `${t("mission.issues")} ${node.issues.map(issueName).join(" ")}` : null, run?.words ?? null, took?.text ?? null,
            bar ? (bar.source === "worker" ? t("plan.chip", { progress: `${done}/${bar.tones.length}` }) : t("mission.steps.planned", { count: bar.tones.length })) : null,
            bar?.now && node.status === "working" ? `${t(pace === "stopped" ? "mission.steps.stoppedAt" : "mission.steps.now")} ${bar.now}` : null,
            asleep, detail, waitLine?.full ?? null,
            ...footWords({ branch, waits, result }, t),
            gate ? gateWords(gate, gateWaitedLong(gate, minute), t) : null,
            gate?.state === "passed" && gate.via ? `${t(`mission.gate.via.${gate.via}`)}${gate.said ? ` · “${gate.said}”` : ""}` : null,
            mergeDue && !branch?.person ? t("mission.merge.turn") : null,
            ...checkers.map(({ checker, state }) => [t(`mission.role.${checker.kind}`), agentMarkOf(checker.agent)?.label ?? checker.agent, checkerWords(checker.kind, state, t)].join(" ")),
          ].filter(Boolean).join(" · ")}
          aria-disabled={!agent} onClick={agent ? () => openDetail(agent) : undefined}
          data-node-attention={attention?.to}
        />
      )}
    />
  );
}

/** Who works the step, as the Mac decided it by the desktop's rule (`PhoneNode::run`): the agent whose mark the card wears, and the words its name says. A Mac before the run sends the worker's agent alone. */
function phoneRun(node: PhoneMissionNode, t: TFunction<"translation">): { agent: string | null; words: string } | null {
  const run = node.run;
  if (run === undefined) return node.worker_agent ? { agent: node.worker_agent, words: agentProductName(node.worker_agent) } : null;
  if (run === null) return null;
  return { agent: run.agent, words: run.from === "launch" ? (run.model ?? t("desk.bar.default")) : [run.model, t("mission.plannedMark")].filter(Boolean).join(" ") };
}
