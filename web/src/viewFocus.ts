// Page-local keyboard ownership and measured View geometry. Focus is recorded
// when it changes, never inferred from document.activeElement at chord time.

import { useSyncExternalStore } from "react";
import { locateDisplay, workspaceKey } from "./viewLayout";
import { browserBridge } from "./host";
import { remoteBridge } from "./remoteView";
import { frontCheckout } from "./snapshot";
import { useShellStore } from "./store";
import { areaFrame, noteAreaFrame, type DrawnViews } from "./areaFrames";
import { deskOnScreen } from "./pairView";
import { workspaceViewOf } from "./workspace";
import { DESK_SCREEN } from "./deskDesk";

export type KeyboardOwner =
  | { kind: "view"; workspace: string; areaId: string }
  | { kind: "pane"; workspace: string; paneId: string }
  | { kind: "tool"; workspace: string }
  | { kind: "agent"; workspace: string; areaId?: string }
  | { kind: "none" };

/** Which side of Hide Bot's split room currently holds the keyboard, or `none` outside both sides. */
export type DeskFocusSide = "centre" | "side" | "none";

const NO_OWNER: KeyboardOwner = { kind: "none" };
let owner: KeyboardOwner = NO_OWNER;
let deskSide: DeskFocusSide = "none";
let inputRevision = 0;
let windowActive = true;
let returningFocus = false;
export function keyboardInputRevision(): number { return inputRevision; }
/**
 * Whether this window holds the operator's keyboard: the desktop host's
 * report, or a browser tab's own focus, which is read now because a tab
 * that never held focus has sent no blur to correct `windowActive`. Another
 * machine's page in a desktop tile hears its own tile's keyboard, never the
 * window's (`docs/adr/0063-a-paired-view-is-the-operator.md`).
 */
export function windowIsActive(): boolean { return browserBridge() ? windowActive : windowActive && document.hasFocus(); }
/**
 * Whether the operator looks at this page: it holds the keyboard and its
 * document is shown. The one rule the page reads for that, so what it marks
 * read itself (a Desk card) and what it tells the core (`keyboardScreen`) agree.
 */
export function pageLooked(): boolean { return windowIsActive() && document.visibilityState === "visible"; }
/** A layer returning borrowed focus is not a new input choice by the operator. */
export function returnKeyboardFocus(restore: () => void): void {
  const previous = returningFocus;
  returningFocus = true;
  try { restore(); } finally { returningFocus = previous; }
}
function visibleOwner(): KeyboardOwner { return windowActive ? owner : NO_OWNER; }
function visibleDeskSide(): DeskFocusSide { return windowActive ? deskSide : "none"; }
const listeners = new Set<() => void>();
let commandOwner: KeyboardOwner = owner;
export function subscribeKeyboardOwner(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
export function useKeyboardOwner(): KeyboardOwner {
  return useSyncExternalStore(subscribeKeyboardOwner, visibleOwner, visibleOwner);
}
export function useDeskFocusSide(): DeskFocusSide {
  return useSyncExternalStore(subscribeKeyboardOwner, visibleDeskSide, visibleDeskSide);
}
export function deskFocusSide(): DeskFocusSide { return deskSide; }
export function noteDeskFocusSide(next: DeskFocusSide): void { publishDeskFocusSide(next); }
function publishDeskFocusSide(next: DeskFocusSide): void {
  if (deskSide === next) return;
  deskSide = next;
  for (const listener of listeners) listener();
}
export function keyboardCommandOwner(): KeyboardOwner { return commandOwner; }

/**
 * Whether the keyboard was put last in Hide Bot's room's left (a session, the desk's tabs, a thread's list or file
 * tree), the one part of the room the recent chord walks on its own (`threadScope` in `areaCycle.ts`). Recorded as the
 * owner is, so the keyboard falling to the page when what held it goes away (a session at the left giving way to a
 * file) leaves it where it was.
 */
let inDeskLeft = false;
export function keyboardInDeskLeft(): boolean { return inDeskLeft; }
/**
 * The shell moved the keyboard into the room's left (a thread cycle's commit on a session or a tab): it leaves the
 * element that held it, and what the left shows takes it once it stands, a terminal or a page; a session with nothing
 * to type into (ended, asleep) leaves it on the page, still in the left.
 */
export function moveKeyboardToDeskLeft(): void {
  const held = typeof document === "undefined" ? null : document.activeElement;
  if (held instanceof HTMLElement && held !== document.body) held.blur();
  inDeskLeft = true;
}
// The shell element a native page took the keyboard from. To deliver a menu
// command pressed in a page, the host hands the keyboard back to the shell,
// and the browser announces focus on that element again; that is not the
// operator moving the keyboard, so the page stays the owner until the
// command has run (`noteCommandDelivered`) or the operator moves.
let handedBack: Element | null = null;

export function noteKeyboardOwner(next: KeyboardOwner): void {
  commandOwner = next;
  publishKeyboardOwner(next);
}

function publishKeyboardOwner(next: KeyboardOwner): void {
  if (JSON.stringify(owner) === JSON.stringify(next)) return;
  owner = next;
  for (const listener of listeners) listener();
}

export function keyboardOwner(): KeyboardOwner {
  return owner;
}

/** The region an element belongs to, or null while a menu borrows the keyboard from its invoker. */
function ownerOf(target: Element | null): KeyboardOwner | null {
  if (target?.closest('[role="menu"]')) return { kind: "none" };
  const workspace = target?.closest<HTMLElement>("[data-workspace-screen]")?.dataset.workspaceScreen;
  if (!target || !workspace) return { kind: "none" };
  // The viewing column holds the View areas inside the lane, so an area is
  // asked first, a card tab's body included; the tool column (its header, its
  // tool) and the file tree in the viewing column's list column (`data-lane`,
  // mission-152) are the tool's (PRD lane-two-columns B13, B16; PRD
  // lane-desk-pair-view D-13).
  const areaId = target.closest<HTMLElement>("[data-view-area-id]")?.dataset.viewAreaId;
  // A session's terminal in a View tab takes its keys in a textarea of its own, which is the View's body.
  if (areaId && !target.closest("[data-terminal-host]") && target.closest('input, textarea, [data-browser-toolbar], [data-document-header], [data-view-feedback-row]')) return { kind: "tool", workspace };
  const lane = target.closest<HTMLElement>("[data-lane]")?.dataset.lane;
  const agentArea = target.closest<HTMLElement>("[data-agent-area-id]")?.dataset.agentAreaId;
  const paneId = target.closest<HTMLElement>("[data-pane-view]")?.dataset.paneView;
  return areaId ? { kind: "view", workspace, areaId }
    : lane ? { kind: "tool", workspace }
    : paneId ? { kind: "pane", workspace, paneId }
    : agentArea ? { kind: "agent", workspace, areaId: agentArea }
    : target.closest("[data-agent-areas]") ? { kind: "agent", workspace }
    : { kind: "none" };
}

// A View's address/path controls suppress its canvas emphasis while retaining
// the containing View as the target of View commands such as Close and New tab.
function commandOwnerOf(target: Element | null): KeyboardOwner {
  const visual = ownerOf(target) ?? owner;
  const area = target?.closest<HTMLElement>("[data-view-area-id]");
  return visual.kind === "tool" && area?.dataset.viewAreaId
    ? { kind: "view", workspace: visual.workspace, areaId: area.dataset.viewAreaId }
    : visual;
}

/** Which side of Hide Bot's room `target` belongs to, or `none` outside both sides or while a layer holds focus. */
function deskSideOf(target: Element | null): DeskFocusSide {
  if (!target || typeof target.closest !== "function") return "none";
  if (target.closest('[role="menu"], [data-palette], [role="dialog"]')) return "none";
  if (target.closest('[data-desk-tab-panel="left"]')) return "none";
  if (target.closest("[data-desk-chat-column]")) return "centre";
  if (target.closest("[data-desk-session-panel]")) return "side";
  return "none";
}

/**
 * A menu command the host delivered has run. When it was pressed in a native
 * page, the keyboard is the shell's again, so the owner follows the element
 * holding it, and the next chord acts where the operator now types.
 */
export function noteCommandDelivered(): void {
  if (!handedBack) return;
  handedBack = null;
  publishDeskFocusSide(deskSideOf(document.activeElement));
  publishKeyboardOwner(ownerOf(document.activeElement) ?? owner);
  commandOwner = commandOwnerOf(document.activeElement);
}

/** One bounded value per page; no core events or per-key DOM reads. */
export function installKeyboardOwner(): () => void {
  // A desktop tile's page holds no keyboard until the tile takes it; its
  // host tells each new document that, and each move, after (ADR 0063).
  windowActive = !remoteBridge()?.browser;
  if (typeof document !== "undefined") publishDeskFocusSide(deskSideOf(document.activeElement));
  const record = (event: Event) => {
    const target = event.target instanceof Element ? event.target : null;
    if (event.type === "focusin" && target !== null && target === handedBack) return;
    // A press on a control that leaves the keyboard where it was (the
    // sidebar's switch) is not the operator moving the keyboard.
    if (event.type === "pointerdown" && target?.closest("[data-keyboard-stays]")) return;
    // A secondary press opens commands for another View without choosing it
    // as the input owner. The menu returns the input it borrowed afterwards.
    if (event.type === "pointerdown" && (event as PointerEvent).button !== 0) return;
    if (!returningFocus) inputRevision++;
    handedBack = null;
    if (!target?.closest('[data-palette], [role="menu"]')) {
      commandOwner = commandOwnerOf(target);
      inDeskLeft = target?.closest('[data-desk-tab-panel="left"]') != null;
    }
    publishDeskFocusSide(deskSideOf(target));
    publishKeyboardOwner(ownerOf(target) ?? owner);
  };
  // Native browser pages are outside the renderer DOM. Their host reports
  // the same ownership transition when the operator enters a page.
  const unsubscribeBrowser = browserBridge()?.onEvent((event) => {
    if (event.kind === "window-focus") {
      if (windowActive !== event.focused) {
        windowActive = event.focused;
        inputRevision++;
        for (const listener of listeners) listener();
      }
      return;
    }
    if (event.kind !== "focus") return;
    const rest = useShellStore.getState().rest;
    // A page of Desk's own desk takes the keyboard for Desk's room (PRD desk-own-desk B6).
    const desk = rest?.desk_view ?? null;
    const onDesk = desk !== null && areaFrame("view") !== null && workspaceKey(desk) === event.workspace;
    const view = onDesk ? desk : workspaceViewOf(rest);
    const screen = onDesk ? DESK_SCREEN : frontCheckout(rest)?.id;
    if (!view?.layout || !screen || (!onDesk && !deskOnScreen(workspaceViewOf(rest))) || workspaceKey(view) !== event.workspace) return;
    const located = locateDisplay(view.layout.root, event.id);
    if (!located) return;
    inputRevision++;
    const deskInRight = onDesk && typeof document !== "undefined" && typeof document.querySelector === "function" && document.querySelector('[data-desk-session-panel] [data-desk-tab-panel="right"]') !== null;
    inDeskLeft = onDesk && !deskInRight;
    publishDeskFocusSide(deskInRight ? "side" : "none");
    noteKeyboardOwner({ kind: "view", workspace: screen, areaId: located.area.id });
    commandOwner = owner;
    handedBack = document.activeElement !== document.body ? document.activeElement : null;
  });
  window.addEventListener("focusin", record, true);
  window.addEventListener("pointerdown", record, true);
  // Only a browser tab uses DOM window focus. A native page blurs the shell
  // without deactivating its desktop window; the host reports that boundary.
  const browserWindowFocus = () => {
    windowActive = document.hasFocus();
    inputRevision++;
    for (const listener of listeners) listener();
  };
  if (!browserBridge()) {
    window.addEventListener("blur", browserWindowFocus);
    window.addEventListener("focus", browserWindowFocus);
  }
  return () => {
    unsubscribeBrowser?.();
    window.removeEventListener("focusin", record, true);
    window.removeEventListener("pointerdown", record, true);
    window.removeEventListener("blur", browserWindowFocus);
    window.removeEventListener("focus", browserWindowFocus);
    windowActive = true;
    inDeskLeft = false;
    publishDeskFocusSide("none");
    noteKeyboardOwner({ kind: "none" });
    commandOwner = owner;
    handedBack = null;
  };
}

export type CloseShortcutTarget =
  | { kind: "view"; id: string }
  | { kind: "pane"; id: string }
  | { kind: "nothing"; reason: string };

/** Close the keyboard's unit, never fall through to a larger unit. */
export function closeShortcutPolicy(input: {
  owner: KeyboardOwner;
  workspace: string | null;
  displayId: string | null;
  /** The display in front of the focused area is fixed on its desk (`isFixedDisplay`): there is nothing to close. */
  fixed?: boolean;
  paneIds: readonly string[];
}): CloseShortcutTarget {
  const { owner, workspace, displayId, paneIds, fixed = false } = input;
  // A card tab closes like any View tab; the tool column closes nothing (PRD
  // lane-two-columns B13, B16; PRD lane-desk-pair-view D-13).
  if (owner.kind === "none") return { kind: "nothing", reason: "no keyboard owner" };
  if (owner.workspace !== workspace) return { kind: "nothing", reason: "keyboard owner is outside the front Workspace" };
  if (owner.kind === "agent") return { kind: "nothing", reason: "the Agent controls own the keyboard" };
  if (owner.kind === "tool") return { kind: "nothing", reason: "the lane's tool owns the keyboard" };
  if (owner.kind === "view" && fixed) return { kind: "nothing", reason: "the focused View is fixed on its desk" };
  if (owner.kind === "view") return displayId
    ? { kind: "view", id: displayId }
    : { kind: "nothing", reason: "the focused View area has no visible display" };
  return paneIds.includes(owner.paneId)
    ? { kind: "pane", id: owner.paneId }
    : { kind: "nothing", reason: "the focused pane is no longer visible" };
}

export type NewTabTarget =
  | { kind: "view"; areaId: string }
  | { kind: "agent"; areaId: string | null };

/**
 * Open the new tab where the keyboard is: its drawn View area, or the Agent
 * area holding its pane; anything else keeps the Agent active area (null).
 */
export function newTabPolicy(input: {
  owner: KeyboardOwner;
  workspace: string | null;
  viewAreaIds: readonly string[];
  paneAreas: Readonly<Record<string, string>>;
}): NewTabTarget {
  const { owner, workspace, viewAreaIds, paneAreas } = input;
  if (owner.kind === "none" || owner.workspace !== workspace) return { kind: "agent", areaId: null };
  if (owner.kind === "view" && viewAreaIds.includes(owner.areaId)) return { kind: "view", areaId: owner.areaId };
  if (owner.kind === "pane") return { kind: "agent", areaId: paneAreas[owner.paneId] ?? null };
  return { kind: "agent", areaId: null };
}

/**
 * The View areas as they are drawn now: the frame they show (its Workspace
 * and layout, which every View action names and acts on, contract 4.1), and
 * the geometry and token sizes they were measured with.
 */
export type { DrawnViews } from "./areaFrames";

/**
 * The View areas report every draw here as it is committed, and null when
 * they leave the screen, so an action reads the frame the operator sees.
 */
export function noteDrawnViews(views: DrawnViews | null): void {
  noteAreaFrame("view", views);
}

/** What the View areas last drew, or null while none show. */
export function drawnViews(): DrawnViews | null {
  return areaFrame("view");
}

export { focusFromKeyboard, installFocusModality } from "./areaFocus";
