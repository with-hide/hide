import { useEffect, useState } from "react";
import type { Actions } from "./actions";
import type { IssueDetail, Workspace } from "./snapshot";
import { useShellStore } from "./store";

type DetailProject = Pick<Workspace, "id" | "device_id">;

/** A path-qualified memo key can still name different work on two devices. A to-do of no project names its project `""` (`todos.ts`). */
export function issueDetailOf(detail: IssueDetail | null | undefined, project: DetailProject | null, taskKey: string): IssueDetail | null {
  if (!project?.device_id || !detail) return null;
  return detail.workspace_id === project.id && detail.device_id === project.device_id && detail.task_key === taskKey ? detail : null;
}

type Answer = { of: string; changedAt: number | null; detail: IssueDetail };

/**
 * One item's detail. The core answers in one slot every window shares, so a
 * reader keeps the answer it got: another item's read takes the slot and not
 * the words from this one. It asks while it holds no answer as new as its
 * item (`changedAt`, the item's `updated_at_unix_ms`) and the slot is not its
 * own: at first, once the read that took the slot is over, and once the
 * connection is back. A reader with its answer never asks, so two readers
 * never take the slot from each other in turn.
 *
 * `current` says the answer is the item as it is now. While the slot is this
 * item's it always is: the core puts each edit's parts there.
 */
export function useIssueDetail(actions: Actions, project: DetailProject | null, taskKey: string, changedAt: number | null): { detail: IssueDetail | null; current: boolean } {
  const workspaceId = project?.id;
  const deviceId = project?.device_id;
  const of = JSON.stringify([deviceId, workspaceId, taskKey]);
  const slot = useShellStore((state) => state.rest?.issue_work?.detail ?? null);
  const live = useShellStore((state) => state.connection === "live");
  const mine = issueDetailOf(slot, project, taskKey);
  const [held, setHeld] = useState<Answer | null>(null);
  const kept = held?.of === of ? held : null;
  if (mine && mine.phase !== "reading" && (kept?.detail !== mine || kept.changedAt !== changedAt)) setHeld({ of, changedAt, detail: mine });
  const current = mine !== null || (kept !== null && kept.changedAt === changedAt);
  const taken = slot?.phase === "reading";
  useEffect(() => {
    if (current || taken || !live || workspaceId === undefined || !deviceId) return;
    actions.requestIssueDetail(workspaceId, taskKey);
  }, [actions, workspaceId, deviceId, taskKey, current, taken, live, slot]);
  return { detail: mine && (mine.phase !== "reading" || kept?.detail.phase !== "ready") ? mine : (kept?.detail ?? null), current };
}
