import type { ReactNode } from "react";
import { AgentMark } from "../AgentMark";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { checkerState } from "../missions";

/** What a session does on a node: its worker, or the review or verification it checks. */
export type SessionRole = "work" | "review" | "verify";

/** Where a session stands, by the colour its word takes. */
export type SessionTone = "going" | "passed" | "failed" | "stopped" | "quiet";

const TONE: Record<SessionTone, string> = {
  going: "text-mission-working",
  passed: "text-mission-done",
  failed: "text-mission-failed",
  stopped: "text-mission-stopped",
  quiet: "text-muted-foreground",
};

/** A checker's word in its colour, the same on the desktop's panel and the phone's step. */
export const CHECKER_SESSION_TONE: Record<ReturnType<typeof checkerState>, SessionTone> = { pass: "passed", fail: "failed", running: "going", waiting: "quiet" };

/** The role's short name, `작업`, `리뷰` or `검증`. */
export function useSessionRole(role: SessionRole): string {
  const { t } = useInterfaceTranslation();
  return role === "work" ? t("mission.session.work") : t(`mission.criteria.tag.${role}`);
}

/**
 * One session of a node on one line, in the desktop's node panel and under a
 * phone's step alike: its agent's mark, what it does there, what it runs
 * (`run`) and where it stands, with what a press opens at the end (`end`).
 * The row that opens it is the caller's.
 */
export function SessionLine({ agent, profile = null, role, run, status, tone, end, className }: { agent: string | null; profile?: string | null; role: SessionRole; run?: ReactNode; status: string; tone: SessionTone; end?: ReactNode; className?: string }) {
  const name = useSessionRole(role);
  return (
    <span className={cn("flex min-w-0 flex-1 items-center gap-xs", className)} data-session-line={role}>
      {agent ? <AgentMark kind={agent} profile={profile} /> : <span aria-hidden="true" className="size-(--size-agent-mark) shrink-0" />}
      <span className="shrink-0">{name}</span>
      <span className="flex min-w-0 flex-1 items-center text-caption text-muted-foreground">{run}</span>
      <span className={cn("min-w-0 max-w-1/2 shrink-0 truncate text-caption", TONE[tone])} title={status} data-session-status={tone}>{status}</span>
      {end}
    </span>
  );
}
