// The mission page's steps as one flow (mission-184 F1-F8): a list whose every row is a dot, the step's title and one line, with lines
// at its left from a step to the ones that wait on it (`missionFlow.ts`). Where a step stands is `stepState` (`missionModel.ts`) and
// what its line says is `missionLine.ts`, the desktop's own words; the lines are drawn for the eye and said in the row's name. A done
// step that kept pictures of its pages shows the newest small at its right, its own press beside the row's, which opens them large
// (mission-136). A step that others checked unfolds under its row into its sessions, the lines the desktop's node panel lists
// (operator decision 2026-12-22).

import { CheckIcon, ChevronRightIcon } from "lucide-react";
import { useMemo, useState, type CSSProperties } from "react";
import type { TFunction } from "i18next";
import { agentProductName } from "../agentAdapters";
import { agentMarkOf } from "../agentLogos";
import { statusText } from "../agentStatus";
import { ImagePreview, type PreviewImage } from "../components/conversation/image-preview";
import { useElapsed, useMinuteClock } from "../components/elapsed";
import { MARK_RESTING, MARK_WAITING, MarkCircle } from "../components/mark-shapes";
import { useWaitWords } from "../components/mission-hold";
import { issueName, shortIssueName } from "../components/mission-issues";
import { footWords, gateWords, nodeTimeWords, useNodeTimes } from "../components/mission-node-card";
import { CHECKER_SESSION_TONE, SessionLine, useSessionRole, type SessionRole, type SessionTone } from "../components/mission-session-line";
import { RowButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { linePrLabel, lineToWords, resultLine, resultLineWords, waitCard, waitCardWords, waitFootWords } from "../missionLine";
import { repoDestination } from "../missionRepos";
import { checkerState, checkerWords, dependencyNodes, gateWaitedLong, nodeRepo } from "../missions";
import { markStillFailed, useStillDrawable, useStillPicture } from "../pageStills";
import { PR_LOOK } from "../prMark";
import type { PrState } from "../snapshot";
import { openDetail } from "./connection";
import { Unfold } from "./layout";
import { flowOrder, missionFlow, type FlowLine, type FlowRow } from "./missionFlow";
import { stepState, usePhoneBranchLine, type StepState, type StepTone } from "./missionModel";
import type { AgentKey, PhoneMission, PhoneMissionNode, PhonePicture } from "./protocol";
import { agentOf, usePhone } from "./store";

/** The steps as the page stands them, each with the ones it waits on. */
export function flowSteps(nodes: readonly PhoneMissionNode[]) {
  return flowOrder(nodes.map((node) => ({ key: node.key, node, after: dependencyNodes(node), done: node.status === "done" || node.status === "dropped" })));
}

/** Two lines beside each other stand this far apart, a dot and a little room. */
const LANE = "(var(--size-icon-lg) + var(--spacing-xxs))";
/** How far under a row's top its dot stands: the middle of its title's first line. */
const DOT = "(var(--spacing-md) + 0.6875 * var(--text-body))";
/** How far a line takes to go over to another lane. */
const BEND = "var(--spacing-xl)";
const laneMiddle = (lane: number) => `calc(${LANE} * ${lane + 0.5})`;

export function MissionSteps({ mission }: { mission: PhoneMission }) {
  const { t } = useInterfaceTranslation();
  const omitted = mission.nodes_omitted ?? 0;
  const steps = useMemo(() => flowSteps(mission.nodes), [mission.nodes]);
  const flow = useMemo(() => missionFlow(steps), [steps]);
  if (omitted > 0) return <p className="px-xl text-body text-muted-foreground" data-phone-mission-steps-omitted={omitted}>{t("mobile.mission.stepsOmitted", { count: omitted })}</p>;
  if (steps.length === 0) return <p className="px-xl text-body text-muted-foreground" data-phone-mission-empty="true">{t(mission.status === "done" ? "mission.report.done" : mission.status === "cancelled" ? "mission.cancelled" : "mission.planning")}</p>;
  const states = steps.map(({ node }) => stepState(mission, node, t));
  const titles = new Map(steps.map(({ key, node }) => [key, node.title]));
  return (
    <ul aria-label={t("mobile.mission.steps")} data-phone-mission-steps="true">
      {steps.map(({ key, node, after }, index) => (
        <Step key={key} mission={mission} node={node} state={states[index]!} after={after.flatMap((before) => titles.get(before) ?? [])} row={flow.rows[index]!} lanes={flow.lanes} toneAt={(at) => states[at]!.tone} />
      ))}
    </ul>
  );
}

const LINE_TONE: Record<StepTone, string> = { turn: "text-mission-hold", failed: "text-mission-failed", done: "text-mission-done", working: "text-mission-working", still: "text-muted-foreground" };

/** The lines beside a row, however tall it is or unfolds: those that pass, come in and go out are cut at its top and foot, where the next row's go on. */
function FlowLines({ row, lanes, toneAt }: { row: FlowRow; lanes: number; toneAt: (index: number) => StepTone }) {
  const upright = (line: FlowLine, top: string, height: string, key: string) => (
    <span key={key} className={cn("absolute w-(--spacing-xxs) -translate-x-1/2 bg-current", LINE_TONE[toneAt(line.from)])} style={{ left: laneMiddle(line.lane), top, height }} />
  );
  const bend = (from: number, to: number, tone: StepTone, top: string, height: string, key: string) => (
    <svg key={key} viewBox="0 0 1 1" preserveAspectRatio="none" className={cn("absolute overflow-visible", LINE_TONE[tone])} style={{ left: laneMiddle(Math.min(from, to)), top, width: `calc(${LANE} * ${Math.abs(from - to)})`, height }}>
      <path d={from < to ? "M0 0C0 .7 1 .3 1 1" : "M1 0C1 .7 0 .3 0 1"} fill="none" stroke="currentColor" vectorEffect="non-scaling-stroke" className="[stroke-width:var(--spacing-xxs)]" />
    </svg>
  );
  return (
    <span aria-hidden="true" className="pointer-events-none absolute inset-y-0 left-xl opacity-(--opacity-dimmed)" style={{ width: `calc(${LANE} * ${lanes})` }} data-phone-flow="true">
      {row.through.map((line) => upright(line, "0", "100%", `through-${line.lane}`))}
      {row.into.map((line) => (line.lane === row.lane ? upright(line, "0", `calc(${DOT})`, `into-${line.lane}`) : bend(line.lane, row.lane, toneAt(line.from), "0", `calc(${DOT})`, `into-${line.lane}`)))}
      {row.out.flatMap((line) =>
        line.lane === row.lane
          ? [upright(line, `calc(${DOT})`, `calc(100% - ${DOT})`, `out-${line.lane}`)]
          : [bend(row.lane, line.lane, toneAt(line.from), `calc(${DOT})`, BEND, `bend-${line.lane}`), upright(line, `calc(${DOT} + ${BEND})`, `calc(100% - ${DOT} - ${BEND})`, `out-${line.lane}`)],
      )}
    </span>
  );
}

/** Where a step stands, as its dot: done, worked now, the operator's turn, failed, an empty one nobody began, and for one that rests, stopped or was left out the mark an agent wears then. */
function StepDot({ state: { tone, look, pace }, lane }: { state: StepState; lane: number }) {
  const mark = tone === "still" && look !== "waiting" && look !== "external";
  return (
    <span
      aria-hidden="true"
      className={cn("pointer-events-none absolute flex size-(--size-icon-lg) -translate-1/2 items-center justify-center rounded-full bg-background ring-4 ring-background", tone === "working" && "border-2 border-mission-working", tone === "done" && "bg-mission-done", tone === "failed" && "bg-mission-failed", tone === "turn" && "bg-mission-hold")}
      style={{ left: `calc(var(--spacing-xl) + ${LANE} * ${lane + 0.5})`, top: `calc(${DOT})` }}
      data-phone-step-dot={tone === "still" ? (mark ? (pace ?? look) : "ahead") : tone}
    >
      {tone === "done" ? <CheckIcon strokeWidth={4} className="size-(--size-icon-sm) text-background" />
        : tone === "working" ? <span className="size-(--spacing-sm) rounded-full bg-mission-working motion-safe:animate-working-pulse" />
          : tone === "turn" ? <span className="absolute -inset-sm rounded-full border-4 border-mission-hold opacity-(--opacity-read-turn)" />
            : mark ? <svg viewBox="0 0 12 12" className="size-full"><MarkCircle filled={pace === "waiting"} className={pace === "waiting" ? MARK_WAITING : MARK_RESTING} /></svg>
              : tone === "still" ? <span className="size-full rounded-full border-2 border-muted-foreground opacity-(--opacity-quiet-mark)" /> : null}
    </span>
  );
}

/**
 * One step: its dot in its lane, its title with its pull request at the right, and one line. A step that waits on the operator says why
 * and `내 차례`, one a question stopped `내 차례` alone, since the card over the steps says why; a worked one names its worker's task, its state and, from a Mac that sends when it went to work, for how long; a done
 * one says how it ended and how long it took; one nobody has begun is its title alone. A press opens the worker's conversation while the
 * phone's list holds it (B36); a step with a reviewer or verifier the phone can open too unfolds into its sessions instead, folded until
 * it is pressed. Its name says the rest: what it waits on, its issues, its model, its steps, its gate, where its work goes and its checkers.
 */
function Step({ mission, node, state, after, row, lanes, toneAt }: { mission: PhoneMission; node: PhoneMissionNode; state: StepState; after: string[]; row: FlowRow; lanes: number; toneAt: (index: number) => StepTone }) {
  const { t } = useInterfaceTranslation();
  const { look, pace, turn: owed, mergeDue, stopped, asleep, why: reason, gate, word: lookWord, working, checking, tone } = state;
  const agent = usePhone((s) => (node.agent ? agentOf(s.groups, node.agent, s.folded) : null));
  const checkers = node.checkers ?? [];
  const unfolds = usePhone((s) => checkers.some((checker) => checker.row != null && agentOf(s.groups, checker.row, s.folded) !== null));
  const [open, setOpen] = useState(false);
  // How long its worker has worked counts only while it works: a stopped or sleeping step's start says nothing of now.
  const elapsed = useElapsed(working ? node.worked_at_unix_ms : null);
  const { line, branch, repo } = usePhoneBranchLine(mission, node);
  // A waiting step says what it waits for, or once it failed how and whose turn that is, as its desktop card does (option A, operator decision on with-hide/hide pull request 2848; PRD core-wait D-15-D-17).
  const minute = useMinuteClock();
  const waits = useMemo(() => waitCard(line, look, minute, repo), [line, look, minute, repo]);
  const paused = useWaitWords(node.wait);
  const result = branch || waits || line.kind === "wait" ? null : resultLine(line);
  const times = useNodeTimes(mission, node, mission.closed_at_unix_ms ?? minute);
  // The row counts a merge that is the operator's now as their turn too.
  const turn = owed || mergeDue;
  const why = reason ?? (mergeDue ? t("mission.merge.turn") : gate?.state === "open" ? gate.look : null);
  const word = stopped ?? asleep ?? checking ?? (look === "working" ? statusText(t, "working") : lookWord);
  // The head names the branch the repository's results go to, so a line says only one that is another, or a pull request below its own.
  const to = branch?.to && !(branch.to.kind === "branch" && branch.to.name === repoDestination(mission, nodeRepo(node))) ? `→ ${lineToWords(branch.to, t)}` : null;
  const ended = (words: string) => [words, look === "done" ? times?.took : null].filter(Boolean).join(" · ");
  const text = turn
    ? [why, t("agents.mark.turn")].filter(Boolean).join(" · ")
    // What holds a step up while it is nobody's turn here stands before what it does.
    : paused ? paused.full
    : reason && !waits ? reason
    : look === "waiting" && !asleep ? null
      // A change at work leads with its repository while no pull request names it, as the card's line does (PRD mission-multi-repo D-18).
      : look === "working" ? [branch && !branch.pr ? branch.repo : null, agent?.title, word, checking ? null : elapsed].filter(Boolean).join(" · ")
        // Once failed, how and whose turn, as the card's foot says it; else the condition and what its foot has.
        : waits ? (waits.state === "failed" ? waitFootWords(waits, t).join(" · ") : waitCardWords(waits, t))
          // Once the mission works in several repositories its repository leads the line, or names the pull request where it has one (PRD mission-multi-repo D-18).
          : branch ? ended([branch.pr ? null : branch.repo, branch.plan ? t(branch.plan === "pr" ? "mission.foot.planPr" : "mission.foot.planDirect") : branch.mark in PR_LOOK ? t(PR_LOOK[branch.mark as PrState].word) : word, to].filter(Boolean).join(" "))
            : ended(result ? resultLineWords(result, t) : word);
  const pr = branch?.pr ? { repo: branch.repo, number: linePrLabel(branch.pr), look: branch.mark in PR_LOOK ? PR_LOOK[branch.mark as PrState] : null } : null;
  const PrIcon = pr?.look?.icon;
  // The issues it works on lead its line, as they stand under a card's title (issue 3466); none are pressed here.
  const shown = [(node.issues ?? []).map(shortIssueName).join(" "), text].filter(Boolean).join(" · ");
  // The pictures it kept that can still be drawn, oldest first: one that cannot be read leaves them, as on the desktop's panel.
  const drawable = useStillDrawable();
  const pictures = (node.pictures ?? []).filter((picture) => drawable(picture.still));
  const bar = node.step_bar ?? null;
  const name = [
    node.title, lookWord, after.length ? t(look === "done" ? "mobile.mission.after" : "mobile.mission.waitsOn", { steps: after.join(", ") }) : null, text,
    node.issues?.length ? `${t("mission.issues")} ${node.issues.map(issueName).join(" ")}` : null, runWords(node, t), stopped ? null : nodeTimeWords(node, times, t)?.text,
    bar ? (bar.source === "worker" ? t("plan.chip", { progress: `${bar.tones.filter((one) => one === "done").length}/${bar.tones.length}` }) : t("mission.steps.planned", { count: bar.tones.length })) : null,
    bar?.now && node.status === "working" ? `${t(pace === "stopped" ? "mission.steps.stoppedAt" : "mission.steps.now")} ${bar.now}` : null,
    reason, paused?.full,
    ...footWords({ branch, waits, result }, t),
    gate ? gateWords(gate, gateWaitedLong(gate, minute), t) : null,
    gate?.state === "passed" && gate.via ? `${t(`mission.gate.via.${gate.via}`)}${gate.said ? ` · “${gate.said}”` : ""}` : null,
    ...checkers.map((checker) => [t(`mission.role.${checker.kind}`), agentMarkOf(checker.agent)?.label ?? checker.agent, checkerWords(checker.kind, checkerState(checker.state, checker.bound === true), t)].join(" ")),
  ].filter(Boolean);
  // From the lines to a row's words.
  const inset: CSSProperties = { paddingLeft: `calc(var(--spacing-xl) + ${LANE} * ${lanes} + var(--spacing-md))` };
  return (
    <li className="relative">
      <div className="flex min-w-0 items-center" data-phone-step-pictured={pictures.length ? node.key : undefined}>
        <RowButton
          aria-label={[...new Set(name)].join(" · ")}
          aria-disabled={!agent && !unfolds}
          aria-expanded={unfolds ? open : undefined}
          data-phone-step={node.key}
          data-phone-step-look={look}
          data-phone-step-turn={turn || undefined}
          className={cn("min-h-(--size-touch-target) flex-col items-stretch gap-xxs rounded-none py-md hover:bg-transparent", pictures.length ? "flex-1 pr-md" : "pr-xl")}
          style={inset}
          onClick={() => {
            if (unfolds) setOpen(!open);
            else if (agent) openDetail({ device_id: agent.device_id, pane_id: agent.pane_id });
          }}
        >
          <span className="flex min-w-0 items-baseline gap-sm leading-snug">
            <span className={cn("min-w-0 flex-1 text-body leading-snug break-keep", look === "dropped" && "line-through", tone === "done" ? "font-medium text-subtle-foreground" : tone === "still" && (look === "waiting" || look === "external" || look === "cancelled" || look === "dropped") ? "font-medium text-muted-foreground" : "font-semibold text-foreground")} data-phone-step-title="true">{node.title}</span>
            {pr ? (
              // The repository's name gives way before the title and the number do (PRD mission-multi-repo D-18). Once done its line says how the pull request stands; until then its mark does.
              <span className="flex min-w-0 max-w-1/2 shrink-0 items-center gap-xs text-micro text-muted-foreground" data-phone-step-pr={[pr.repo, pr.number].filter(Boolean).join(" ")}>
                {PrIcon && look !== "done" ? <PrIcon aria-hidden="true" className={cn("size-(--size-pr-icon) shrink-0", pr.look?.tone)} /> : null}
                {pr.repo ? <span className="min-w-0 truncate" data-phone-step-pr-repo={pr.repo}>{pr.repo}</span> : null}
                <span className="shrink-0">{pr.number}</span>
              </span>
            ) : null}
          </span>
          {shown ? <span className={cn("min-w-0 text-micro break-keep", tone === "turn" ? "text-mission-hold" : cn("line-clamp-3", tone === "failed" ? "text-mission-failed" : "text-muted-foreground"))} data-phone-step-line="true">{shown}</span> : null}
        </RowButton>
        {/* The picture is its own press beside the row's, never inside it: the row still does what it does without one. */}
        {pictures.length ? <StepPictures pictures={pictures} /> : null}
      </div>
      {unfolds ? <Unfold open={open}><StepSessions node={node} status={word} working={working} inset={inset} /></Unfold> : null}
      <FlowLines row={row} lanes={lanes} toneAt={toneAt} />
      <StepDot state={state} lane={row.lane} />
    </li>
  );
}

/** Who works the step, as the Mac decided it by the desktop's rule (`PhoneNode::run`), in the words its name says. A Mac before the run sends the worker's agent alone. */
function runWords(node: PhoneMissionNode, t: TFunction<"translation">): string | null {
  const run = node.run;
  if (run === undefined) return node.worker_agent ? agentProductName(node.worker_agent) : null;
  if (run === null) return null;
  return run.from === "launch" ? (run.model ?? t("desk.bar.default")) : [run.model, t("mission.plannedMark")].filter(Boolean).join(" ");
}

/** The step's sessions, its worker then each reviewer and verifier, on the desktop panel's line: a press opens the conversation while the phone's list holds it, and one it does not hold is not pressed. */
function StepSessions({ node, status, working, inset }: { node: PhoneMissionNode; status: string; working: boolean; inset: CSSProperties }) {
  const { t } = useInterfaceTranslation();
  const run = node.run ?? null;
  return (
    <ul className="pb-sm" data-phone-step-sessions={node.key}>
      {node.agent ? <StepSession inset={inset} role="work" row={node.agent} agent={run?.agent ?? null} run={run?.model} status={status} tone={working ? "going" : "quiet"} /> : null}
      {(node.checkers ?? []).map((checker, index) => {
        const state = checkerState(checker.state, !!checker.bound);
        return <StepSession key={index} inset={inset} role={checker.kind} row={checker.row ?? null} agent={checker.agent} status={checkerWords(checker.kind, state, t)} tone={CHECKER_SESSION_TONE[state]} />;
      })}
    </ul>
  );
}

function StepSession({ inset, role, row, agent, run, status, tone }: { inset: CSSProperties; role: SessionRole; row: AgentKey | null; agent: string | null; run?: string | null; status: string; tone: SessionTone }) {
  const { t } = useInterfaceTranslation();
  const name = useSessionRole(role);
  const held = usePhone((s) => (row ? agentOf(s.groups, row, s.folded) : null));
  return (
    <li>
      <RowButton
        className="min-h-(--size-touch-target) rounded-none py-xs pr-xl text-caption hover:bg-transparent"
        style={inset}
        aria-label={`${t("mission.session.open", { role: name })} · ${status}`}
        aria-disabled={!held}
        onClick={() => { if (held) openDetail({ device_id: held.device_id, pane_id: held.pane_id }); }}
        data-phone-step-session={role}
      >
        <SessionLine agent={agent ?? held?.agent_kind ?? null} role={role} run={run ? <span className="truncate">{run}</span> : null} status={status} tone={tone} end={held ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" /> : <span aria-hidden="true" className="size-(--size-icon) shrink-0" />} />
      </RowButton>
    </li>
  );
}

/**
 * A done step's kept pictures (Doop page `미션 노드 결과물 미리보기 (12-06)`, frame ④): the newest small at the row's right with
 * how many there are past one, and on a press all of them large in the conversation's picture view (`ImagePreview`), from the
 * newest, ‹ › going back through the older ones. The pictures opened stay as they were pressed while the view is open.
 */
function StepPictures({ pictures }: { pictures: PhonePicture[] }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState<{ pictures: PhonePicture[]; at: number } | null>(null);
  const newest = pictures[pictures.length - 1]!;
  return (
    <>
      <RowButton
        className="group w-auto shrink-0 rounded-none py-0 pr-xl pl-0 hover:bg-transparent"
        aria-label={t("mobile.mission.pictures", { count: pictures.length, name: newest.label })}
        onClick={() => setOpen({ pictures, at: pictures.length - 1 })}
        data-phone-step-picture={newest.still}
      >
        <span className="flex min-h-(--size-touch-target) items-center">
          <StepPicture still={newest.still} count={pictures.length} />
        </span>
      </RowButton>
      {open ? <StepPicturesPreview pictures={open.pictures} at={open.at} onAt={(at) => setOpen(at === null ? null : { ...open, at })} /> : null}
    </>
  );
}

/**
 * The small picture, 72 by 42 with the top of the page shown, its frame empty while the picture is read; one that cannot be
 * read or drawn is marked failed, which takes it off the row (design principle 9).
 */
function StepPicture({ still, count }: { still: string; count: number }) {
  const src = useStillPicture(still);
  return (
    <span className="relative block aspect-[12/7] w-(--size-mobile-step-picture) overflow-hidden rounded-sm border border-border bg-muted group-active:border-ring" data-phone-step-picture-read={src ? "true" : "false"}>
      {src ? <img src={src} alt="" aria-hidden="true" draggable={false} onError={() => markStillFailed(still)} className="size-full select-none object-cover object-top" /> : null}
      {count > 1 ? (
        <span className="absolute right-xxs bottom-xxs flex h-(--size-badge-height) min-w-(--size-badge-height) items-center justify-center rounded-full bg-popover px-xxs font-mono text-micro font-semibold text-foreground shadow-overlay" data-phone-step-picture-count={count}>
          {count}
        </span>
      ) : null}
    </span>
  );
}

/** The step's pictures large: the one on view is read while it is shown, an empty room until it arrives and the view's own failure once it cannot be read. */
function StepPicturesPreview({ pictures, at, onAt }: { pictures: PhonePicture[]; at: number; onAt: (at: number | null) => void }) {
  const shown = pictures[at]!;
  const src = useStillPicture(shown.still);
  const failed = !useStillDrawable()(shown.still);
  const images: PreviewImage[] = pictures.map((picture, index) => ({ src: index === at ? (failed ? "" : src) : null, name: picture.label }));
  return <ImagePreview images={images} at={at} onAt={onAt} />;
}
