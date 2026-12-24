// The mission page's steps as a list (Doop 14), the view a mission that asks
// something opens on; the head's button turns it to the map (`PhoneMissionMap`). A
// step's row is its mark, its title and its pull request, then one line:
// what the operator owes it, how long its worker has worked on it, or where
// its work goes. Where a step stands is `stepState` (`missionModel.ts`), the
// rule the graph's card reads too, and its line is `missionLine.ts`. A done
// step that kept pictures of its pages shows the newest small at its right,
// its own press beside the row's, which opens them large (mission-136). A step
// that others checked unfolds under its row into its sessions, the lines the
// desktop's node panel lists (operator decision 2026-12-22).

import { ChevronRightIcon } from "lucide-react";
import { useMemo, useState } from "react";
import { ImagePreview, type PreviewImage } from "../components/conversation/image-preview";
import { useElapsed, useMinuteClock } from "../components/elapsed";
import { MissionNodeMark } from "../components/mission-node-mark";
import { CHECKER_SESSION_TONE, SessionLine, useSessionRole, type SessionRole, type SessionTone } from "../components/mission-session-line";
import { useWaitWords } from "../components/mission-hold";
import { StatusMark } from "../components/status-mark";
import { RowButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { markStillFailed, useStillDrawable, useStillPicture } from "../pageStills";
import { linePrLabel, lineToWords, resultLine, resultLineWords, waitCard, waitCardWords, waitFootWords } from "../missionLine";
import { checkerState, checkerWords } from "../missions";
import { PR_LOOK } from "../prMark";
import type { PrState } from "../snapshot";
import { statusText } from "../agentStatus";
import { openDetail } from "./connection";
import { SectionHead, TwoLineRow } from "./layout";
import { shortIssueName } from "../components/mission-issues";
import { stepState, usePhoneBranchLine } from "./missionModel";
import type { AgentKey, PhoneMission, PhoneMissionNode, PhonePicture } from "./protocol";
import { agentOf, usePhone } from "./store";

export function MissionSteps({ mission }: { mission: PhoneMission }) {
  const { t } = useInterfaceTranslation();
  const omitted = mission.nodes_omitted ?? 0;
  return (
    <section className="pt-lg" data-phone-mission-steps="true" data-phone-mission-view="steps">
      <SectionHead title={t("mobile.mission.steps")} count={mission.nodes.length || null} />
      {omitted > 0 ? (
        <p className="text-body text-muted-foreground" data-phone-mission-steps-omitted={omitted}>{t("mobile.mission.stepsOmitted", { count: omitted })}</p>
      ) : mission.nodes.length === 0 ? (
        <p className="text-body text-muted-foreground" data-phone-mission-empty="true">{t(mission.status === "done" ? "mission.report.done" : mission.status === "cancelled" ? "mission.cancelled" : "mission.planning")}</p>
      ) : (
        <ul className="-mx-lg">
          {mission.nodes.map((node) => <li key={node.key}><StepRow mission={mission} node={node} /></li>)}
        </ul>
      )}
    </section>
  );
}

/**
 * One step (Doop 14): a step that waits on the operator stands in the hold band with why and `내 차례`; a worked one names its
 * worker's task, its state and, from a Mac that sends when it went to work, for how long; the rest say where their work goes.
 * Its lead is the step's mark, or the operator's turn mark while it waits on them. A press opens the worker's conversation while the phone's list holds it (B36);
 * a step with a reviewer or verifier the phone can open too unfolds into its sessions instead, and one at work starts unfolded, so any of them is one press away.
 */
function StepRow({ mission, node }: { mission: PhoneMission; node: PhoneMissionNode }) {
  const { t } = useInterfaceTranslation();
  const { look, pace, turn: owed, mergeDue, stopped, asleep, why: reason, gate, word: lookWord, working } = stepState(mission, node, t);
  const agent = usePhone((s) => (node.agent ? agentOf(s.groups, node.agent, s.folded) : null));
  const checkers = node.checkers ?? [];
  const unfolds = usePhone((s) => checkers.some((checker) => checker.row != null && agentOf(s.groups, checker.row, s.folded) !== null));
  const [folded, setFolded] = useState<boolean | null>(null);
  const open = unfolds && !(folded ?? look !== "working");
  // How long its worker has worked counts only while it works: a stopped or sleeping step's start says nothing of now.
  const elapsed = useElapsed(working ? node.worked_at_unix_ms : null);
  const { line, branch, repo } = usePhoneBranchLine(mission, node);
  // A waiting step says what it waits for, or once it failed how and whose turn that is, as its map card does (option A, operator decision on with-hide/hide pull request 2848; PRD core-wait D-15-D-17).
  const minute = useMinuteClock();
  const waits = useMemo(() => waitCard(line, look, minute, repo), [line, look, minute, repo]);
  const paused = useWaitWords(node.wait);
  const result = branch || waits || line.kind === "wait" ? null : resultLine(line);
  // The list's row counts a merge that is the operator's now as their turn too: it has no band to draw it in.
  const turn = owed || mergeDue;
  const why = reason ?? (mergeDue ? t("mission.merge.turn") : gate?.state === "open" ? gate.look : null);
  const word = stopped ?? asleep ?? (look === "working" ? statusText(t, "working") : lookWord);
  // A step nobody has started yet is its title alone (Doop 14).
  const text = turn
    ? [why ?? word, t("agents.mark.turn")].join(" · ")
    // What holds a step up while it is nobody's turn here stands before what it does: the map's small card has no room for it.
    : paused ? paused.full
    : reason && !waits ? reason
    : look === "waiting" && !asleep ? null
      // A change at work leads with its repository while no pull request names it, as the card's line does (PRD mission-multi-repo D-18).
      : look === "working" ? [branch && !branch.pr ? branch.repo : null, agent?.title, word, elapsed].filter(Boolean).join(" · ")
        // Once failed, how and whose turn, as the card's foot says it; else the condition and what its foot has.
        : waits ? (waits.state === "failed" ? waitFootWords(waits, t).join(" · ") : waitCardWords(waits, t))
        // Once the mission works in several repositories its repository leads the line, or names the pull request where it has one (PRD mission-multi-repo D-18).
        : branch ? [branch.pr ? null : branch.repo, branch.plan ? t(branch.plan === "pr" ? "mission.foot.planPr" : "mission.foot.planDirect") : branch.mark in PR_LOOK ? t(PR_LOOK[branch.mark as PrState].word) : word, branch.to ? `→ ${lineToWords(branch.to, t)}` : null].filter(Boolean).join(" ")
          : result ? resultLineWords(result, t) : word;
  const pr = branch?.pr ? { repo: branch.repo, number: linePrLabel(branch.pr), label: [branch.repo, linePrLabel(branch.pr)].filter(Boolean).join(" "), look: branch.mark in PR_LOOK ? PR_LOOK[branch.mark as PrState] : null } : null;
  const Icon = pr?.look?.icon;
  // The issues it works on lead its line, as they stand under a card's title (issue 3466); none are pressed here.
  const issues = (node.issues ?? []).map(shortIssueName).join(" ");
  const shown = [issues, text].filter(Boolean).join(" · ");
  // The pictures it kept that can still be drawn, oldest first: one that cannot be read leaves them, as on the desktop's panel.
  const drawable = useStillDrawable();
  const pictures = (node.pictures ?? []).filter((picture) => drawable(picture.still));
  const pictured = pictures.length > 0;
  const row = (
    <RowButton
      aria-label={[node.title, word, issues, text, pr?.label].filter(Boolean).join(" · ")}
      aria-disabled={!agent && !unfolds}
      aria-expanded={unfolds ? open : undefined}
      data-phone-step={node.key}
      data-phone-step-turn={turn || undefined}
      className={cn("min-h-(--size-touch-target) rounded-none border-l-2 px-lg py-md hover:bg-transparent", turn ? "border-mission-hold" : "border-transparent", turn && !pictured && "bg-mission-hold/10", pictured && "min-w-0 flex-1 pr-md")}
      onClick={() => {
        if (unfolds) setFolded(open);
        else if (agent) openDetail({ device_id: agent.device_id, pane_id: agent.pane_id });
      }}
    >
      <TwoLineRow
        lead={turn ? <StatusMark mark="turn" /> : <MissionNodeMark look={look} pace={pace} label={word} hint={false} />}
        head={
          <>
            <span className={cn("min-w-0 flex-1 truncate text-title", look === "waiting" ? "text-subtle-foreground" : "text-foreground")}>{node.title}</span>
            {pr ? (
              // The repository's name gives way before the title and the number do (PRD mission-multi-repo D-18).
              <span className="flex min-w-0 max-w-1/2 shrink-0 items-center gap-xxs rounded-full bg-secondary px-sm font-mono text-body text-subtle-foreground" data-phone-step-pr={pr.label}>
                {Icon ? <Icon aria-hidden="true" className={cn("size-(--size-pr-icon) shrink-0", pr.look?.tone)} /> : null}
                {pr.repo ? <span className="min-w-0 truncate" data-phone-step-pr-repo={pr.repo}>{pr.repo}</span> : null}
                <span className="shrink-0">{pr.number}</span>
              </span>
            ) : null}
            {unfolds ? <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon) shrink-0 text-muted-foreground transition-transform", open && "rotate-90")} /> : null}
          </>
        }
        line={shown ? <span className={cn("min-w-0 truncate", turn ? "text-mission-hold" : "text-muted-foreground")} data-phone-step-line="true">{shown}</span> : null}
      />
    </RowButton>
  );
  const sessions = open ? <StepSessions node={node} status={word} working={working} /> : null;
  if (!pictured) return sessions ? <>{row}{sessions}</> : row;
  // The picture is its own press beside the row's, never inside it: the row still does what it does without one.
  return (
    <><div className={cn("flex min-w-0 items-center", turn && "bg-mission-hold/10")} data-phone-step-pictured={node.key}>
      {row}
      <StepPictures pictures={pictures} />
    </div>{sessions}</>
  );
}

/** The step's sessions, its worker then each reviewer and verifier, on the desktop panel's line: a press opens the conversation while the phone's list holds it, and one it does not hold is not pressed. */
function StepSessions({ node, status, working }: { node: PhoneMissionNode; status: string; working: boolean }) {
  const { t } = useInterfaceTranslation();
  const run = node.run ?? null;
  return (
    <ul className="pb-sm" data-phone-step-sessions={node.key}>
      {node.agent ? <StepSession role="work" row={node.agent} agent={run?.agent ?? null} run={run?.model} status={status} tone={working ? "going" : "quiet"} /> : null}
      {(node.checkers ?? []).map((checker, index) => {
        const state = checkerState(checker.state, !!checker.bound);
        return <StepSession key={index} role={checker.kind} row={checker.row ?? null} agent={checker.agent} status={checkerWords(checker.kind, state, t)} tone={CHECKER_SESSION_TONE[state]} />;
      })}
    </ul>
  );
}

function StepSession({ role, row, agent, run, status, tone }: { role: SessionRole; row: AgentKey | null; agent: string | null; run?: string | null; status: string; tone: SessionTone }) {
  const { t } = useInterfaceTranslation();
  const name = useSessionRole(role);
  const held = usePhone((s) => (row ? agentOf(s.groups, row, s.folded) : null));
  return (
    <li>
      <RowButton
        className="min-h-(--size-touch-target) rounded-none py-xs pr-lg pl-[calc(var(--spacing-lg)+var(--size-agent-mark)+var(--spacing-sm))] text-body hover:bg-transparent"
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
        className="group w-auto shrink-0 rounded-none py-0 pr-lg pl-0 hover:bg-transparent"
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
