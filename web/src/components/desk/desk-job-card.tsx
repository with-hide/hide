import { GitBranchIcon, GlobeIcon, ImageIcon } from "lucide-react";
import { jobWorking, type DeskAsk, type DeskJob, type DeskJobFailure, type DeskOutput } from "../../desk";
import { AgentMark } from "../../AgentMark";
import { askSubjectText } from "../../askSubject";
import { fileIcon } from "../../fileIcons";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { MessageKey } from "../../i18n/catalogs";
import type { CellTone } from "../../missions";

import { PlanChipFace, planChipLook } from "../../PanePlanChip";
import { FileMark } from "../file-mark";
import { PrMark } from "../pr-mark";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";

type T = ReturnType<typeof useInterfaceTranslation>["t"];

/** The verb an asking job's line starts with (D-75): every wait for the operator reads `<verb> · …`. */
const ASK_VERB: Record<DeskAsk, MessageKey> = {
  question: "desk.ask.question",
  approval: "desk.ask.approval",
  decision: "desk.ask.decision",
  plan_review: "desk.ask.plan_review",
  blocked: "desk.ask.blocked",
};

/** What a job's agent does in words, from its row's activity; none while it has no row. */
function activityWords(t: T, job: DeskJob): string | null {
  switch (job.activity) {
    case "working":
      return t("desk.job.working");
    case "asking":
      return t(ASK_VERB[job.ask ?? "question"]);
    case "done":
      return t("desk.job.done");
    case "sleeping":
      return t("desk.job.sleeping");
    case null:
      return null;
  }
}

/**
 * A job's state in its words (B21-B24, B36-B39): what the second line says
 * when nothing more specific does. A job not ended for Desk says what its
 * agent does, and nothing while no row says it (a device not connected);
 * one moved out of Desk's group says both facts.
 */
export function jobStateWords(t: T, job: DeskJob): string {
  const doing = activityWords(t, job);
  switch (job.state) {
    case "queued":
      return t("desk.job.queued", { position: job.queue_position ?? 0 });
    case "starting":
      return t("desk.job.starting");
    case "open":
      return doing ?? "";
    case "failed":
      return t("desk.job.failed");
    case "cancelled":
      return t("desk.job.cancelled");
    case "closed":
      return doing ?? t("desk.job.closed");
    case "moved_out":
      return doing ? `${t("desk.job.moved_out")} · ${doing}` : t("desk.job.moved_out");
    case "archived":
      return t("desk.job.archived");
  }
}

const REASON: Record<string, MessageKey> = {
  spawn_failed: "desk.jobReason.spawn_failed",
  exited: "desk.jobReason.exited",
  device_disconnected: "desk.jobReason.device_disconnected",
};

/** A failed job's reason, from its code; a code this build does not know reads as the general failure. */
export function jobReasonWords(t: T, reason: string | null | undefined): string | null {
  if (!reason) return null;
  const key = REASON[reason];
  return key ? t(key) : null;
}

/** Why a start failed, grouped by what the operator can do (B22). */
const FAILURE: Record<DeskJobFailure, MessageKey> = {
  device_unavailable: "desk.jobFailure.device_unavailable",
  agent_not_installed: "desk.jobFailure.agent_not_installed",
  agent_hook_not_ready: "desk.jobFailure.agent_hook_not_ready",
  branch_in_use: "desk.jobFailure.branch_in_use",
  project_unavailable: "desk.jobFailure.project_unavailable",
  already_started: "desk.jobFailure.already_started",
  busy: "desk.jobFailure.busy",
  not_started: "desk.jobFailure.not_started",
  invalid_request: "desk.jobFailure.invalid_request",
  other: "desk.jobFailure.other",
};

/** A failed job's words: why its start failed when it never started, else how it ended. */
function failedWords(t: T, job: DeskJob): string | null {
  return job.failure ? t(FAILURE[job.failure]) : jobReasonWords(t, job.reason);
}

type Words = { verb: string | null; words: string | null; tone: "warning" | "destructive" | null; mono: boolean };

/** What the agent of a job its place does not end does, in the second line's words. */
function doingWords(t: T, job: DeskJob): Words | null {
  if (job.activity === "asking") return { verb: activityWords(t, job), words: job.subject ? askSubjectText(t, job.subject) : (job.question ?? null), tone: "warning", mono: job.ask === "approval" && !job.subject };
  if (job.activity === "done") return { verb: t("desk.job.done"), words: job.summary ?? null, tone: null, mono: false };
  if (job.activity === "sleeping") return { verb: t("desk.job.sleeping"), words: null, tone: null, mono: false };
  if (jobWorking(job)) return { verb: null, words: job.now ?? t("desk.job.working"), tone: null, mono: false };
  return null;
}

/** The second line's words after the place (B24): the verb and what follows it; a job moved out of Desk's group leads with that, then what its agent does. */
function jobWords(t: T, job: DeskJob): Words {
  if (job.disconnected) return { verb: t("desk.job.disconnected"), words: job.now ?? null, tone: null, mono: false };
  switch (job.state) {
    case "failed":
      return { verb: t("desk.job.failed"), words: failedWords(t, job), tone: "destructive", mono: false };
    case "open":
    case "closed":
    case "moved_out": {
      const doing = doingWords(t, job);
      const place = job.state === "moved_out" ? t("desk.job.moved_out") : null;
      if (!doing) return { verb: jobStateWords(t, job) || null, words: null, tone: null, mono: false };
      return { ...doing, verb: [place, doing.verb].filter(Boolean).join(" · ") || null };
    }
    default:
      return { verb: jobStateWords(t, job), words: null, tone: null, mono: false };
  }
}

/**
 * A 한눈에 row's words (operator decision 2026-11-27): what the session does
 * or asks, never the state word its group's head already says (작업 중, 끝남).
 * An ask keeps what it asks for (허락, 질문), a failure and a device that is not
 * connected keep their word, since no head says those; anything else with
 * nothing to say has no words.
 */
function glanceWords(t: T, job: DeskJob): Words {
  const all = jobWords(t, job);
  if (job.disconnected || job.activity === "asking" || job.state === "failed") return all;
  const words = jobWorking(job) ? job.now : job.activity === "done" ? job.summary : null;
  return { verb: null, words: words ?? null, tone: null, mono: false };
}

/** The second line as one string, for a hint or a list that takes text. */
export function jobLine(t: T, job: DeskJob): string {
  const { verb, words } = jobWords(t, job);
  return [verb, words].filter(Boolean).join(" · ");
}

/**
 * A job's second line (B24, B28, D-75), the sidebar row's words: where it
 * runs (a worktree's branch, else the project), then its verb and words, a
 * wait for the operator in the warning colour and a failure in the
 * destructive one. `place` is left out under a Conductor, whose workers share
 * its project.
 */
export function JobLine({ job, place = true, stateWord = true, className }: { job: DeskJob; place?: boolean; /** False under a head that already says the state (한눈에's groups): the line is what it does or asks, and none when nothing is left. */ stateWord?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  const { verb, words, tone, mono } = stateWord ? jobWords(t, job) : glanceWords(t, job);
  if (!stateWord && !verb && !words) return null;
  const toned = tone === "warning" ? "text-warning" : tone === "destructive" ? "text-destructive" : null;
  return (
    // The line takes its row's width, so the place keeps its half of the row and the state's words, not the place, give way first.
    <span className={cn("flex w-full min-w-0 items-center gap-xxs text-caption text-muted-foreground", className)} title={[verb, words].filter(Boolean).join(" · ")} data-desk-job-line="true">
      {place ? (
        <span className="flex min-w-0 max-w-1/2 shrink-0 items-center gap-xxs">
          {job.location.kind === "worktree" ? <GitBranchIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" /> : null}
          <span className="truncate">{job.location.kind === "worktree" ? job.location.label : job.project.label}</span>
          <span aria-hidden="true">·</span>
        </span>
      ) : null}
      <span className={cn("min-w-0 truncate", toned)}>
        {verb}
        {verb && words ? " · " : null}
        {words ? <span className={cn(mono && "font-mono")}>{words}</span> : null}
      </span>
    </span>
  );
}

/** The mark at a job's left (D-75): its sidebar row's status mark, dimmed for an ask already read; a job with no row leaves the slot empty. */
export function JobMark({ job }: { job: DeskJob }) {
  return <StatusMark mark={job.mark} read={job.mark_read} data-desk-job-mark={job.state} />;
}

/** Whether a job has a session behind it to show the agent of: not one still queued, and not one that failed before it started. */
function hasSession(job: DeskJob): boolean {
  return job.state !== "queued" && !(job.state === "failed" && job.reason === "spawn_failed");
}

/** How a session starts wherever it is drawn (D-75): its status and its agent. */
export function JobLead({ job }: { job: DeskJob }) {
  return (
    <>
      <JobMark job={job} />
      {hasSession(job) ? <AgentMark kind={job.agent_kind} /> : <span aria-hidden="true" className="size-(--size-agent-mark) shrink-0" />}
    </>
  );
}

/** The mark on an output not looked at yet: the turn mark the sidebar draws for a View to look at (Doop B4), named for a screen reader. */
export function UnseenMark({ className }: { className?: string }) {
  const { t } = useInterfaceTranslation();
  return <StatusMark mark="look" label={t("desk.outputs.unseen")} className={className} data-desk-output-unseen="true" />;
}

/** The mark of an output's kind: an image, a page, a PR, or the document's file type. */
export function OutputMark({ output, className }: { output: DeskOutput; className?: string }) {
  const size = cn("size-(--size-icon-sm) shrink-0 text-muted-foreground", className);
  if (output.kind === "image") return <ImageIcon aria-hidden="true" className={size} />;
  if (output.kind === "page") return <GlobeIcon aria-hidden="true" className={size} />;
  if (output.kind === "pr") {
    if (!output.pr_state) throw new Error(`PR output ${output.id} carries no pr_state`);
    return <PrMark state={output.pr_state} compact className="shrink-0" />;
  }
  return <FileMark icon={fileIcon(output.label)} className={size} />;
}

/** A job's plan as the pane head's plan chip draws it (B24): its cells, `n/m`, and `검토` while it waits for review. */
export function DeskPlanChip({ plan, review }: { plan: NonNullable<DeskJob["plan"]>; review: boolean }) {
  const finished = !review && plan.done >= plan.total;
  const tones: CellTone[] = Array.from({ length: plan.total }, (_, index) => (index < plan.done ? "done" : index === plan.done ? (review ? "hold" : "working") : "waiting"));
  return (
    <span className={planChipLook(review, finished)} data-desk-plan-chip={review ? "review" : finished ? "finished" : "running"}>
      <PlanChipFace tones={tones} count={`${plan.done}/${plan.total}`} proposed={review} finished={finished} />
    </span>
  );
}

export type DeskJobCardActions = {
  onOpen: (job: DeskJob) => void;
  onAnswer: (job: DeskJob) => void;
  onCancel: (job: DeskJob) => void;
  onRequeue: (job: DeskJob) => void;
  onRetry: (job: DeskJob) => void;
  onMission: (missionId: string) => void;
};

/**
 * What a session Desk started adds at the end of its `＋ 새 세션` line in Desk's conversation (mockup v3 section 8),
 * only while it has no session the operator can open beside Desk: its state in words (its place in the queue, why its
 * start failed, that it was cancelled) and the one thing to do about it (취소, 다시 시도, 다시 맡기기). A session that
 * started adds nothing: its name opens it, and its card shows on hover.
 */
/** Whether a failed job never started: its start failed in the queue (or its device was not there), not a session that ended. */
function startFailed(job: DeskJob): boolean {
  return job.reason === "spawn_failed" || job.failure === "device_unavailable";
}

export function StartTrail({ job, actions }: { job: DeskJob; actions: Pick<DeskJobCardActions, "onCancel" | "onRetry" | "onRequeue"> }) {
  const { t } = useInterfaceTranslation();
  const trail = (state: string, kind: string, label: string, onPress: () => void, tone?: string) => (
    <span className="flex min-w-0 items-center gap-xs text-caption" data-desk-job-trail={job.state}>
      <span aria-hidden="true">·</span>
      <span className={cn("min-w-0 truncate", tone)}>{state}</span>
      <span aria-hidden="true">·</span>
      <Button variant="text" size="inline" className="shrink-0 text-caption text-foreground" data-desk-job-action={kind} onClick={onPress}>{label}</Button>
    </span>
  );
  switch (job.state) {
    case "queued":
      return trail(jobStateWords(t, job), "cancel", t("desk.job.cancel"), () => actions.onCancel(job));
    case "failed": {
      // Only a start the queue still holds can start again (`desk_job_requeue`); a session that started and then
      // ended is its name alone, which opens it or its record.
      if (!startFailed(job)) return null;
      const why = failedWords(t, job);
      return trail(why ? `${t("desk.job.failed")}: ${why}` : t("desk.job.failed"), "retry", t("desk.action.retry"), () => actions.onRetry(job), "text-destructive");
    }
    case "cancelled":
      return trail(t("desk.job.cancelled"), "requeue", t("desk.job.requeue"), () => actions.onRequeue(job));
    default:
      return null;
  }
}
