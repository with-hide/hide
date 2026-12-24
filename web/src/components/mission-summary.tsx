import { useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { planNowLine } from "../plans";
import type { TFunction } from "i18next";
import { attentionReasonText, cardLine, escalationWhy, holdReason, missionOpen, missionPulls, missionResultCounts, nodeHalted, nodePace, nodeRepo, nodeSteps, pullKey, pullRefs, skipWords, stageWord, summaryGroups, type HoldReason, type MissionPulls } from "../missions";
import { useWorkerEscalation } from "../missionWorkers";
import type { Mission, MissionAttentionTo, MissionNode, MissionSkip } from "../snapshot";
import { formatElapsed, useElapsed } from "./elapsed";
import { MissionPrMark } from "./mission-pr";
import { repoName } from "../missionRepos";
import { Button } from "./ui/button";

// The map's right column while no node is picked (PRD mission-tool D-13,
// B19; PRD mission-node-simple B5): an open mission's nodes in progress
// (each with its line, a node waiting on the Conductor saying so first) and
// done, each counted, leaving what waits on the operator to 내 차례 alone; its pull requests and the workers at
// work of the most allowed; a closed one's time and date, its result pull
// requests, and the workers and checkers it took; open or closed, the lines
// its Conductor skipped on its own (`Conductor가 정한 것`). Every value is the
// record's; a row with nothing in it is not drawn. A node named here picks it
// on the map.

export function MissionSummary({ mission, onSelect }: { mission: Mission; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const rows = missionOpen(mission) ? <OpenRows mission={mission} onSelect={onSelect} /> : <ClosedRows mission={mission} />;
  return (
    <section aria-label={t("mission.summary")} className="flex min-w-0 flex-col px-md py-sm" data-mission-side="summary">
      <dl className="flex min-w-0 flex-col gap-md text-body">
        {rows}
        <DecidedRow key={mission.id} mission={mission} onSelect={onSelect} />
      </dl>
    </section>
  );
}

/**
 * `Conductor가 정한 것 N`: the lines the Conductor skipped on its own, with
 * no decision of the operator's, oldest first (the principle of 2026-11-11,
 * hide-private docs/missions.md), each the node, `<line> 넘김`, why, who and
 * how long ago. For reading after the fact: nothing here asks anything.
 */
function DecidedRow({ mission, onSelect }: { mission: Mission; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const skips = mission.skipped_alone ?? [];
  if (skips.length === 0) return null;
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-mission-summary-row="decided">
      <dt className="flex items-center justify-between gap-sm text-caption text-muted-foreground">
        <span>{t("mission.decided", { count: skips.length })}</span>
        <Button variant="text" size="inline" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? t("missionScreen.fewer") : t("mobile.mission.unfold")}
        </Button>
      </dt>
      {open ? <dd className="flex min-w-0 flex-col gap-xxs">
        {skips.map((skip) => <SkipLine key={`${skip.node}:${skip.line}`} mission={mission} skip={skip} onSelect={onSelect} />)}
      </dd> : null}
    </div>
  );
}

function SkipLine({ mission, skip, onSelect }: { mission: Mission; skip: MissionSkip; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const ago = useElapsed(skip.at_unix_ms);
  const node = mission.nodes.find((one) => one.key === skip.node) ?? null;
  const what = `${skipWords(skip, t)} · ${skip.reason}`;
  return (
    <span className="flex min-w-0 flex-col" data-mission-skip={`${skip.node}:${skip.line}`}>
      {node ? <NodeName node={node} onSelect={onSelect} /> : <span className="truncate">{skip.title}</span>}
      <span className="truncate text-caption text-muted-foreground" title={what}>{what}</span>
      <span className="truncate text-caption text-subtle-foreground">{[skip.by, ago].filter(Boolean).join(" · ")}</span>
    </span>
  );
}

/** One row of a work page's side column: a dim name over its values (a plan's map draws the same rows). */
export function SummaryRow({ name, field, children }: { name: string; field: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-mission-summary-row={field}>
      <dt className="text-caption text-muted-foreground">{name}</dt>
      <dd className="flex min-w-0 flex-col gap-xxs">{children}</dd>
    </div>
  );
}

/** The step of its plan a worker is at, or where a stopped one stopped, as its card says it (`StepNow`). */
function nowLine(mission: Mission, node: MissionNode, t: TFunction<"translation">): string | null {
  if (!node.plan) return null;
  const now = nodePace(mission, node) === "stopped" ? nodeSteps(node)?.now : null;
  return now ? `${t("mission.steps.stoppedAt")} ${now}` : planNowLine(node.plan, t);
}

function OpenRows({ mission, onSelect }: { mission: Mission; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const escalationOf = useWorkerEscalation();
  const { attention, working, done } = summaryGroups(mission, escalationOf);
  const pulls = missionPulls(mission);
  // What waits on the operator stands in 내 차례 above the map and nowhere else here; what waits on the Conductor is work in progress, said in its line.
  const held = attention.flatMap((node) => {
    const reason = holdReason(mission, node, escalationOf);
    const words = reason ? holdWords(reason, t, pullRefs(mission.nodes)) : null;
    return words?.to === "operator" ? [] : [{ node, words }];
  });
  const going = [...held, ...working.map((node) => ({ node, words: null }))];
  // Under the operator's stop a step counts as stopped once its worker rests, until it goes on; one still at work stays in progress.
  const rests = (node: MissionNode) => nodeHalted(mission, node);
  // The core counts a stopped mission's workers as they stand registered; under the stop only the ones not at rest work.
  const moving = mission.halt ? mission.halt.moving.filter((agent) => !agent.conductor).length : null;
  const resting = moving === 0;
  const groups = [
    { field: "working", name: "mission.summary.working", rows: going.filter(({ node }) => !rests(node)) },
    { field: "stopped", name: "mission.halt.summary", rows: going.filter(({ node }) => rests(node)) },
  ] as const;
  return (
    <>
      {groups.map(({ field, name, rows }) => rows.length > 0 ? (
        <SummaryRow key={field} name={t(name, { count: rows.length })} field={field}>
          {rows.map(({ node, words }) => {
            const line = words ? `${words.who} · ${words.why}` : (cardLine(mission, node, nowLine(mission, node, t), t)?.text ?? t(stageWord(node)));
            return (
              <span key={node.key} className="flex min-w-0 flex-col">
                <NodeName node={node} onSelect={onSelect} />
                <span className="truncate text-caption text-muted-foreground" title={line} data-mission-summary-line={node.key} data-mission-summary-attention={words?.to}>{line}</span>
              </span>
            );
          })}
        </SummaryRow>
      ) : null)}
      {done.length > 0 ? (
        <SummaryRow name={t("mission.summary.done", { count: done.length })} field="done">
          <span className="flex min-w-0 flex-wrap gap-x-sm gap-y-xxs">
            {done.map((node) => <NodeName key={node.key} node={node} onSelect={onSelect} />)}
          </span>
        </SummaryRow>
      ) : null}
      {pulls.length > 0 ? <SummaryRow name={t("mission.field.pr")} field="pr"><Pulls mission={mission} nodes={pulls} /></SummaryRow> : null}
      <SummaryRow name={t("mission.summary.workers")} field="workers">
        <span className="tabular-nums">{resting ? t("mission.halt.allResting") : t("mission.summary.running", { running: String(moving ?? mission.running), cap: String(mission.cap) })}</span>
      </SummaryRow>
    </>
  );
}

/**
 * Who a held node waits on and why, as `내 차례` words it: a raised node's
 * own reason, a raised worker's line or cause, and the decision; the last
 * two are the operator's turn.
 */
function holdWords(reason: HoldReason, t: TFunction<"translation">, pulls: MissionPulls): { to: MissionAttentionTo; who: string; why: string } {
  switch (reason.kind) {
    case "attention":
      return { to: reason.attention.to, who: t(`mission.attention.to.${reason.attention.to}`), why: attentionReasonText(reason.attention.reason, reason.attention.pr, t, 0, pulls, reason.attention.repo ?? "") };
    case "worker":
      return { to: "operator", who: t("mission.attention.to.operator"), why: escalationWhy(reason.escalation, t) };
    case "decision":
      return { to: "operator", who: t("mission.attention.to.operator"), why: t("missionScreen.pill.decision") };
  }
}

function ClosedRows({ mission }: { mission: Mission }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const pulls = missionPulls(mission);
  const agents = missionResultCounts(mission).agents;
  const start = mission.started_at_unix_ms;
  const end = mission.closed_at_unix_ms;
  const took = start != null && end != null ? [formatElapsed(language, end - start), formatDateTime(language, end, { month: "2-digit", day: "2-digit" })].join(" · ") : null;
  return (
    <>
      {took ? <SummaryRow name={t("mission.summary.took")} field="took"><span className="tabular-nums">{took}</span></SummaryRow> : null}
      {pulls.length > 0 ? <SummaryRow name={t("mission.panel.result")} field="result"><Pulls mission={mission} nodes={pulls} /></SummaryRow> : null}
      {agents ? (
        <SummaryRow name={t("mission.summary.workers")} field="agents">
          <span className="tabular-nums">{agents.checkers > 0 ? t("mission.summary.agents", { workers: String(agents.workers), checkers: String(agents.checkers) }) : String(agents.workers)}</span>
        </SummaryRow>
      ) : null}
    </>
  );
}

function NodeName({ node, onSelect }: { node: MissionNode; onSelect: (key: string) => void }) {
  return (
    <Button variant="text-link" size="inline" onClick={() => onSelect(node.key)} title={node.title} className="block min-w-0 shrink truncate text-left text-inherit" data-mission-summary-node={node.key}>
      {node.title}
    </Button>
  );
}

function Pulls({ mission, nodes }: { mission: Mission; nodes: ReturnType<typeof missionPulls> }) {
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs">
      {nodes.map(({ node, pr }) => <MissionPrMark key={pullKey(pr.repo ?? nodeRepo(node), pr.number)} number={pr.number} reference={pr.reference} state={pr.state} repo={repoName(mission, pr.repo ?? nodeRepo(node))} stale={mission.github_stale} title={node.title} data-mission-summary-pr={pr.number} />)}
    </span>
  );
}
