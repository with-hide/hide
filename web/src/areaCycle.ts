// The focused-area cycle. In a View area it narrows the page MRU to the tabs
// that one drawn area's strip shows (in focus mode, the left pane's); in a
// Hide Bot thread, to that thread's items (its conversation, the sessions
// opened at its left and its desk's tabs); everywhere else it walks every place the operator has been:
// the agent panes the keyboard has been in across devices, projects and
// checkouts, the missions and automations whose detail was in front, and
// Desk (issue 301). No committed selection lives here.
import { areaFrame } from "./areaFrames";
import { activeDisplay, areasOf, findArea } from "./areaLayout";
import { ENDED_JOB_STATES, laneCards, livePane } from "./desk";
import { botOf } from "./deskBots";
import { DESK_SCREEN, deskViewOf } from "./deskDesk";
import { rightSide, type DeskRoomWindow } from "./deskRoom";
import { threadRow } from "./deskThreads";
import { translate } from "./i18n/client";
import { displayLabel, displaySurface, observeThreadItem, panelItem, paneItem, paneKey, paneOfKey, placeItem, placeKey, recentEntries, recentPlaces, recentThreadItems, tabSurface, threadItemKey, threadViewKey, type CycleItem, type Surface } from "./recent";
import { frontCheckout, type RecentPlace, type SnapshotRest } from "./snapshot";
import { focusedPaneOf, useShellStore } from "./store";
import { listKey } from "./threadList";
import { deskOnScreen, drawnPair, stripDisplays } from "./pairView";
import { workspaceKey } from "./viewLayout";
import { workspaceViewOf } from "./workspace";
import { useUiStore, type Cycle } from "./ui";
import { keyboardCommandOwner, keyboardDeskPlace, keyboardOwner, type KeyboardOwner } from "./viewFocus";

export type CycleScope = { deviceId: string; checkoutId: string; path: string; kind: "agent" | "view"; areaId: string };

/** The owner must belong to the front checkout and an area actually drawn. */
export function focusedCycleScope(rest: SnapshotRest | null, owner: KeyboardOwner = keyboardOwner()): CycleScope | null {
  const checkout = frontCheckout(rest);
  if (!checkout || owner.kind === "none" || owner.kind === "tool" || owner.workspace !== checkout.id || (useUiStore.getState().screen?.kind !== "workspace" || useUiStore.getState().overviewOpen)) return null;
  const kind = owner.kind === "view" ? "view" : "agent";
  const frame = areaFrame(kind);
  if (!frame || frame.workspace.path !== checkout.path) return null;
  let areaId = owner.kind === "view" || owner.kind === "agent" ? owner.areaId : undefined;
  if (owner.kind === "pane") {
    areaId = areasOf(frame.layout.root).find((area) => {
      // A delegated canvas is not a member of the area's normal tab strip.
      const shown = kind === "agent" ? areaFrame("agent")?.layout.canvases[area.id] ?? area.active : area.active;
      return area.displays.some((item) => item.id === shown) && checkout.tabs.find((tab) => tab.id === shown)?.panes.some((pane) => pane.id === owner.paneId);
    })?.id;
  }
  if (!areaId || !frame.geometry.areas.some((area) => area.id === areaId)) return null;
  return { deviceId: frame.workspace.device_id, checkoutId: checkout.id, path: checkout.path, kind, areaId };
}

/** Null means the originating scope disappeared, never permission to widen it. */
export function scopedSurfaces(rest: SnapshotRest | null, scope: CycleScope): { surfaces: Surface[]; active: string | null } | null {
  const checkout = frontCheckout(rest);
  const frame = areaFrame(scope.kind);
  if (!checkout || checkout.id !== scope.checkoutId || checkout.path !== scope.path || !frame || frame.workspace.device_id !== scope.deviceId || frame.workspace.path !== scope.path || (useUiStore.getState().screen?.kind !== "workspace" || useUiStore.getState().overviewOpen)) return null;
  const view = workspaceViewOf(rest);
  if (!view || view.device_id !== scope.deviceId || view.path !== scope.path || (scope.kind === "view" && !deskOnScreen(view))) return null;
  const layout = scope.kind === "view" ? view.layout : (view.agent_layout ?? frame.layout);
  if (!layout) return null;
  const area = findArea(layout.root, scope.areaId);
  if (!area || !frame.geometry.areas.some((box) => box.id === scope.areaId)) return null;
  const surfaces = scope.kind === "agent"
    ? area.displays.filter((item) => checkout.tabs.some((tab) => tab.id === item.id)).map((item) => tabSurface(checkout, item.id, scope.deviceId))
    : stripDisplays(drawnPair(view), area).map((item) => displaySurface(checkout, item as import("./snapshot").ViewDisplaySnapshot, scope.deviceId));
  return { surfaces, active: area.active };
}

export function focusedSurface(rest: SnapshotRest | null, scope: CycleScope | null): Surface | null {
  const membership = scope && scopedSurfaces(rest, scope);
  return membership ? membership.surfaces.find((surface) => surface.id === membership.active) ?? null : null;
}

/** The View area cycle: that area's tabs, most recent first, then the ones never visited. */
export function areaCycle(rest: SnapshotRest | null, owner?: KeyboardOwner): Cycle | null {
  const scope = focusedCycleScope(rest, owner);
  const membership = scope?.kind === "view" ? scopedSurfaces(rest, scope) : null;
  if (!scope || !membership || membership.surfaces.length < 2) return null;
  const current = membership.surfaces.find((surface) => surface.id === membership.active);
  if (!current) return null;
  const known = new Map(membership.surfaces.map((surface) => [surface.key, surface]));
  const order = [current, ...recentEntries().flatMap((entry) => {
    const surface = known.get(entry.key);
    return surface && surface.key !== current.key ? [surface] : [];
  })];
  const ordered = new Set(order.map((surface) => surface.key));
  order.push(...membership.surfaces.filter((surface) => !ordered.has(surface.key)));
  const items = order.map((surface) => panelItem(rest, surface)).filter((item): item is CycleItem => item !== null);
  return items.length > 1 ? { kind: "area", scope, originKey: current.key, items, index: 0 } : null;
}

/**
 * Where the keyboard is while the front Workspace's Agent area holds it: the
 * pane it is in, or for a tab bar the pane the core focused in the tab that
 * area shows. Null when the keyboard is anywhere else. Only a tab an Agent
 * area draws counts, its normal one or a delegated child's canvas, so a pane
 * whose terminal went away with its tab is not where the keyboard is.
 */
export function agentOrigin(rest: SnapshotRest | null, owner: KeyboardOwner = keyboardOwner()): { paneId: string | null } | null {
  const checkout = frontCheckout(rest);
  const frame = areaFrame("agent");
  if (!rest || !checkout || !frame || frame.workspace.path !== checkout.path || (owner.kind !== "pane" && owner.kind !== "agent") || owner.workspace !== checkout.id || (useUiStore.getState().screen?.kind !== "workspace" || useUiStore.getState().overviewOpen)) return null;
  const drawn = new Set(areasOf(frame.layout.root).map((area) => frame.layout.canvases[area.id] ?? area.active));
  const holds = (paneId: string | null | undefined, tabId?: string | null) =>
    paneId && checkout.tabs.some((tab) => tab.id !== null && drawn.has(tab.id) && (tabId === undefined || tab.id === tabId) && tab.panes.some((pane) => pane.id === paneId)) ? paneId : null;
  if (owner.kind === "pane") return holds(owner.paneId) ? { paneId: owner.paneId } : null;
  const tabId = focusedSurface(rest, focusedCycleScope(rest, owner))?.id ?? checkout.active_tab_id;
  return { paneId: holds(focusedPaneOf(rest), tabId) };
}

/**
 * The place the operator is on now, as the recent place order names it: the
 * pane the keyboard is in while the front Workspace's Agent area holds it,
 * the mission or automation whose detail the screen shows, or the bot's room in Desk.
 * Null anywhere else: a list (the Overview, the mission or automation table,
 * an automation's form), a View area, the Overview over any screen.
 */
export function placeOrigin(rest: SnapshotRest | null, owner: KeyboardOwner = keyboardOwner()): RecentPlace | null {
  const ui = useUiStore.getState();
  if (ui.overviewOpen) return null;
  switch (ui.screen?.kind) {
    case "workspace": {
      const paneId = agentOrigin(rest, owner)?.paneId;
      return paneId ? { kind: "pane", pane_id: paneId } : null;
    }
    case "missions":
      return ui.missions.selected !== null ? { kind: "mission", mission_id: ui.missions.selected } : null;
    case "automations":
      return ui.automations.selected !== null && ui.automations.form === null ? { kind: "automation", automation_id: ui.automations.selected } : null;
    case "desk":
      return { kind: "desk", bot: ui.deskRoom.bot };
    default:
      return null;
  }
}

/**
 * The recent place cycle: the place in use, then every place the operator
 * has been, most recent first: an agent pane on any device, project or
 * checkout, a mission, an automation, a bot's room in Desk. When the place in use is no row
 * (a pane running no agent) or the operator is on no place (a list, the
 * sidebar, Settings), the first chord lands on the most recent place, so the
 * cycle starts before it. Only View ownership on the Workspace excludes this
 * list; there the View area cycle walks that area's tabs.
 */
export function placeCycle(rest: SnapshotRest | null, owner: KeyboardOwner = keyboardOwner()): Cycle | null {
  if (owner.kind === "view" && useUiStore.getState().screen?.kind === "workspace" && !useUiStore.getState().overviewOpen) return null;
  const origin = placeOrigin(rest, owner);
  const originKey = origin ? placeKey(origin) : undefined;
  const places = [...(origin ? [origin] : []), ...recentPlaces(rest).filter((place) => placeKey(place) !== originKey)];
  const items = places.map((place) => placeItem(rest, place)).filter((item): item is CycleItem => item !== null);
  const atOrigin = items[0] !== undefined && items[0].key === originKey;
  if (items.length < (atOrigin ? 2 : 1)) return null;
  return { kind: "places", originKey, items, index: atOrigin ? 0 : -1 };
}

/**
 * The Hide Bot thread the keyboard is in (operator decision 2026-12-10): the thread standing at the room's right, with
 * the keyboard in it or in the room's left, which is that thread's (a session opened there, its desk's tabs, its
 * list). There the recent chord walks that thread's items alone, as focus mode keeps it to one pane's files; from
 * Desk's chat, the sidebar or anywhere else it walks the places, of which the bot's room, with its thread, is one.
 */
export type ThreadScope = { bot: string; thread: number };

export function threadScope(): ThreadScope | null {
  const room = useUiStore.getState().deskRoom;
  const place = keyboardDeskPlace();
  if (!threadStanding(room) || room.thread === null) return null;
  return place === "side" || (place === "left" && room.left !== null) ? { bot: room.bot, thread: room.thread } : null;
}

/** Whether the room in front shows `scope`'s thread at its right, on Desk's screen of this window, nothing over it. */
function threadStanding(room = useUiStore.getState().deskRoom, scope?: ThreadScope): boolean {
  const ui = useUiStore.getState();
  if (ui.overviewOpen || ui.remoteScreen !== null || ui.screen?.kind !== "desk") return false;
  if (room.thread === null || rightSide(room, false) !== "thread") return false;
  return !scope || (room.thread === scope.thread && room.bot === scope.bot);
}

/**
 * The item of `scope` in use: with the keyboard at the right, its conversation; at the left, the session there, else
 * the tab its desk shows where the keyboard is. None while the left shows 볼 것 all or a desk with no tab.
 */
export function threadOrigin(rest: SnapshotRest | null, scope: ThreadScope, owner: KeyboardOwner = keyboardOwner()): string | null {
  if (keyboardDeskPlace() === "side") return threadItemKey(scope.thread);
  const left = useUiStore.getState().deskRoom.left;
  if (!left || left.views) return null;
  if (left.session) return paneKey(left.session.pane);
  const view = deskViewOf(rest, scope.thread);
  if (!view) return null;
  const area = owner.kind === "view" && owner.workspace === DESK_SCREEN ? findArea(view.layout.root, owner.areaId) : null;
  const shown = area?.active ?? activeDisplay(view.layout)?.display.id ?? null;
  return shown ? threadViewKey(view.path, shown) : null;
}

/** Records the item of the thread the keyboard is in as the one in use, which moves it to the front of the thread's order. */
export function observeThreadVisit(rest: SnapshotRest | null, owner: KeyboardOwner = keyboardCommandOwner()): void {
  const scope = threadScope();
  const key = scope ? threadOrigin(rest, scope, owner) : null;
  if (scope && key) observeThreadItem(scope.thread, key);
}

/**
 * A move of the room is a visit of the thread's order there: a session opened at a thread's left, or another thread at
 * the right. A session giving way to the desk is not: the desk shows the tab an open asked for only once the core brings
 * it in front, so the tab it shows until then was never used; the keyboard landing in the new tab is its visit.
 */
export function observeThreadRoom(rest: SnapshotRest | null, room: DeskRoomWindow, previous: DeskRoomWindow): void {
  const opened = room.left?.session && room.left.session.pane !== previous.left?.session?.pane;
  if (room.thread !== previous.thread || opened) observeThreadVisit(rest);
}

/** A session's key as the thread's order keeps it, the pane it runs in now once it moved (`desk_jobs.moved`); any other key as it is. */
function liveKey(key: string): string {
  const pane = paneOfKey(key);
  return pane === null ? key : paneKey(livePane(useShellStore.getState().deskJobs?.moved, pane));
}

/**
 * The items of `scope` the thread cycle can go to, by key: the conversation; each session opened at its left that a
 * row, a card or a record still names, unless `×` cleared its ended line from the list; and every tab of its desk.
 */
export function threadItems(rest: SnapshotRest | null, scope: ThreadScope): Map<string, CycleItem> {
  const state = useShellStore.getState();
  const room = useUiStore.getState().deskRoom;
  const items = new Map<string, CycleItem>();
  const row = threadRow(scope.thread, state.deskThreads);
  const conversation = threadItemKey(scope.thread);
  items.set(conversation, { key: conversation, title: row?.title || `#${scope.thread}`, detail: { kind: "thread", unread: row?.unread ?? false, bot: botOf(state.desk, scope.bot) }, kind: "thread", chip: null, agent: null, target: { kind: "thread", item: { kind: "conversation" } } });
  const opened = [...recentThreadItems(scope.thread), ...(room.left?.session ? [paneKey(room.left.session.pane)] : [])];
  for (const key of opened.map(liveKey)) {
    const pane = paneOfKey(key);
    if (items.has(key) || pane === null) continue;
    const item = threadSessionItem(rest, pane, room.left?.cleared ?? []);
    if (item) items.set(key, item);
  }
  const view = deskViewOf(rest, scope.thread);
  for (const display of view ? areasOf(view.layout.root).flatMap((area) => area.displays) : []) {
    const key = threadViewKey(view!.path, display.id);
    items.set(key, { key, title: displayLabel(display), detail: { kind: "view", surface: display.kind }, kind: display.kind, chip: null, agent: null, target: { kind: "thread", item: { kind: "view", displayId: display.id } } });
  }
  return items;
}

/**
 * A session of the thread as its row says it: a live one as the place cycle's Agent pane row, with its status mark;
 * one whose agent ended by its card's or its record's title, `끝남` beneath it, as its line in the list reads.
 */
function threadSessionItem(rest: SnapshotRest | null, pane: string, cleared: readonly string[]): CycleItem | null {
  const target = { kind: "thread", item: { kind: "session", pane } } as const;
  const live = paneItem(rest, pane);
  if (live) return { ...live, target };
  const jobs = useShellStore.getState().deskJobs;
  const card = laneCards(jobs).find((one) => one.pane_id === pane) ?? null;
  const record = jobs?.records.find((one) => one.pane_id === pane) ?? null;
  if (!card && !record) return null;
  const ended = record !== null || ENDED_JOB_STATES.has(card!.state);
  if (ended && cleared.includes(listKey({ session: pane }))) return null;
  return { key: paneKey(pane), title: card?.title ?? record!.title, detail: { kind: "text", text: ended ? translate("desk.job.done") : "" }, kind: "engine", chip: null, agent: null, target };
}

/**
 * The thread cycle: the item in use, then the thread's items in the order they were used, then the ones never used
 * (the conversation, the desk's tabs) in the desk's order. With no item in use (볼 것 all at the left) the first chord
 * lands on the one used last, so the cycle starts before it. Null when there is nowhere to go; the caller never widens
 * it to the places, as a focused View area never does.
 */
export function threadCycle(rest: SnapshotRest | null, scope: ThreadScope, owner: KeyboardOwner = keyboardOwner()): Cycle | null {
  const members = threadItems(rest, scope);
  const originKey = threadOrigin(rest, scope, owner);
  const origin = originKey === null ? undefined : members.get(liveKey(originKey));
  const order = origin ? [origin] : [];
  const placed = new Set(order.map((item) => item.key));
  for (const key of recentThreadItems(scope.thread)) {
    const item = members.get(liveKey(key));
    if (!item || placed.has(item.key)) continue;
    placed.add(item.key);
    order.push(item);
  }
  order.push(...[...members.values()].filter((item) => !placed.has(item.key)));
  if (order.length < (origin ? 2 : 1)) return null;
  return { kind: "thread", thread: scope, originKey: origin?.key, items: order, index: origin ? 0 : -1 };
}

/** The keys a held thread cycle can still go to; null once its thread no longer stands at the room's right. */
export function threadMembers(rest: SnapshotRest | null, scope: ThreadScope): Set<string> | null {
  return threadStanding(undefined, scope) ? new Set(threadItems(rest, scope).keys()) : null;
}

/** Whether a native page holding the keyboard is a tab of the desk of the thread the keyboard is in, so its chord walks that thread. */
export function threadPage(rest: SnapshotRest | null, workspace: string, displayId: string): boolean {
  const scope = threadScope();
  const view = scope ? deskViewOf(rest, scope.thread) : null;
  return view !== null && workspaceKey(view) === workspace && areasOf(view.layout.root).some((area) => area.displays.some((display) => display.id === displayId));
}
