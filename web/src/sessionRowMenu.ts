// One menu for a session's row, wherever a list draws it: the sidebar's
// Agents and project tree rows and the 태스크 list's task and child rows
// (docs/ui-behavior/sidebar.md, Row menus; with-hide/hide-private
// docs/tasks-and-pr-list.md, The sidebar's 태스크 list). Which items a row
// offers and what each one does are decided here once, so the same session
// answers a right-click the same way in every list. `Rename…` is the row's own:
// it turns the row's title into `SessionNameField`.

import type { TFunction } from "i18next";
import type { Actions } from "./actions";
import { agentReference } from "./agentReference";
import { turnWorks } from "./agentRow";
import { archiveOffer } from "./archive";
import type { MenuEntry } from "./components/entry-menu";
import { sessionOfAgent } from "./sessionWork";
import type { AgentRow, SnapshotRest } from "./snapshot";

export type SessionRowMenuId = "record" | "pane" | "pin" | "revisit" | "put_away" | "resolve" | "rename_session" | "copy_reference" | "copy_session_id" | "archive" | "close";

/** What a list knows that its row does not: the keys it binds to the record and the terminal ("" draws none), and whether the row's device answers. */
export type SessionRowPlace = { recordKey: string; paneKey: string; disabled: boolean };

/** 다시 볼 것 on a session: offered only on a root (the core's `star_session` refuses a delegated child), `done` while it wears the ★. */
export type RevisitOffer = "hidden" | "star" | "done";

/** A session the operator owns rather than one another agent delegated: the one that carries 다시 볼 것, 해결 and 세션 보관 for its tree. */
function sessionRoot(agent: AgentRow): boolean {
  return !agent.delegated && !agent.lineage_parent_pane_id;
}

export function revisitOffer(agent: AgentRow | undefined): RevisitOffer {
  if (!agent || !sessionRoot(agent)) return "hidden";
  return agent.revisit?.starred === true ? "done" : "star";
}

/** An ask the operator read and has not answered, not put off with ☆: it rests in 쉬는 중 (operator decision 2026-11-23). */
export function readAsk(agent: AgentRow): boolean {
  return agent.revisit?.read_ask === true && !agent.revisit.starred;
}

/** The core refuses to resolve work that runs or waits, or an approval prompt (`sessions::resolve_refusal`), so the menu does not offer it. */
function resolvable(agent: AgentRow): boolean {
  return !agent.resolved && !turnWorks(agent) && agent.group !== "working" && agent.demand !== "approval";
}

/**
 * The row's menu, in four sections: 기록 보기 and 터미널로 이동; on a root,
 * 고정 or 고정 해제 (with-hide/hide#3587), 다시 볼 것 (PRD revisit-group D-08, B9), 치우기 on a read ask, which puts it
 * away until the agent asks something new (needs-you-cleanup B15), and 해결
 * when the core would take it;
 * `Rename…` and the two copies; on a root 세션 보관, offered and disabled as
 * the pane menu's is, and last 세션 닫기, the row's pane alone through the pane
 * close's confirmation. What needs the row's device is disabled while it does
 * not answer; the record and the copies are read from what this Hide holds.
 */
export function sessionRowItems(agent: AgentRow, rest: SnapshotRest | null, place: SessionRowPlace, t: TFunction<"translation">): MenuEntry<SessionRowMenuId>[] {
  const off = place.disabled ? "" : null;
  const noSession = agent.session_id ? null : t("workspace.unavailable.noSession");
  const revisit = revisitOffer(agent);
  const root = revisit !== "hidden";
  const archive = root ? archiveOffer(rest, agent, t) : { kind: "hidden" as const };
  const sections: MenuEntry<SessionRowMenuId>[][] = [
    [
      { id: "record", icon: "record", label: t("taskLens.menu.record"), unavailable: sessionOfAgent(agent) ? null : "", shortcut: place.recordKey },
      { id: "pane", icon: "terminal", label: t("taskLens.menu.pane"), unavailable: off, shortcut: place.paneKey },
    ],
    [
      ...(root ? [{ id: "pin" as const, icon: "pin" as const, label: t(agent.pinned_at_unix_ms != null ? "workspace.menu.unpin" : "workspace.menu.pin"), unavailable: off }] : []),
      ...(root ? [{ id: "revisit" as const, icon: revisit === "done" ? "unstar" as const : "star" as const, label: t(revisit === "done" ? "taskLens.menu.revisitDone" : "taskLens.menu.revisit"), unavailable: off }] : []),
      ...(root && readAsk(agent) ? [{ id: "put_away" as const, icon: "put_away" as const, label: t("taskLens.menu.putAway"), unavailable: off }] : []),
      ...(root && resolvable(agent) ? [{ id: "resolve" as const, icon: "check" as const, label: t("agentSessions.resolve"), unavailable: off }] : []),
    ],
    [
      { id: "rename_session", icon: "rename", label: t("panes.agent.rename"), unavailable: off ?? noSession },
      { id: "copy_reference", icon: "copy", label: t("panes.menu.copyReference"), unavailable: null },
      { id: "copy_session_id", icon: "id", label: t("workspace.menu.copySession"), unavailable: noSession },
    ],
    [
      ...(archive.kind === "offered" ? [{ id: "archive" as const, icon: "archive" as const, label: t("archive.menu.archive"), unavailable: archive.unavailable }] : []),
      { id: "close", icon: "close", label: t("taskLens.menu.close"), unavailable: off },
    ],
  ];
  return sections.filter((section) => section.length > 0).flatMap((section, index) => section.map((item, at) => (at === 0 && index > 0 ? { ...item, separated: true } : item)));
}

/** What every item but `Rename…` does, the same from every list. */
export function runSessionRowItem(actions: Actions, agent: AgentRow, id: Exclude<SessionRowMenuId, "rename_session">): void {
  const pane = agent.pane_id;
  const session = sessionOfAgent(agent);
  switch (id) {
    case "record":
      if (session) actions.openSessionRecord(session, { pane });
      break;
    case "pane":
      actions.openAgent(pane);
      break;
    case "pin":
      actions.setSessionPinned(pane, agent.pinned_at_unix_ms == null);
      break;
    case "revisit":
      if (revisitOffer(agent) === "done") actions.finishRevisit(pane);
      else actions.starSession(pane);
      break;
    case "put_away":
      actions.finishRevisit(pane);
      break;
    case "resolve":
      actions.resolveSession(pane);
      break;
    case "copy_reference":
      void actions.copyText(agentReference(agent), "agent reference");
      break;
    case "copy_session_id":
      if (agent.session_id) void actions.copyText(agent.session_id, "session id");
      break;
    case "archive":
      actions.archiveSession(pane);
      break;
    case "close":
      actions.closeSession(pane);
      break;
  }
}
