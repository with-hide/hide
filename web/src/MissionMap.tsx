import { CogIcon, SquareTerminalIcon, TriangleAlertIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useOpenSession } from "./deskFront";
import type { Actions } from "./actions";
import { formatElapsed, useElapsed, useMinuteClock } from "./components/elapsed";
import { ConductorRow } from "./components/mission-conductor-row";
import { MapPage, MapSplit } from "./components/map-page";
import { MissionMore } from "./components/mission-more";
import { GatePlanList } from "./components/mission-gate";
import { DeviceChip } from "./components/device-chip";
import { EntryPointMenu } from "./components/entry-menu";
import { MissionNodeHover } from "./components/mission-node-hover";
import { MissionDestinationTag, MissionOptionsLine } from "./components/mission-options";
import { PullList, ResultTiles } from "./components/mission-results";
import { satelliteLines, Satellites } from "./components/mission-satellites";
import { MissionSummary } from "./components/mission-summary";
import { HeldMark, useDelayPill, useWaitWords } from "./components/mission-hold";
import { HEAD_FILL, PILL_TONE, ProgressCells, STATE_PILL_TONE, WorkPill } from "./components/mission-tone";
import { Button } from "./components/ui/button";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { MarkdownText } from "./MarkdownText";
import { markdownPlainText } from "./markdownPlain";
import { useMapPick } from "./mapPick";
import { MissionGraph } from "./MissionGraph";
import { MissionGraphReport } from "./components/mission-graph-card";
import { footWords, gateWords, MissionNodeBox, MissionNodeCard, nodeTimeWords, TurnTag, useNodeTimes, type NodeCardFacts } from "./components/mission-node-card";
import { issueName } from "./components/mission-issues";
import { MissionMapCanvas } from "./MissionMapCanvas";
import { MissionNodePanel } from "./MissionNodePanel";
import { HaltBox, HaltButton } from "./MissionHalt";
import { MissionTurn } from "./MissionTurn";
import { markWord, MissionNumber, useMissionDeviceName, useNodeRun } from "./missionParts";
import { branchLine, lineNode, resultLine, waitCard } from "./missionLine";
import { missionOptions } from "./missionOptions";
import { headDestinations, nodeRepoName, repoDestination, repoName, sameRepoNodes } from "./missionRepos";
import { DEFAULT_CONDUCTOR } from "./conductorSettings";
import { STATE_PILL } from "./missionList";
import { planCount } from "./plans";
import { humanTurnText } from "./humanTurn";
import { useWorkerEscalation } from "./missionWorkers";
import {
  attentionWords,
  cardGate,
  defectEdges,
  failedVerdict,
  gatesAhead,
  gateWaitedLong,
  openAttention,
  hideWords,
  missionHalted,
  missionHeadCells,
  missionCounts,
  missionEventsOf,
  missionOf,
  missionOpen,
  nodeWait,
  nodeLook,
  nodePace,
  nodeSteps,
  nodeWork,
  nodeWorkWords,
  plannedWait,
  pullRefs,
  stopCauseWords,
  stoppedSince,
  reportLine,
  stackWaiting,
  warningWords,
  nodeRepo,
  type NodeLook,
} from "./missions";
import { machineName } from "./screenMachine";
import type { Mission, MissionNode, MissionNodeWork } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { ToolMark } from "./components/tool-mark";
import { pullName } from "./codeHost";

// A mission's page as a card tab on a desk (PRD mission-map-git-criteria
// D-01-D-06, B24-B35; PRD mission-tool B12-B25): the head (state, time, a
// cell per node, `n / m`); a finished mission's results, its pull requests
// and its report's line; the Conductor row; what only the operator can do
// (내 차례, B25); the DAG; and beside it the summary, or the panel of the
// node the operator picked, beside the map when the page is wide and under
// it when narrow (B34). Picking a card keeps it and the cards one edge away
// lit and dims the rest (B30). Every value is the core's (`MissionView`, its
// events); this page words and draws it, and changes only a title a person
// gives the mission or a node (issue 3465).


/** A mission's map, a node picked on it opening only its summary beside it (operator decision 2026-12-09, thread #66). */
export function MissionMap({ missionId, actions }: { missionId: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const mission = useShellStore((s) => missionOf(s.rest, missionId));
  const failed = useShellStore((s) => s.rest?.missions?.failed ?? null);
  if (failed) return <MapState text={t("mission.unreadable")} tone="text-destructive" state="unreadable" />;
  if (!mission) return <MapState text={t("mission.gone")} state="gone" />;
  // Another mission is another page: it opens at 맞춤 with nothing picked.
  return <MissionBody key={mission.id} mission={mission} actions={actions} />;
}

function MapState({ text, tone, state }: { text: string; tone?: string; state: string }) {
  return <p className={cn("px-md py-md text-body text-muted-foreground", tone)} data-mission-state={state}>{text}</p>;
}

function MissionBody({ mission, actions }: { mission: Mission; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [root, rootRef] = useState<HTMLDivElement | null>(null);
  const [page, pageRef] = useState<HTMLDivElement | null>(null);
  const wide = useWide(root);
  const device = useShellStore((s) => (mission.stale ? machineName(s.rest?.navigator?.devices, mission.device_id, t) : null));
  const log = useShellStore((s) => missionEventsOf(s.rest, mission.id));
  // The map names each item's model as the start panel's list does (PRD agent-profiles-phase2 B12): those lists are read while a screen
  // reads them, so the map observes them while it is drawn, again after a reconnect drops hided's side of it.
  const live = useShellStore((s) => s.connection === "live");
  useEffect(() => (live ? actions.observeCatalog() : undefined), [actions, live]);
  // Settings › Mission keeps which way every mission's map runs.
  const flow = useShellStore((s) => s.rest?.ui_state?.conductor_settings?.map_flow) ?? "down";
  const open = missionOpen(mission);
  // The page's clock ticks by the minute; a closed mission's times end where it closed.
  const minute = useMinuteClock();
  const end = mission.closed_at_unix_ms ?? minute;
  // A pick whose node a replan took away is no pick.
  const { selected, select, panel, onKeyDown, onMapClick } = useMapPick(
    mission.nodes.map((one) => one.key),
    "[data-mission-node], [data-node-satellites], [data-node-session]",
  );
  // This window's own press stopped it, so its box takes the keyboard once.
  const [stopped, setStopped] = useState(false);
  const node = selected ? mission.nodes.find((candidate) => candidate.key === selected)! : null;
  // A thread's answer line pressed asks for the node its question was about (mission-149): picked once, then spent.
  const asked = useUiStore((s) => (s.missionPick?.mission === mission.id ? s.missionPick.node : null));
  useEffect(() => {
    if (asked === null) return;
    if (mission.nodes.some((one) => one.key === asked)) select(asked);
    useUiStore.getState().setMissionPick(null);
  }, [asked]);
  return (
    <MapPage
      pageRef={rootRef}
      scrollRef={pageRef}
      data={{ "data-mission": mission.id, "data-mission-status": mission.status, "data-mission-stale": mission.stale || undefined }}
      scrollData={{ "data-mission-scroll": "true" }}
      onKeyDown={onKeyDown}
    >
      <Head
        mission={mission} actions={actions}
        onStop={() => {
          setStopped(true);
          actions.haltMission(mission.id);
        }}
      />
      {/* A finished mission leads with what it left (B20); its report's line follows, then its Conductor. */}
      {!open ? <ResultTiles mission={mission} /> : null}
      {!open ? <PullList mission={mission} onSelect={select} /> : null}
      {mission.report && !open ? <ReportLine mission={mission} /> : null}
      <ConductorRow mission={mission} actions={actions} />
      {/* Keyed by where the stop is, so the box of a new one starts empty and words on their way can come back to it. */}
      <HaltBox key={!mission.halt || mission.halt.stage.at === "planning" ? "going" : "stopped"} mission={mission} actions={actions} focus={stopped} onFocus={() => setStopped(false)} />
      <MissionTurn mission={mission} device={device} actions={actions} onSelect={select} />
      <GatePlan mission={mission} onSelect={select} />
      {device ? <p className="px-md pb-xs text-caption text-muted-foreground" data-mission-stale-note="true">{t("mission.stale", { device })}</p> : null}
      {mission.nodes.length === 0 ? (
        <p className="px-md py-sm text-body text-muted-foreground" data-mission-planning="true">{t("mission.planning")}</p>
      ) : (
        <MapSplit
          dimmed={mission.stale}
          data={{ "data-mission-values": mission.stale ? "stale" : "live" }}
          onMapClick={onMapClick}
          mapData={{ "data-mission-map": "true" }}
          map={
            <MissionMapCanvas wide={wide} page={page} flow={flow} onFlow={(next) => actions.setConductorSettings({ map_flow: next })}>
              <MissionGraph
                flow={flow}
                mission={mission}
                defects={defectEdges(mission)}
                drawNode={(item, picked, dimmed, pick) => (
                  <NodeCard
                    mission={mission} node={item} end={end} actions={actions} selected={picked} dimmed={dimmed} onSelect={pick}
                    // The card's 이름 바꾸기… picks it and turns its panel's title into the field (issue 3465).
                    onRename={() => {
                      select(item.key);
                      useUiStore.getState().setMissionRenaming({ mission: mission.id, node: item.key });
                    }}
                  />
                )}
                report={(dimmed) => <ReportCard mission={mission} dimmed={dimmed} />}
                selected={selected}
                onSelect={(key) => select(selected === key ? null : key)}
              />
            </MissionMapCanvas>
          }
          sideRef={panel}
          sideData={{ "data-mission-panel": node?.key }}
          side={
            /* The column beside the map: a pick's panel, else the mission's summary (B19, B30, B31). */
            node ? (
              <MissionNodePanel mission={mission} node={node} events={log?.events ?? null} end={end} onSelect={select} onClose={() => select(null)} actions={actions} />
            ) : (
              <MissionSummary mission={mission} onSelect={select} />
            )
          }
        />
      )}
    </MapPage>
  );
}

/**
 * Whether the page has its two-column width (`mission-wide`, from
 * `--size-mission-wide`): the map's box then takes the height left beside
 * the panel instead of its map's own (B34).
 */
function useWide(root: HTMLElement | null): boolean {
  const [wide, setWide] = useState(false);
  useLayoutEffect(() => {
    if (!root) return undefined;
    const least = parseFloat(getComputedStyle(root).getPropertyValue("--size-mission-wide"));
    const measure = () => setWide(Number.isFinite(least) && root.clientWidth >= least);
    measure();
    if (typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(root);
    return () => observer.disconnect();
  }, [root]);
  return wide;
}

/**
 * Where the operator will look, over a plan that waits for approval (PRD
 * mission-human-gate D-08, B1). The rows above it are control-high, so their
 * words carry slack under them that its caption head does not: `pt-xxs`
 * puts its words as far below the Conductor's as those are below the head's.
 */
function GatePlan({ mission, onSelect }: { mission: Mission; onSelect: (key: string) => void }) {
  return <GatePlanList nodes={mission.status === "planning" ? gatesAhead(mission) : []} onSelect={onSelect} className="px-md pt-xxs pb-sm" />;
}

/**
 * The head, one line (B24): the mission's state, its time, a cell per node,
 * `n / m` and its verification strength, which only the Conductor changes;
 * a plan waiting for approval says only how many steps it has. A
 * device that does not answer stops the running time, so no number moves
 * without the record (B35).
 */
function Head({ mission, actions, onStop }: { mission: Mission; actions: Actions; onStop: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const running = useElapsed(mission.status !== "done" && mission.status !== "cancelled" && !mission.stale ? mission.started_at_unix_ms : null);
  const { done, total } = missionCounts(mission);
  const held = useDelayPill(mission);
  const took = mission.started_at_unix_ms != null && mission.closed_at_unix_ms != null ? formatElapsed(language, mission.closed_at_unix_ms - mission.started_at_unix_ms) : null;
  const settings = useShellStore((s) => s.rest?.ui_state?.conductor_settings) ?? DEFAULT_CONDUCTOR;
  const events = useShellStore((s) => missionEventsOf(s.rest, mission.id)?.events ?? null);
  const options = useMemo(() => missionOptions(mission, settings, events, t), [mission, settings, events, t]);
  const time = took ? t("mission.elapsed.total", { elapsed: took }) : running ? t("mission.elapsed.running", { elapsed: running }) : null;
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-md gap-y-xs px-md py-sm text-body" data-mission-summary="true">
      <MissionNumber mission={mission} className="text-caption" />
      {missionHalted(mission) ? (
        <WorkPill tone={PILL_TONE.quiet} data-mission-pill="halted">
          {t("mission.pill.halted")}
        </WorkPill>
      ) : held ? (
        <WorkPill tone={PILL_TONE.quiet} data-mission-pill="held">
          <HeldMark />
          {held}
        </WorkPill>
      ) : (
        <WorkPill tone={STATE_PILL_TONE[mission.status]} done={mission.status === "done"} data-mission-pill={mission.status}>
          {t(STATE_PILL[mission.status])}
        </WorkPill>
      )}
      {time ? <span className="shrink-0 text-caption text-muted-foreground" data-mission-stat="time">{time}</span> : null}
      {/* A plan waiting for approval has nothing done yet, so it counts its steps as a plan under review does (PlanMap's `검토 · 8단계`). */}
      {mission.nodes.length > 0 && mission.status === "planning" ? (
        <span className="shrink-0 text-caption text-muted-foreground tabular-nums" data-mission-stat="steps">
          {t("plan.steps", { count: total })}
        </span>
      ) : mission.nodes.length > 0 ? (
        <>
          <ProgressCells tones={missionHeadCells(mission)} fill={HEAD_FILL} size="head" className="max-w-(--size-pr-popover)" />
          <span className="shrink-0 text-caption text-muted-foreground tabular-nums" data-mission-stat="done">
            {t("mission.doneOf", { done: String(done), total: String(total) })}
          </span>
        </>
      ) : null}
      {/* Where the results go and what the mission applies (PRD mission-destination D-18, D-50): a tag only while a node lands in the destination, the options in grey. */}
      {headDestinations(mission).map((to) => <MissionDestinationTag key={to.key} branch={to.branch} repo={to.repo} />)}
      {/* The external tool whose agent conducts it (PRD hide-external-control B30, D-15), wherever the map is drawn: the mission screen, a detail panel, the Desk. */}
      <ToolMark tool={mission.tool} className="max-w-2/5" />
      {/* The head stays one line (B24): the options take what room is left and truncate, moving to a line of their own only when less than their least width is left. */}
      <MissionOptionsLine options={options} className="min-w-(--size-mission-options-min) flex-1 basis-0" />
      {/* An end the Conductor was asked for says so in grey until it closes the mission: the Conductor does the rest (B2). */}
      {mission.end_asked && mission.conductor.present && missionOpen(mission) ? <span className="shrink-0 text-caption text-muted-foreground" data-mission-end-asked="true">{t("mission.end.askedNote")}</span> : null}
      <span className="ml-auto flex shrink-0 items-center gap-xs">
        {/* A closed mission opens again from its map (PRD mission-node-simple B18); a cancelled one never does. */}
        {mission.status === "done" || mission.status === "merge_wait" ? (
          <Button variant="text" size="inline" className="text-caption" disabled={mission.stale} onClick={() => actions.reopenMission(mission.id)} data-mission-reopen={mission.id}>
            {t("mission.reopen")}
          </Button>
        ) : null}
        <HaltButton mission={mission} onStop={onStop} />
        <MissionMore mission={mission} actions={actions} />
      </span>
    </div>
  );
}

/**
 * A finished or cancelled mission's report, one line under its results that
 * opens to the whole of it (B24; PRD mission-tool B20, B21). The report is
 * the Conductor's Markdown: the folded line is its first words without their
 * marks, past a first line that only repeats the title, and the opened
 * report is drawn as a Markdown document is.
 */
function ReportLine({ mission }: { mission: Mission }) {
  const { t } = useInterfaceTranslation();
  const [unfolded, setUnfolded] = useState(false);
  const report = mission.report ?? "";
  const plain = useMemo(() => markdownPlainText(report), [report]);
  // A first line that only repeats the mission's title gives way to the next (B21).
  const first = reportLine(plain, mission.title) ?? "";
  return (
    <div className="flex min-w-0 items-start gap-xs px-md pb-sm text-body" data-mission-report-text={unfolded ? "open" : "folded"}>
      <span aria-hidden="true" className={cn("mt-xxs h-(--size-icon-sm) w-px shrink-0", mission.status === "done" ? "bg-border" : "bg-mission-cancelled")} />
      <span className="shrink-0 font-semibold">{t("mission.report.label")}</span>
      {unfolded ? (
        <div className="min-w-0 flex-1 break-words" data-mission-report-body="true"><MarkdownText text={report} /></div>
      ) : (
        <p className="min-w-0 flex-1 truncate" title={plain}>{first}</p>
      )}
      <button type="button" aria-expanded={unfolded} onClick={() => setUnfolded(!unfolded)} className="shrink-0 rounded-xs text-caption text-primary outline-none hover:underline focus-visible:ring-1 focus-visible:ring-ring" data-mission-report-toggle="true">
        {t(unfolded ? "mission.report.collapse" : "mission.report.expand")}
      </button>
    </div>
  );
}

/**
 * A node on the desktop's map: the shared card (`MissionNodeCard`) read from
 * the desktop's node, with what only the desktop has: its device's tab and
 * stripe when away, Hide's mark, the warning and who a raised reason waits on
 * at the foot's end, the hover with the rest (`MissionNodeHover`), and the
 * checkers' satellites, each opening its popover. Pressing it picks it (B30).
 */
function NodeCard({ mission, node, end, selected, dimmed, onSelect, onRename, actions }: { mission: Mission; node: MissionNode; end: number; selected: boolean; dimmed: boolean; onSelect: () => void; onRename: () => void; actions: Actions }) {
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null);
  const renameAsked = useRef(false);
  const { t } = useInterfaceTranslation();
  const look = nodeLook(mission, node);
  const attention = openAttention(mission, node) ? attentionWords(node, t, pullRefs(mission.nodes)) : null;
  // A place the plan has the operator look (PRD mission-human-gate D-06): ahead it is a tinted strip, reached it is the operator's turn, looked at it is grey with a check; a start gate once passed is the panel's alone (PRD node-presets D-09).
  const gate = cardGate(node.gate);
  // A merge the core says is the operator's now is the band's too (PRD mission-destination D-53); one ahead or done is the person on the branch line.
  const mergeDue = node.merge?.state === "due";
  const minute = useMinuteClock();
  const long = gateWaitedLong(gate, minute);
  // Only a card waiting on the operator is the operator's turn: a raised reason to them, an open gate, or a merge the core says is theirs now (PRD mission-destination B56); one waiting on the Conductor, or a gate or merge still ahead, reads as work in progress (B9).
  const yours = (attention !== null && node.attention!.to === "operator") || gate?.state === "open" || mergeDue;
  const warning = warningWords(mission, node, t);
  const hide = hideWords(mission, node, t);
  const satellites = satelliteLines(node.criteria);
  const word = markWord(node, look, t);
  // What its worker does now (hide-private issue 680) and so how the card moves (`nodePace`): a resting worker cuts the ring into dashes and says what it waits on under the title, a sleeping one that it sleeps (B23); a stopped or absent one turns the card the stopped colour and says why; a working one needs no words.
  const doing = nodeWork(mission, node);
  const pace = nodePace(mission, node);
  const doingLine = doing?.state === "waiting" || doing?.state === "asleep" ? nodeWorkWords(doing, t) : null;
  const stopLine = useStopWords(doing);
  // Under the operator's stop the head says why nothing moves, so its cards say only since when.
  const quietStop = mission.halt != null && doing?.state === "stopped" && !doing.cause;
  const wait = nodeWait(node);
  const waitLine = useWaitWords(wait);
  // A worker's person's turn is the step's waiting reason, a key and what and where (PRD ask-human D-18, B25); the Conductor's row carries Done.
  const escalationOf = useWorkerEscalation();
  const human = node.status === "working" ? escalationOf(node)?.human ?? null : null;
  const humanLine = human ? humanTurnText(t, human) : null;
  const worker = useNodeRun(mission, node);
  const device = useMissionDeviceName(node.machine);
  const run = worker?.run ?? null;
  // How long it has been worked, `n째` while it runs and `n 걸림` once it ended (D-51, B58); a planned node has no time, and a waiting one has no worker to time.
  const times = useNodeTimes(mission, node, end);
  // A stopped node counts how long it has stood since it stopped, not how long it ran (operator decision 2026-11-13).
  const took: NodeCardFacts["took"] = node.kind !== "wait" && stopLine ? (stopLine.age ? { text: t("mission.elapsed.stopped", { elapsed: stopLine.age }), state: "stopped" } : null) : nodeTimeWords(node, times, t);
  // How the node's work goes is one bar of cells under its title, from the worker's plan once it exists, else the Conductor's steps; its count is in the card's name, never a second number on the card.
  const work = nodeSteps(node);
  // Where its result goes (D-52), or for a node that changes no code what it found (D-54).
  // Its line names its repository's branch and, once the mission works in several repositories, the repository (PRD mission-multi-repo D-18).
  const branch = useMemo(() => branchLine(lineNode(node, sameRepoNodes(mission.nodes, node)), repoDestination(mission, nodeRepo(node)), nodeRepoName(mission, node)), [node, mission]);
  // A waiting node says what it waits for and how that stands instead (option A, operator decision on with-hide/hide pull request 2848; PRD core-wait D-15-D-17).
  const waits = useMemo(() => waitCard(lineNode(node), look, minute, nodeRepoName(mission, node)), [node, look, minute, mission]);
  const result = branch || waits ? null : resultLine(lineNode(node));
  const failed = failedVerdict(node);
  // The foot's right-end marks, one group: a warning, then the operator's turn or who a raised reason waits on. Short of
  // room the warning's words give way, down to its icon, then a long wait's words; the tag's own word never does, and the
  // group clips rather than cover the line's number. The card's name says each mark in full.
  const marks = warning || gate?.state === "open" || attention ? (
    <span className="flex min-w-0 items-center justify-end gap-x-xs overflow-hidden" data-node-foot-end="true">
      {warning ? <NodeWarning words={warning} kinds={(node.warnings ?? []).map((item) => item.kind).join(" ")} /> : null}
      {gate?.state === "open" && !attention ? <TurnTag tag="open" long={long} /> : null}
      {attention ? (
        <Hint label={attention.why}>
          <span className={cn("flex items-center gap-x-xxs", yours ? "font-semibold text-mission-hold" : "text-muted-foreground")} data-node-attention-tag={node.attention!.reason}>
            <span className="shrink-0">{yours ? t("agents.mark.turn") : attention.who}</span>
            {long ? <span className="min-w-0 shrink-[10] truncate font-normal text-muted-foreground" data-node-gate-long="true"> · {t("mission.gate.long")}</span> : null}
          </span>
        </Hint>
      ) : null}
    </span>
  ) : null;
  const issues = node.issues ?? [];
  const facts: NodeCardFacts = {
    look, word, yours, pace, failed, gate, mergeDue, issues,
    run: worker && run ? { agent: worker.agent, model: worker.model, profile: run.profile, mark: run.mark, from: run.from } : null,
    took,
    doing: doingLine ? { text: doingLine, state: doing!.state, stopped: false } : stopLine && !quietStop ? { text: stopLine.why, full: stopLine.full, state: doing!.state, stopped: true } : null,
    wait: wait && waitLine ? { wait, words: waitLine } : null,
    human: humanLine,
    reason: null,
    steps: work ? { source: work.source, tones: work.steps.map((step) => step.tone), now: work.now, planned: work.source === "plan" ? plannedWait(mission, node, t) : null } : null,
    waits, branch, result, marks,
  };
  const card = (
    <MissionNodeCard
      node={node} facts={facts} selected={selected} dimmed={dimmed} onClick={onSelect}
      onContextMenu={(event) => {
        event.preventDefault();
        setMenuAt({ x: event.clientX, y: event.clientY });
      }}
      accessory={hide ? <HideMark words={hide} /> : null}
      tab={device ? <DeviceChip label={device} variant="remote" className="max-w-full rounded-b-none" /> : null}
      remote={device !== null}
      data-node-attention={attention ? node.attention!.to : undefined}
      aria-label={[
        node.title,
        word,
        ...(issues.length > 0 ? [`${t("mission.issues")} ${issues.map(issueName).join(" ")}`] : []),
        ...(node.kind === "wait" && look !== "external" ? [t("mission.look.external")] : []),
        ...(run ? [run.text] : []),
        ...(device ? [device] : []),
        ...(took ? [took.text] : []),
        ...(work ? [node.plan ? t("plan.chip", { progress: planCount(node.plan) }) : t("mission.steps.planned", { count: work.steps.length })] : []),
        ...node.prs.map((pr) => t("mission.attention.pr", { pull: [repoName(mission, pr.repo ?? nodeRepo(node)), pullName(pr)].filter(Boolean).join(" ") })),
        ...footWords({ branch, waits, result }, t),
        ...(attention ? [`${t("mission.attention")} · ${attention.who} · ${attention.why}`] : []),
        ...(gate ? [gateWords(gate, long, t)] : []),
        ...(humanLine ? [`${t("agents.human.mark")} · ${humanLine}`] : []),
        ...(stopLine ? [stopLine.full] : []),
        ...(waitLine ? [waitLine.full] : []),
        ...(warning ? warning.full : []),
        ...(hide ? [t("mission.hide.mark", { what: hide })] : []),
      ].join(" · ")}
    />
  );
  const hovered = (
    <MissionNodeHover mission={mission} node={node} facts={{ look, word, pace, failed, doing: doingLine ?? stopLine?.why ?? null, took: took?.text ?? null, worker: run ? { agent: worker?.agent ?? null, run, device } : null, work, branch, wait: waits, result, gate, mergeDue }}>
      {card}
    </MissionNodeHover>
  );
  // The card's right-click: the node's ⋯ menu where the pointer is; the field opens once the menu handed the keyboard back.
  const menu = (
    <EntryPointMenu
      label={t("mission.node.more")}
      title={node.title}
      items={[{ id: "rename", label: t("mission.rename.menu"), unavailable: null }]}
      at={menuAt}
      onSelect={() => {
        renameAsked.current = true;
      }}
      onClose={() => setMenuAt(null)}
      onClosed={() => {
        if (!renameAsked.current) return;
        renameAsked.current = false;
        onRename();
      }}
      data-node-context-menu={node.key}
    />
  );
  return (
    <MissionNodeBox
      nodeKey={node.key}
      card={node.pane_id ? <CardSession pane={node.pane_id} behind={hide !== null} dimmed={dimmed} actions={actions}>{hovered}</CardSession> : hovered}
      menu={menu}
      // 노드 상세 opens the node's panel; it never shuts the panel already open, as a second press on the card does.
      satellites={satellites.length > 0 ? <Satellites mission={mission} lines={satellites} dimmed={dimmed} onSelect={() => !selected && onSelect()} actions={actions} /> : null}
    />
  );
}

/**
 * A card with the way straight to its worker (operator decision 2026-12-22):
 * a terminal icon at the title's end, shown while the pointer is over the card
 * or the keyboard is on it, beside the card's own press, which picks the node.
 * It stands before Hide's mark, whose hover says what Hide did.
 */
function CardSession({ pane, behind, dimmed, actions, children }: { pane: string; behind: boolean; dimmed: boolean; actions: Actions; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const openSession = useOpenSession(actions);
  const label = t("mission.session.open", { role: t("mission.session.work") });
  return (
    <div className="group/card relative flex">
      {children}
      <Hint label={label}>
        <Button
          variant="secondary" size="icon-sm"
          className={cn("absolute top-xxs bg-popover opacity-0 focus-visible:opacity-100 group-hover/card:opacity-100 group-focus-within/card:opacity-100", behind ? "right-xl" : "right-xxs", dimmed && "group-hover/card:opacity-(--opacity-dimmed)")}
          aria-label={label}
          onClick={() => openSession(pane, { terminal: false })}
          data-node-session="true"
        >
          <SquareTerminalIcon aria-hidden="true" />
        </Button>
      </Hint>
    </div>
  );
}

/**
 * A node's warning (hide-private issue 552): its worker looks stuck, and
 * Hide told the Conductor, never the operator. The warning colour and its
 * triangle beside the first warning's short word; each warning in full on
 * hover, which the card's accessible name says too.
 */
function NodeWarning({ words, kinds }: { words: { short: string; full: string[] }; kinds: string }) {
  return (
    <Hint label={words.full.join("\n")}>
      <span aria-hidden="true" className="flex min-w-(--size-icon-sm) shrink-[100] items-center gap-xxs overflow-hidden font-semibold text-warning" data-node-warning={kinds}>
        <TriangleAlertIcon className="size-(--size-icon-sm) shrink-0" />
        <span className="min-w-0 truncate">{words.short}</span>
      </span>
    </Hint>
  );
}

/** Hide's own mark on a card it changed last (B3): what it did and why on hover; the card's accessible name says the same. */
function HideMark({ words }: { words: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("mission.hide.mark", { what: words })}>
      <span aria-hidden="true" className="flex shrink-0 text-muted-foreground" data-node-hide="true">
        <CogIcon className="size-(--size-icon-sm)" />
      </span>
    </Hint>
  );
}

function ReportCard({ mission, dimmed }: { mission: Mission; dimmed: boolean }) {
  const { t } = useInterfaceTranslation();
  const stack = stackWaiting(mission);
  const note = mission.status === "done" ? t("mission.report.done") : mission.status === "merge_wait" && stack > 0 ? t("mission.report.stack") : mission.status === "cancelled" ? t("mission.cancelled") : t("mission.report.waiting");
  const look: NodeLook = mission.status === "done" ? "done" : mission.status === "cancelled" ? "cancelled" : "waiting";
  return <MissionGraphReport status={mission.status} note={note} look={look} dimmed={dimmed} />;
}

/** A stopped node's words (operator decision 2026-11-13): why it stopped, its worker's cause or no worker, for its line, and how long ago for its worker row; `full` is the whole sentence, the agent's own line included, for the hover and the card's name. */
function useStopWords(work: MissionNodeWork | null): { why: string; age: string | null; full: string } | null {
  const { t } = useInterfaceTranslation();
  const stopped = work?.state === "stopped" || work?.state === "no_worker" ? work : null;
  const age = useElapsed(stoppedSince(stopped));
  if (!stopped) return null;
  const why = stopped.state === "stopped" ? stopCauseWords(stopped.cause, t, true) : t("mission.work.stop.noWorker");
  return {
    why: nodeWorkWords(stopped, t),
    age,
    full: age ? t("mission.work.stoppedFull", { age, why }) : t("mission.work.stopped", { why }),
  };
}

