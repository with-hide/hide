// A session open as a tab of a desk beside the session or the mission it was pressed in (operator decision 2026-12-15;
// docs/ui-behavior/views.md, A session as a View). The core keeps the tab's session by the terminal it runs in and keeps
// that current (`session_cards.rs`); this finds the pane that terminal is in now, and tells when that pane is already
// drawn in an Agent tab, since one pane has one terminal and shows in one place.

import { areasOf, findArea } from "./areaLayout";
import { drawnPair } from "./pairView";
import { agentsByPane, allAgents } from "./paneAgents";
import { sessionOfAgent } from "./sessionWork";
import { catalogWorkspaces, frontCheckout, frontTabs, type AgentRow, type DetailItem, type PaneRow, type SnapshotRest, type Tab } from "./snapshot";
import type { KeyboardOwner } from "./viewFocus";
import { workspaceViewOf } from "./workspace";

export type SessionItem = Extract<DetailItem, { kind: "session" }>;

/** Every pane the catalog lists, this machine's and the connected devices'. */
function panesOf(rest: SnapshotRest | null): PaneRow[] {
  return catalogWorkspaces(rest).flatMap((workspace) => workspace.checkouts).flatMap((checkout) => checkout.tabs).flatMap((tab) => tab.panes);
}

/** The session of `paneId` as a tab names it; null for a pane the catalog does not list, or with no terminal of its own yet. */
export function sessionItemOf(rest: SnapshotRest | null, agents: AgentRow[], paneId: string): SessionItem | null {
  const pane = panesOf(rest).find((row) => row.id === paneId);
  if (!pane?.terminal_id) return null;
  const agent = agentsByPane(allAgents(agents, rest?.status?.remote)).get(paneId);
  const session = agent ? sessionOfAgent(agent) : null;
  return { kind: "session", device_id: pane.device_id, terminal_id: pane.terminal_id, ...(session ? { session } : {}) };
}

/** The pane a session's tab shows: the one its terminal is in now; null while no catalog lists it (a device away, a launch, a session asleep with no pane). */
export function sessionPane(rest: SnapshotRest | null, item: SessionItem): PaneRow | null {
  return panesOf(rest).find((row) => row.terminal_id === item.terminal_id && row.device_id === item.device_id) ?? null;
}

/**
 * Whether `paneId` is in an Agent tab on screen, so it is gone to rather than opened beside: in the tab an Agent area
 * shows, but for the panes focus mode took out of sight to draw one of them.
 */
export function paneInShownTab(rest: SnapshotRest | null, paneId: string): boolean {
  const view = workspaceViewOf(rest);
  const pair = drawnPair(view);
  if (pair?.pane_id === paneId) return true;
  return shownTabs(rest).some((tab) => tab.id !== pair?.tab_id && tab.panes.some((pane) => pane.id === paneId));
}

/** The Agent tabs on screen: the one each Agent area shows, or the one a device shows that has no areas of its own. */
function shownTabs(rest: SnapshotRest | null): Tab[] {
  const view = workspaceViewOf(rest);
  const layout = view?.agent_layout;
  const ids = new Set(layout ? areasOf(layout.root).map((area) => layout.canvases[area.id] ?? area.active) : [view?.tray.tab_id ?? null]);
  return frontTabs(rest).filter((tab) => tab.id !== null && ids.has(tab.id));
}

/** The pane of the session's tab in front of the View area the keyboard is in, whose chords (⌘J, ⌘F, the text size) act on it; null anywhere else. */
export function keyboardSession(rest: SnapshotRest | null, owner: KeyboardOwner): string | null {
  if (owner.kind !== "view" || owner.workspace !== frontCheckout(rest)?.id) return null;
  const layout = workspaceViewOf(rest)?.layout;
  const area = layout ? findArea(layout.root, owner.areaId) : null;
  const card = area?.displays.find((display) => display.id === area.active)?.card;
  if (card?.kind !== "session") return null;
  const pane = sessionPane(rest, card);
  return pane && !paneInShownTab(rest, pane.id) ? pane.id : null;
}
