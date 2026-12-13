// A mission node card's bottom line as the desktop's map and the phone draw
// it (PRD mission-destination D-52-D-54, D-56, B55-B57, B59): the branch line
// of a node that changes code and the result line of one that does not, from
// `branchLine` and `resultLine` (`web/src/missionLine.ts`). The pull
// request's icon and colour are the PR list's (`PR_LOOK`), and so are those of
// the pull request a stacked node goes into, drawn before its number (D-57). A line with a
// number is one row while it fits, the number a step further from the branch
// than the icon is from the number; otherwise the number keeps the first row
// and `branch → destination` takes a second one from the card's left edge. A
// line without a number stays one row. Where the branch and the destination
// do not both fit, they share the row equally, each keeping its whole name
// when it needs less than half, and a cut one ends in `…` with its whole name
// on hover. A numbered line with marks at its right end (`⚠`, 내 차례, `!`)
// keeps the number and the marks on the first row, the marks taking only the
// width left, and puts `branch → destination` on the second. The card's
// accessible name says these words; the line itself is for the eye.

import type { ReactNode } from "react";
import { ChevronRightIcon, CircleCheckIcon, CircleHelpIcon, CircleXIcon, ClockIcon, FileTextIcon, GitBranchIcon, GitPullRequestDraftIcon, GitPullRequestIcon, HourglassIcon, ListChecksIcon, MemoryStickIcon, RocketIcon, SearchIcon, ShieldCheckIcon, SquareTerminalIcon, UserRoundIcon, WaypointsIcon, WorkflowIcon, type LucideIcon } from "lucide-react";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { lastRunWords, linePrLabel, lineToLabel, lineToWords, resultLineWords, waitConditionWords, waitFailureWords, waitTurnWords, waitUnreadWords, type BranchLine, type LineMark, type ResultLine, type ResultTone, type WaitCard, type WaitState } from "../missionLine";
import { PR_LOOK } from "../prMark";
import { ProgressCells } from "./mission-tone";
import type { MissionNodePreset, PrState } from "../snapshot";

/** A mark the PR list does not draw: a branch before any pull request, one not read yet, and a planned node's faint marks. */
const OWN_MARK: Record<Exclude<LineMark, keyof typeof PR_LOOK>, { icon: LucideIcon; tone: string }> = {
  pull: { icon: GitPullRequestIcon, tone: "text-muted-foreground" },
  branch: { icon: GitBranchIcon, tone: "text-muted-foreground" },
  plan_pr: { icon: GitPullRequestDraftIcon, tone: "text-muted-foreground opacity-(--opacity-dimmed)" },
  plan_direct: { icon: GitBranchIcon, tone: "text-muted-foreground opacity-(--opacity-dimmed)" },
};

function markLook(mark: LineMark): { icon: LucideIcon; tone: string } {
  return mark in PR_LOOK ? PR_LOOK[mark as keyof typeof PR_LOOK] : OWN_MARK[mark as keyof typeof OWN_MARK];
}

/** The person before the destination (D-53): faint orange ahead, yellow when the merge is the operator's now, grey after. */
const PERSON_TONE = { ahead: "text-mission-hold/70", due: "text-mission-hold", merged: "text-muted-foreground" } as const;

/** `end` is the foot's right-end marks, drawn on the line's first row; `whole` draws every name in full, wrapping, as the card's hover does (D-58). */
export function BranchLineView({ line, end, whole = false, className }: { line: BranchLine; end?: ReactNode; whole?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  const { icon: Icon, tone } = markLook(line.mark);
  const due = line.person === "due";
  // Only another branch is bold (B55); the pull request a stacked node goes into is its mark and a grey number, so the node's own number stays the line's lead (D-57).
  const bold = line.to?.kind === "branch" && line.to.elsewhere;
  const plan = line.plan ? t(line.plan === "pr" ? "mission.foot.planPr" : "mission.foot.planDirect") : null;
  // A direct change's `PR 없이` follows the destination's name, or the branch when there is none, and never gives way.
  const direct = (after: boolean) => (line.direct ? <span className="shrink-0 font-normal text-muted-foreground" data-line-direct="true">{after ? "· " : ""}{t("mission.foot.planDirect")}</span> : null);
  const from = plan != null || line.branch != null || (line.direct && line.to == null);
  const icon = <Icon className={cn("size-(--size-icon-sm) shrink-0", tone)} data-line-icon={line.mark} />;
  const to = (full: boolean) =>
    line.to ? (
      <span className={cn("flex min-w-0 items-center gap-xxs", full && "flex-wrap", due ? "font-semibold text-mission-hold" : bold ? "font-bold text-foreground" : "text-subtle-foreground")} data-line-to={line.to.kind} data-line-elsewhere={bold || undefined}>
        <span className={cn("shrink-0", !due && "text-muted-foreground")}>→</span>
        {line.person ? <UserRoundIcon className={cn("size-(--size-icon-sm) shrink-0", PERSON_TONE[line.person])} data-line-person-mark={line.person} /> : null}
        {line.to.kind === "stack" ? <StackMark state={line.to.state} /> : null}
        <span className={cn(full ? "break-all" : "min-w-0 truncate", line.to.kind === "stack" && "font-normal tabular-nums text-muted-foreground")} title={full ? undefined : lineToWords(line.to, t)}>{lineToLabel(line.to)}</span>
        {direct(true)}
      </span>
    ) : null;
  // A line runs inline when its head (the number, or the icon of a line without one that has marks) holds the first row
  // and the path wraps whole to the second when it does not fit beside it.
  const inline = line.pr ? !end : end != null;
  const path = (
    // Where the branch and the destination do not both fit, a grid of auto columns grows them from zero alike, each frozen
    // at its whole width, so a name shorter than half the row stays whole and two long ones share it.
    <span aria-hidden="true" className={cn("min-w-0 max-w-full auto-cols-[minmax(0,auto)] grid-flow-col items-center justify-start gap-x-xxs", inline ? "inline-grid h-lh align-top" : "grid", line.pr && end && "col-span-2 justify-self-start", !line.pr && !end && "flex-1")} data-line-path="true">
      {from ? (
        <span className="flex min-w-0 items-center gap-xxs" data-line-from="true">
          {plan ? <span className="min-w-0 truncate" data-line-plan={line.plan}>{plan}</span> : null}
          {line.branch ? (
            <span className="min-w-0 truncate" title={line.branch.name} data-line-branch={line.branch.name}>
              {line.branch.name}
            </span>
          ) : null}
          {line.to ? null : direct(line.branch != null)}
        </span>
      ) : null}
      {to(false)}
    </span>
  );
  const data = { "data-node-line": "branch", "data-line-mark": line.mark, "data-line-person": line.person ?? undefined };
  const number = line.pr ? <span className="text-foreground tabular-nums" data-line-pr={line.pr.number}>{linePrLabel(line.pr)}</span> : null;
  // The repository's name leads the line while the mission works in several (PRD mission-multi-repo D-18), cut at its own width so the number keeps its row.
  const repo = line.repo ? <span className={cn("font-semibold text-foreground", whole ? "break-all" : "min-w-0 max-w-(--size-mission-repo-name) shrink-0 truncate")} title={whole ? undefined : line.repo} data-line-repo={line.repo}>{line.repo}</span> : null;
  if (whole) {
    return (
      <span className={cn("flex min-w-0 flex-wrap items-center gap-x-xxs text-caption text-muted-foreground", className)} {...data}>
        <span className="flex items-center gap-xxs" data-line-head="true">
          {repo}
          {icon}
          {number}
        </span>
        {plan ? <span data-line-plan={line.plan}>{plan}</span> : null}
        {line.branch ? (
          <span className="break-all" data-line-branch={line.branch.name}>
            {line.branch.name}
          </span>
        ) : null}
        {line.to ? to(true) : direct(line.branch != null)}
      </span>
    );
  }
  // A numbered line with marks: the number and the marks on the first row, the number never giving way, and the path on
  // the second. A numbered line without marks runs inline, so the path wraps whole under the number to a row of the card's
  // whole width. A line without a number that has marks runs inline the same way, its icon in the number's place and the
  // marks at the first row's right end, never wider than the icon leaves so a warning's words give way first: the path
  // stays on that row when it fits between them and otherwise takes the whole second row. Without marks it is one row that
  // never wraps.
  if (line.pr && end) {
    return (
      <span className={cn("grid min-w-0 grid-cols-[auto_minmax(0,1fr)] items-center gap-x-xs text-caption text-muted-foreground", className)} {...data}>
        <span aria-hidden="true" className="flex h-lh min-w-0 items-center gap-xxs" data-line-head="true">
          {repo}
          {icon}
          {number}
        </span>
        {end}
        {path}
      </span>
    );
  }
  return inline ? (
    <span className={cn("flow-root min-w-0 text-caption text-muted-foreground", className)} {...data}>
      <span aria-hidden="true" className="mr-xs inline-flex h-lh max-w-full items-center gap-xxs align-top" data-line-head="true">
        {repo}
        {icon}
        {number}
      </span>
      {end ? <span className="float-right ml-xs flex h-lh max-w-[calc(100%_-_var(--size-icon-sm)_-_2_*_var(--spacing-xs))] items-center">{end}</span> : null}
      {path}
    </span>
  ) : (
    <span className={cn("flex min-w-0 items-center gap-x-xs text-caption text-muted-foreground", className)} {...data}>
      <span aria-hidden="true" className="flex h-lh shrink-0 items-center gap-xxs" data-line-head="true">{repo}{icon}</span>
      {path}
    </span>
  );
}

/** The pull request a stacked node goes into, as the PR list draws it by its state; grey when no node of the mission holds it (D-57). */
function StackMark({ state }: { state: PrState | null }) {
  const { icon: Icon, tone } = state ? PR_LOOK[state] : OWN_MARK.pull;
  return <Icon className={cn("size-(--size-icon-sm) shrink-0", tone)} data-line-to-mark={state ?? "unknown"} />;
}

/** A general node's preset as its icon (PRD node-presets D-08): research a magnifier, verify a shield with a check, deploy a rocket, none a document. */
const PRESET_ICON: Record<MissionNodePreset | "general", LucideIcon> = { research: SearchIcon, verify: ShieldCheckIcon, deploy: RocketIcon, general: FileTextIcon };

/** The icon a general node's preset draws; none, or a preset this bundle does not know that a later core sends, draws the document (D-11). */
function presetKey(preset: MissionNodePreset | null | undefined): MissionNodePreset | "general" {
  return preset && PRESET_ICON[preset] ? preset : "general";
}

export function presetIcon(preset: MissionNodePreset | null | undefined): LucideIcon {
  return PRESET_ICON[presetKey(preset)];
}

/** The icon's colour by where the node stands (v4): muted grey planned, the mission blue worked, green done, red on a failed verdict. */
const RESULT_TONE: Record<ResultTone, string> = { planned: "text-muted-foreground", working: "text-mission-working", done: "text-mission-done", failed: "text-mission-failed" };

export function ResultLineView({ line, whole = false, className }: { line: ResultLine; whole?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  const Icon = presetIcon(line.preset);
  const verdict = line.shows === "verdict" ? (line.verdict === "pass" ? "font-semibold text-mission-done" : "font-semibold text-mission-failed") : null;
  const words = resultLineWords(line, t);
  return (
    <span aria-hidden="true" className={cn("flex min-w-0 items-center gap-xxs text-caption", line.shows === "line" ? "text-subtle-foreground" : "text-muted-foreground", className)} data-node-line="result" data-line-kind={line.preset ?? "general"} data-line-tone={line.tone} data-line-shows={line.shows} data-line-verdict={line.shows === "verdict" ? line.verdict : undefined}>
      <Icon className={cn("size-(--size-icon-sm) shrink-0", RESULT_TONE[line.tone])} data-line-icon={presetKey(line.preset)} />
      <span className={cn(whole ? "min-w-0 break-words" : "min-w-0 truncate", verdict)} title={!whole && line.shows === "line" ? line.line : undefined}>{words}</span>
      {line.shows !== "kind" ? <ChevronRightIcon className="size-(--size-icon-sm) shrink-0 text-muted-foreground opacity-(--opacity-dimmed)" /> : null}
    </span>
  );
}

/** A waiting node's head mark in the ring's place (option A, operator decision on with-hide/hide pull request 2848): an hourglass while it waits, a question mark in the same colour while a read could not say, a green check once met, a red X once failed. */
const WAIT_STATE_MARK: Record<WaitState, { icon: LucideIcon; tone: string }> = {
  waiting: { icon: HourglassIcon, tone: "text-mission-hold" },
  unread: { icon: CircleHelpIcon, tone: "text-mission-hold" },
  met: { icon: CircleCheckIcon, tone: "text-mission-done" },
  failed: { icon: CircleXIcon, tone: "text-mission-failed" },
};

/** `label` is the card's state word, which a screen reader says. */
export function WaitStateMark({ state, label }: { state: WaitState; label: string }) {
  const { icon: Icon, tone } = WAIT_STATE_MARK[state];
  return (
    <span className="flex shrink-0" role="img" aria-label={label} data-node-wait-state={state}>
      <Icon aria-hidden="true" className={cn("size-(--size-icon-sm)", tone)} />
    </span>
  );
}

/** The icon of what a waiting node waits on; a pull request's and its CI's in the colour of the state its code host last answered. */
function aimLook(card: WaitCard): { icon: LucideIcon; tone: string } {
  const aim = card.aim;
  switch (aim.kind) {
    case "pr":
      return markLook(aim.mark);
    case "ci":
      return { icon: ListChecksIcon, tone: markLook(aim.mark).tone };
    case "branch":
      return { icon: GitBranchIcon, tone: "text-muted-foreground" };
    case "mission":
      return { icon: WaypointsIcon, tone: "text-muted-foreground" };
    case "node":
      return { icon: WorkflowIcon, tone: "text-muted-foreground" };
    case "memory":
      return { icon: MemoryStickIcon, tone: "text-muted-foreground" };
    case "run":
      return { icon: SquareTerminalIcon, tone: "text-muted-foreground" };
  }
}

/**
 * A waiting node's card under its head (option A, operator decision on
 * with-hide/hide pull request 2848; PRD core-wait D-15-D-17, B4-B8): the
 * condition it waits for, always, in the foreground while it waits and muted
 * once met or failed; then a foot only when it has something: a waited
 * mission's progress, the hours left under a day at the right, `끝남` once
 * met, how it failed with whose turn that is at the right, or `확인 못 함`
 * while a read could not say. The card's accessible name says these words.
 */
export function WaitCardLines({ card }: { card: WaitCard }) {
  const { t } = useInterfaceTranslation();
  const open = card.state === "waiting" || card.state === "unread";
  const { icon: Icon, tone } = aimLook(card);
  const condition = waitConditionWords(card.aim, t);
  const progress = open ? card.progress : null;
  // A run wait's foot says how its last run ended; its command is the node panel's (operator decision d1, mission-151).
  const run = card.aim.kind === "run" ? card.aim : null;
  const foot = progress || (open && card.left != null) || card.state !== "waiting" || run != null;
  return (
    <>
      <span aria-hidden="true" className="flex min-w-0 items-center gap-xs text-caption" data-node-line="wait" data-wait-kind={card.aim.kind}>
        <Icon className={cn("size-(--size-icon-sm) shrink-0", card.state === "met" ? "text-muted-foreground" : tone)} data-line-icon={card.aim.kind} data-line-mark={card.aim.kind === "pr" || card.aim.kind === "ci" ? card.aim.mark : undefined} />
        <span className={cn("min-w-0 truncate", open ? "text-foreground" : "text-muted-foreground")} title={condition} data-wait-condition="true">{condition}</span>
      </span>

      {foot ? (
        <span aria-hidden="true" className="flex min-w-0 items-center gap-xs border-t border-border pt-xs text-caption text-muted-foreground" data-node-foot="true" data-wait-foot={card.state}>
          {progress ? (
            <>
              <ProgressCells tones={Array.from({ length: progress.total }, (_, at) => (at < progress.done ? "done" : "waiting"))} size="chip" />
              <span className="shrink-0 tabular-nums" data-wait-progress="true">{t("mission.wait.progress", { done: String(progress.done), total: String(progress.total) })}</span>
            </>
          ) : null}
          {card.state === "unread" ? <span className="min-w-0 truncate text-mission-hold" data-wait-unread={card.unreadValue ?? "true"}>{waitUnreadWords(card.unreadValue, t)}</span> : null}
          {run && open ? <span className="min-w-0 truncate" data-wait-last-run={run.last?.seen.ended ?? "none"}>{lastRunWords(run.ask, run.last, t)}</span> : null}
          {card.state === "met" ? <span className="text-mission-done" data-wait-met="true">{t("mission.wait.met")}</span> : null}
          {card.failure ? <span className="min-w-0 truncate text-mission-failed" data-wait-failed={card.failure.reason}>{waitFailureWords(card.failure, t)}</span> : null}
          {open && card.left != null ? (
            <span className="ml-auto flex shrink-0 items-center gap-xxs whitespace-nowrap text-mission-hold" data-wait-left={card.left}>
              <ClockIcon className="size-(--size-icon-sm) shrink-0" />
              {t("mission.wait.left", { hours: String(card.left) })}
            </span>
          ) : null}
          {card.turn ? (
            <span className={cn("ml-auto shrink-0 whitespace-nowrap", card.turn === "operator" ? "font-semibold text-mission-hold" : "text-foreground")} data-wait-turn={card.turn}>{waitTurnWords(card.turn, t)}</span>
          ) : null}
        </span>
      ) : null}
    </>
  );
}
