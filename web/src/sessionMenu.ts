import type { TFunction } from "i18next";
import { turnWorks } from "./agentRow";
import type { Actions } from "./actions";
import type { ArchiveOffer } from "./archive";
import type { MenuEntry } from "./components/entry-menu";
import { revisitMenuItem, revisitOffer, starred, type RevisitOffer } from "./components/revisit-mark";
import type { AgentRow } from "./snapshot";

/**
 * What a session's row offers about the session itself, the same in the
 * 태스크 list and in the 프로젝트 list: 기록 보기; on a task's root 다시 볼 것
 * (PRD revisit-group D-08, B9), 치우기 on a read ask (needs-you-cleanup B15)
 * and 해결 where the core would resolve it; and on a root 세션 보관 (PRD
 * session-archive B1). Where the row goes and how it closes stay each list's own.
 */
export type SessionMenuId = "record" | "revisit" | "put_away" | "resolve" | "archive";

export type SessionMenuOffer = {
  /** The row's session has a record to open. */
  record: boolean;
  /** The row's device is not connected: the items that act on the session are drawn disabled. */
  disabled: boolean;
  /** 세션 보관 for the row, from `archiveOffer`; a row that is not a root draws none. */
  archive: ArchiveOffer;
};

/** The session's items in three sections: 기록 보기, then 다시 볼 것 · 치우기 · 해결, then 세션 보관. */
export type SessionMenu = {
  record: MenuEntry<"record">;
  actions: MenuEntry<"revisit" | "put_away" | "resolve">[];
  archive: MenuEntry<"archive"> | null;
};

/** The two session entries the pane and both sidebar lists share. The pane
 * also shows an unavailable archive offer explaining how a child is archived. */
export function sessionManagementItems(revisit: RevisitOffer, archive: ArchiveOffer, t: (key: "taskLens.menu.revisit" | "taskLens.menu.revisitDone" | "archive.menu.archive") => string) {
  return {
    revisit: revisit === "hidden" ? null : revisitMenuItem(revisit, t),
    archive: archive.kind === "hidden" ? null : { id: "archive" as const, icon: "archive" as const, label: t("archive.menu.archive"), unavailable: archive.unavailable },
  };
}

export function sessionMenu(agent: AgentRow, offer: SessionMenuOffer, t: TFunction<"translation">): SessionMenu {
  const off = offer.disabled ? "" : null;
  const actions: MenuEntry<"revisit" | "put_away" | "resolve">[] = [];
  const shared = sessionManagementItems(revisitOffer(agent), offer.archive, (key) => t(key));
  if (shared.revisit) actions.push({ ...shared.revisit, unavailable: off });
  if (shared.revisit && readAsk(agent)) actions.push({ id: "put_away", icon: "put_away", label: t("taskLens.menu.putAway"), unavailable: off });
  if (shared.revisit && sessionResolvable(agent)) actions.push({ id: "resolve", icon: "check", label: t("agentSessions.resolve"), unavailable: off });
  return {
    record: { id: "record", icon: "record", label: t("taskLens.menu.record"), unavailable: offer.record ? null : "" },
    actions: actions.map((item, index) => (index === 0 ? { ...item, separated: true } : item)),
    archive: shared.revisit && shared.archive ? { ...shared.archive, separated: true } : null,
  };
}

/** What choosing one of the session's items does, from either list; `openRecord` is null when the session has no record. */
export function chooseSessionItem(id: SessionMenuId, agent: AgentRow, actions: Actions, openRecord: (() => void) | null): void {
  if (id === "record") return openRecord?.();
  if (id === "revisit") return starred(agent) ? actions.finishRevisit(agent.pane_id) : actions.starSession(agent.pane_id);
  if (id === "put_away") return actions.finishRevisit(agent.pane_id);
  if (id === "resolve") return actions.resolveSession(agent.pane_id);
  return actions.archiveSession(agent.pane_id);
}

/** The core refuses to resolve work that runs or waits, or an approval prompt (`sessions::resolve_refusal`), so no menu offers it. */
export function sessionResolvable(agent: AgentRow): boolean {
  return !agent.resolved && !turnWorks(agent) && agent.group !== "working" && agent.demand !== "approval";
}

/** An ask the operator read and has not answered, not put off with ☆: it rests in 쉬는 중 (operator decision 2026-11-23). */
export function readAsk(agent: AgentRow): boolean {
  return agent.revisit?.read_ask === true && !agent.revisit.starred;
}
