// Browser displays in the desktop app (issue 155). The core owns which
// browser displays exist, their URL and the load stamp; the host owns each
// page and what it says (its address as it navigates, its title, whether it
// can go back); this page owns where each page sits, since only it has the
// geometry.
//
// Everything that moves a page goes through one sync: the front Workspace's
// browser displays, each with the rect its slot occupies now or null. A
// shell overlay (the palette, a menu, a dialog, a popover, the Recent Panels
// or Recent Projects list) that meets a page's rect cannot draw over a
// native view, so the page is hidden in the
// same sync that first sees the overlay, the still taken while the page was
// idle is drawn in its place, and a fresh capture, asked for before that sync
// hides the page, replaces it when it arrives. A shell drag (`shellDrag.ts`)
// does the same to every page while it runs, so its guide or preview draws
// over them and its drop lands in the shell, never in a page.
//
// One page can stand over the front Workspace: the page 모아보기 has open
// whole, which may be another Workspace's. While it does, the sync places it
// alone, the front Workspace's pages wait behind their stills as under any
// layer, and they come back where they were when it goes.

import { create } from "zustand";
import { browserBridge, type BrowserBridge, type BrowserDevicePlacement, type BrowserHostEvent, type BrowserPageState, type BrowserPlacement, type BrowserRect, type BrowserSync } from "./host";
import { isRemoteView } from "./remoteView";
import { SHELL_DRAG_ATTRIBUTES, shellDragging } from "./shellDrag";
import { windowDeviceId } from "./screenMachine";
import { type SnapshotRest, type ViewLayoutSnapshot } from "./snapshot";
import { useShellStore } from "./store";
import { areasOf, workspaceKey, type ViewWorkspace } from "./viewLayout";
import { hasScheme } from "./address";
import { isLocalNetworkHost } from "./loopbackHost";

// --- pure rules ---------------------------------------------------------------

/**
 * A browser display as the host needs it. An outside HTML file names its
 * grant and no address in a window of its machine (PRD outside-path-in-hide);
 * in another machine's screen, whose app holds no grant of this one, it
 * names the address its route serves it at (`outsidePageAddress`).
 */
export type BrowserDisplayRow = { id: string; area_id: string; url: string; load: number; grant?: string };

/** The key the page over the front Workspace is kept under, which no display id is. */
export const OVER_PAGE = "\u0002over";

/**
 * The address another machine's screen knows an outside HTML file's page by,
 * as the core spells it (`ExternalFile::page_address`): its name alone under
 * the folder its route serves as the root, since its path stays with the
 * window that granted it. The screen loads it from that machine's route, as
 * it loads a checkout's file page (docs/BROWSER_DISPLAYS.md, Its outside files).
 */
export function outsidePageAddress(name: string): string {
  return fileUrl(`/${name}`);
}

/** Every browser display of a layout, and every outside HTML file, which is a page too, in tree order; `screen` for another machine's view of this one, which loads only an outside page an agent of that machine opened. */
export function browserDisplays(layout: ViewLayoutSnapshot | null | undefined, screen = false): BrowserDisplayRow[] {
  if (!layout) return [];
  return areasOf(layout.root).flatMap((area) =>
    area.displays.flatMap((display) => {
      if (display.kind === "browser" && display.url) return [{ id: display.id, area_id: area.id, url: display.url, load: display.load ?? 0 }];
      if (display.kind === "external" && display.external?.kind === "html") {
        // A screen loads only a page an agent of its machine opened.
        if (screen && display.external.agent_opened !== true) return [];
        const row = { id: display.id, area_id: area.id, load: display.load ?? 0 };
        return [screen ? { ...row, url: outsidePageAddress(display.external.name) } : { ...row, url: "", grant: display.external.grant }];
      }
      return [];
    }),
  );
}

/**
 * Whether the core's inventory names display `id` of `workspace` (a host
 * key) as an outside HTML file, the one kind it holds no address for: its
 * page's address is the granting window's to know, never the core's.
 */
export function outsideInInventory(inventory: NonNullable<SnapshotRest["browser_views"]> | undefined, workspace: string, id: string): boolean {
  return (inventory ?? []).some((row) => row.view_id === id && workspaceKey(row) === workspace && !row.url);
}

export function intersects(a: BrowserRect, b: BrowserRect): boolean {
  return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

/** The Workspace a host key names; the key is `workspaceKey`'s. */
export function parseWorkspaceKey(key: string): ViewWorkspace | null {
  const at = key.indexOf("\u0000");
  if (at <= 0 || at === key.length - 1) return null;
  return { device_id: key.slice(0, at), path: key.slice(at + 1) };
}

const LOOPBACK = /^(localhost|127(?:\.\d{1,3}){3}|0\.0\.0\.0|\[::1\])(?::\d+)?(?:[/?#]|$)/i;

/**
 * The address a page's Open in default browser hands to the operating
 * system's default browser (issue 2293), or null when it offers none: only a
 * web address, never a `file:` page or another scheme, and not a local-network
 * page of a checkout on another machine than this window's (`isLocalNetworkHost`,
 * the shared link rule), whose network would be this machine's in the
 * default browser.
 */
export function defaultBrowserAddress(address: string, pageDevice: string, windowDevice: string, remoteView = false): string | null {
  let url: URL;
  try {
    url = new URL(address);
  } catch {
    return null;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  if (pageDevice !== windowDevice && isLocalNetworkHost(url.hostname)) return null;
  // In another computer's screen the default browser is the showing
  // window's: that computer's loopback, LAN and local names are not its own.
  if (remoteView && isLocalNetworkHost(url.hostname)) return null;
  return url.href;
}

/**
 * A local file's absolute path as a `file:` URL, escaped the way Chromium
 * writes a file URL's path (plus `%`), which is also the one spelling the
 * daemon writes back after it checks the path.
 */
export function fileUrl(path: string): string {
  const slash = path.startsWith("/") ? "" : "/";
  // eslint-disable-next-line no-control-regex
  return `file://${slash}${path.replace(/[\u0000-\u0020"#%<>?`{}\u007f]|[^\u0000-\u007f]+/gu, encodeURIComponent)}`;
}

/**
 * What the address field's text asks to load, or null for nothing: a URL
 * with a scheme as written, an absolute path as a file, a loopback host over
 * http (a dev server), and any other host over https.
 */
export function addressUrl(input: string): string | null {
  const text = input.trim();
  if (!text) return null;
  if (hasScheme(text)) return text;
  if (text.startsWith("/")) return fileUrl(text);
  if (/\s/.test(text)) return null;
  return `${LOOPBACK.test(text) ? "http" : "https"}://${text}`;
}

/** An address as the toolbar shows it at rest: a web address without its scheme, anything else whole. */
export function addressShown(url: string): string {
  return url.replace(/^https?:\/\//i, "");
}

/** How the host places each display: its rect, whether the page itself shows there, and the device size it lays out at. */
export function placements(rows: BrowserDisplayRow[], rects: ReadonlyMap<string, BrowserRect>, hidden: ReadonlySet<string>, devices: ReadonlyMap<string, BrowserDevicePlacement> = new Map()): BrowserPlacement[] {
  return rows.map((row) => {
    const rect = rects.get(row.id) ?? null;
    const device = devices.get(row.id);
    return { ...row, rect, visible: rect !== null && !hidden.has(row.id), ...(device ? { device } : {}) };
  });
}

// --- page state the host reports -----------------------------------------------

type BrowserStore = {
  /** What each page says, by host key (`hostKey`). */
  pages: Record<string, BrowserPageState>;
  /** Actual debugger attachment, bounded by retained browser inventory; absent means detached. */
  attached: Record<string, true>;
  /** The still drawn in place of a covered page, by display id of the front Workspace; null draws nothing. */
  stills: Record<string, string | null>;
};

export const useBrowserStore = create<BrowserStore>(() => ({ pages: {}, attached: {}, stills: {} }));

export function hostKey(workspace: string, id: string): string {
  return `${workspace}\u0001${id}`;
}

/**
 * `entries` without the keys of `workspace`'s displays it no longer holds,
 * or `entries` itself when none has gone. A closed display's page is closed
 * by the host on the same sync, so what it said is dropped with it.
 */
export function withoutClosed<T>(entries: Readonly<Record<string, T>>, workspace: string, ids: ReadonlySet<string>): Readonly<Record<string, T>> {
  const prefix = hostKey(workspace, "");
  const gone = Object.keys(entries).filter((key) => key.startsWith(prefix) && !ids.has(key.slice(prefix.length)));
  if (gone.length === 0) return entries;
  const kept = { ...entries };
  for (const key of gone) delete kept[key];
  return kept;
}

// --- the idle still -------------------------------------------------------------

/** A page's still and what it was taken of: the page's address and its slot's size in whole points. */
export type CachedStill = { url: string; width: number; height: number; still: string | null };

/** How long a shown page must stay unchanged before its still is taken. */
export const STILL_QUIET_MS = 500;

/** Whether `cached` was taken of what a page at `url` in `rect` shows: a still of another address or size is never drawn. */
export function stillFits(cached: CachedStill | undefined, url: string, rect: BrowserRect): cached is CachedStill {
  return cached !== undefined && cached.url === url && cached.width === Math.round(rect.width) && cached.height === Math.round(rect.height);
}

/**
 * Whether a shown, uncovered, loaded page wants its still taken again: it has
 * none of its address and size, or `stale` says its load just finished or it
 * just came into view. Nothing else asks, so an idle page is not captured
 * again and again.
 */
export function stillWanted(cached: CachedStill | undefined, url: string, rect: BrowserRect, stale: boolean): boolean {
  return stale || !stillFits(cached, url, rect);
}

// --- the sync loop -------------------------------------------------------------

/** The lane, or the files tool under another tool, out of sight. */
const HIDDEN_LANE_SELECTOR = "[data-lane-hidden]";

/** Where a shell layer is drawn; a tooltip is only read and stays under a page. Every layer can move with its anchor, so each is followed every frame. */
const OVERLAY_SELECTOR = [
  "[data-radix-popper-content-wrapper]",
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[data-slot$="-overlay"]',
].join(",");

function isOverlayNode(node: Node): boolean {
  if (node.nodeType !== 1) return false;
  const element = node as Element;
  if (element.matches(OVERLAY_SELECTOR)) return true;
  return element.firstElementChild !== null && element.querySelector(OVERLAY_SELECTOR) !== null;
}

function touchesShellLayer(records: readonly MutationRecord[]): boolean {
  for (const record of records) {
    // Radix portals and the Recent cycle mount as direct children of the body.
    if (record.target === document.body) return true;
    for (const node of record.addedNodes) if (isOverlayNode(node)) return true;
    for (const node of record.removedNodes) if (isOverlayNode(node)) return true;
  }
  return false;
}

/**
 * Watches for shell layers mounting or unmounting anywhere under `document.body`:
 * Radix portals and the Recent cycle mount directly on the body, while inline
 * layers such as the Start panel (`role="dialog"`) and a page note overlay
 * (`data-slot="view-note-overlay"`) mount deeper inside `#root`. Only mutations
 * touching the body's direct children or an element matching `OVERLAY_SELECTOR`
 * schedule `onChange`.
 */
export function watchShellLayers(onChange: () => void, skip?: () => boolean): () => void {
  if (typeof MutationObserver === "undefined" || typeof document === "undefined" || !document.body) {
    return () => undefined;
  }
  const observer = new MutationObserver((records) => {
    if (skip?.()) return;
    if (touchesShellLayer(records)) onChange();
  });
  observer.observe(document.body, { childList: true, subtree: true });
  return () => observer.disconnect?.();
}

/**
 * Where the shell's layers are drawn. For a slot inside a layer, as a page
 * open whole in the Overview's window is, only the layers opened over that
 * one count: a layer opened later stands later in the body.
 */
export function overlayRects(slot: HTMLElement | null = null): { rects: BrowserRect[]; moving: boolean } {
  const rects: BrowserRect[] = [];
  let moving = false;
  const layered = slot?.closest(OVERLAY_SELECTOR) ? slot : null;
  for (const element of document.querySelectorAll<HTMLElement>(OVERLAY_SELECTOR)) {
    if (element.querySelector('[data-slot="tooltip-content"]')) continue;
    if (layered && (element.contains(layered) || !(layered.compareDocumentPosition(element) & Node.DOCUMENT_POSITION_FOLLOWING))) continue;
    const box = element.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0) continue;
    rects.push({ x: box.left, y: box.top, width: box.width, height: box.height });
    moving = true;
  }
  return { rects, moving };
}

type Front = { workspace: string; rows: BrowserDisplayRow[] };
/** The page standing over the front Workspace, and the element it is laid over. */
type Over = { workspace: string; row: BrowserDisplayRow; element: HTMLElement };

class BrowserSyncLoop {
  private front: Front | null = null;
  private over: Over | null = null;
  private retained: BrowserSync["retained"] = [];
  private authorizedScopes: NonNullable<BrowserSync["authorized_scopes"]> = [];
  /** The outside-file grants tabs stand on; null until the shell has the core's tabs. */
  private externalGrants: ExternalNamed | null = null;
  /** Whether `retained` is the core's inventory, which it is not before the first snapshot. */
  private inventoried = false;
  private retainedKeys = new Set<string>();
  /** Each display's slot, the element its page is laid over, with the device size the slot draws it at. */
  private readonly slots = new Map<string, { element: HTMLElement; device: BrowserDevicePlacement | null }>();
  /** Displays hidden behind their still until what covers them is gone. */
  private readonly frozen = new Set<string>();
  /** One still per shown page of the front Workspace. */
  private readonly cache = new Map<string, CachedStill>();
  /** Pages with a capture in flight: at most one each. */
  private readonly capturing = new Set<string>();
  /** Covered pages whose zoom moved while their capture was in flight: they are captured once more when it answers. */
  private readonly recapture = new Set<string>();
  /** Pages whose load just finished or that just came into view. */
  private readonly stale = new Set<string>();
  /** The quiet wait before a page's still is taken, by display id, with what it waits on. */
  private readonly quiet = new Map<string, { taken: string; timer: ReturnType<typeof setTimeout> }>();
  /** Pages whose quiet wait ran out: the next flush takes their still if they still want one. */
  private readonly due = new Map<string, string>();
  /** Whether each page shown last flush was loading, by display id; a page missing here was not shown. */
  private shown = new Map<string, boolean>();
  /** Bumped when the front Workspace changes, so a capture that answers late is dropped. */
  private epoch = 0;
  private visible: BrowserRect[] = [];
  private readonly resize = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => this.schedule());
  private frame = 0;
  private lastSent = "";
  private stopWatch: (() => void) | null = null;
  private focus: { workspace: string; id: string } | null = null;
  private attachmentEpoch: string | undefined;
  private attachmentConnectionWatch: (() => void) | null = null;

  constructor(private readonly bridge: BrowserBridge) {}

  mountAttachments(): () => void {
    this.attachmentConnectionWatch?.();
    this.attachmentEpoch = crypto.randomUUID();
    const unsubscribe = useShellStore.subscribe((current, previous) => {
      if (current.connection === previous.connection) return;
      if (current.connection === "live") {
        this.attachmentEpoch = crypto.randomUUID();
        this.schedule();
      } else {
        clearBrowserAttachments();
      }
    });
    this.attachmentConnectionWatch = unsubscribe;
    this.schedule();
    return () => {
      if (this.attachmentConnectionWatch !== unsubscribe) return;
      unsubscribe();
      this.attachmentConnectionWatch = null;
      this.attachmentEpoch = undefined;
      clearBrowserAttachments();
    };
  }

  noteAttachment(event: Extract<BrowserHostEvent, { kind: "attached" | "gone" }>): void {
    if (event.kind === "attached" && typeof event.attached !== "boolean") return;
    const key = hostKey(event.workspace, event.id);
    const attached = event.kind === "attached" && event.attached;
    if (attached && (useShellStore.getState().connection !== "live" || !this.retainedKeys.has(key))) return;
    useBrowserStore.setState((current) => {
      if (Boolean(current.attached[key]) === attached) return current;
      const next = { ...current.attached };
      if (attached) next[key] = true;
      else delete next[key];
      return { attached: next };
    });
  }

  /**
   * A page whose zoom moved. Covered, as by the zoom popover drawn over it,
   * its still is taken again at once, so the operator sees each step (PRD
   * browser-width-zoom B7); the host captures a page it hides for an overlay
   * of the front Workspace.
   */
  zoomMoved(workspace: string, id: string): void {
    if (this.isOver(workspace, id)) {
      this.stale.add(OVER_PAGE);
      return this.schedule();
    }
    const front = this.front;
    if (front?.workspace !== workspace) return;
    // An uncovered page's still is of the zoom before: it is taken again once
    // the page is quiet, so a layer that covers it later draws the page as it is.
    if (!this.frozen.has(id)) {
      this.stale.add(id);
      this.schedule();
      return;
    }
    const row = front.rows.find((candidate) => candidate.id === id);
    const element = this.slots.get(id)?.element;
    if (!row || !element?.isConnected) return;
    const box = element.getBoundingClientRect();
    if (this.capturing.has(id)) {
      this.recapture.add(id);
      return;
    }
    const url = useBrowserStore.getState().pages[hostKey(workspace, id)]?.url || row.url;
    this.capture(id, { workspace, id }, url, { x: box.left, y: box.top, width: box.width, height: box.height });
  }

  /** Puts one page over the front Workspace until the function it returns is called; the last one put stands. */
  setOver(over: Over): () => void {
    this.over = over;
    this.resize?.observe(over.element);
    this.watch();
    this.schedule();
    return () => {
      this.resize?.unobserve(over.element);
      if (this.over !== over) return;
      this.over = null;
      this.frozen.delete(OVER_PAGE);
      this.capturing.delete(OVER_PAGE);
      this.shown.delete(OVER_PAGE);
      this.forget((key) => key === OVER_PAGE);
      useBrowserStore.setState((current) => {
        const { [OVER_PAGE]: still, ...stills } = current.stills;
        return still === undefined ? current : { stills };
      });
      if (this.slots.size === 0) this.unwatch();
      this.schedule();
    };
  }

  /** Whether the page `id` of `workspace` stands over the front Workspace now. */
  isOver(workspace: string, id: string): boolean {
    return this.over?.workspace === workspace && this.over.row.id === id;
  }

  requestFocus(workspace: string, id: string): void {
    this.focus = { workspace, id };
    this.schedule();
  }

  /** The rects of the pages the last sync showed, in the shell's points. */
  visibleRects(): readonly BrowserRect[] {
    return this.visible;
  }

  setFront(front: Front | null, retained: BrowserSync["retained"], authorizedScopes: NonNullable<BrowserSync["authorized_scopes"]>, externalGrants: ExternalNamed | null, inventoried: boolean): void {
    this.externalGrants = externalGrants;
    this.inventoried = inventoried;
    const frontIds = new Set(front?.rows.map((row) => row.id));
    this.retainedKeys = new Set(retained
      .filter((row) => row.workspace !== front?.workspace || frontIds.has(row.id))
      .map((row) => hostKey(row.workspace, row.id)));
    useBrowserStore.setState((current) => {
      const gone = Object.keys(current.attached).filter((key) => !this.retainedKeys.has(key));
      if (gone.length === 0) return current;
      const attached = { ...current.attached };
      for (const key of gone) delete attached[key];
      return { attached };
    });
    if (front?.workspace !== this.front?.workspace) {
      this.epoch += 1;
      this.frozen.clear();
      this.capturing.clear();
      this.recapture.clear();
      this.forget(() => true);
      useBrowserStore.setState({ stills: {} });
    }
    // A page of the front Workspace on no desk of it, as one held for
    // 모아보기, says what it says for as long as the core keeps it.
    const kept = new Set(front ? [...frontIds, ...retained.filter((row) => row.workspace === front.workspace).map((row) => row.id)] : []);
    if (front) {
      const ids = new Set(front.rows.map((row) => row.id));
      this.forget((id) => !ids.has(id) && id !== OVER_PAGE);
      for (const id of this.frozen) if (!ids.has(id) && id !== OVER_PAGE) this.frozen.delete(id);
      useBrowserStore.setState((current) => {
        const pages = withoutClosed(current.pages, front.workspace, kept);
        const gone = Object.keys(current.stills).filter((id) => !ids.has(id) && id !== OVER_PAGE);
        if (pages === current.pages && gone.length === 0) return current;
        const stills = { ...current.stills };
        for (const id of gone) delete stills[id];
        return { pages, stills };
      });
    }
    this.front = front;
    this.retained = retained;
    this.authorizedScopes = authorizedScopes;
    this.schedule();
  }

  /** The still last taken of page `id` at `url`, if one was. */
  stillOf(id: string, url: string): string | null {
    const cached = this.cache.get(id);
    return cached?.url === url ? cached.still : null;
  }

  register(id: string, element: HTMLElement, device: BrowserDevicePlacement | null): () => void {
    const slot = { element, device };
    this.slots.set(id, slot);
    this.resize?.observe(element);
    this.watch();
    this.schedule();
    return () => {
      if (this.slots.get(id) === slot) this.slots.delete(id);
      this.resize?.unobserve(element);
      if (this.slots.size === 0 && !this.over) this.unwatch();
      this.schedule();
    };
  }

  schedule(): void {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      this.flush();
    });
  }

  private watch(): void {
    if (this.stopWatch) return;
    // Shell layers (portals on the body and inline dialogs/overlays deeper in
    // `#root`) go through `watchShellLayers`; a shell drag marks the root; the
    // lane and desk room report layout shifts themselves (`noteShellLayer`).
    const stopLayers = watchShellLayers(() => this.schedule(), () => this.frame !== 0);
    const drag = typeof MutationObserver === "undefined"
      ? null
      : new MutationObserver(() => this.schedule());
    drag?.observe(document.documentElement, { attributes: true, attributeFilter: [...SHELL_DRAG_ATTRIBUTES] });
    const onResize = () => this.schedule();
    window.addEventListener("resize", onResize);
    this.stopWatch = () => {
      stopLayers();
      drag?.disconnect?.();
      window.removeEventListener("resize", onResize);
    };
  }

  private unwatch(): void {
    this.stopWatch?.();
    this.stopWatch = null;
  }

  private flush(): void {
    const front = this.front;
    const pages = useBrowserStore.getState().pages;
    const over = this.over?.element.isConnected ? this.over : null;
    const drawing = this.slots.size > 0 || over !== null;
    const overlays = this.slots.size > 0 && !over ? overlayRects() : { rects: [], moving: false };
    const dragging = drawing && shellDragging();
    const rects = new Map<string, BrowserRect>();
    const devices = new Map<string, BrowserDevicePlacement>();
    const hidden = new Set<string>();
    const shown = new Map<string, boolean>();
    for (const row of front?.rows ?? []) {
      const slot = this.slots.get(row.id);
      const element = slot?.element;
      // A slot in folded documents, or under another of its tools, keeps its
      // layout for its scroll and is drawn by nobody: its page is hidden (PRD
      // right-lane B21).
      if (!front || !slot || !element?.isConnected || element.closest(HIDDEN_LANE_SELECTOR)) continue;
      const box = element.getBoundingClientRect();
      if (box.width <= 0 || box.height <= 0) continue;
      const rect = { x: box.left, y: box.top, width: box.width, height: box.height };
      rects.set(row.id, rect);
      if (slot.device) devices.set(row.id, slot.device);
      const page = pages[hostKey(front.workspace, row.id)];
      const url = page?.url || row.url;
      const failed = Boolean(page?.failure);
      if (failed) hidden.add(row.id);
      const covered = dragging || over !== null || overlays.rects.some((overlay) => intersects(overlay, rect));
      this.stand(row.id, { workspace: front.workspace, id: row.id }, url, rect, covered, failed, page?.loading ?? true, shown);
      if (this.frozen.has(row.id)) hidden.add(row.id);
    }
    const layers = over ? overlayRects(over.element) : { rects: [], moving: false };
    const placed = over ? this.placeOver(over, pages, layers.rects, dragging, shown) : null;
    this.shown = shown;
    this.forget((id) => !shown.has(id));
    const sync: BrowserSync = {
      workspace: placed ? placed.workspace : (front?.workspace ?? null),
      displays: placed ? [placed.display] : front ? placements(front.rows, rects, hidden, devices) : [],
      retained: this.retained,
      authorized_scopes: this.authorizedScopes,
      ...(this.attachmentEpoch === undefined ? {} : { attachment_epoch: this.attachmentEpoch }),
      ...nodeField(windowDeviceId(useShellStore.getState().rest?.navigator?.devices)),
      ...(this.externalGrants === null ? {} : { external_grants: this.externalGrants.grants, external_shown: this.externalGrants.shown }),
      ...(this.inventoried ? { inventoried: true as const } : {}),
    };
    this.visible = sync.displays.flatMap((row) => (row.visible && row.rect ? [row.rect] : []));
    const text = JSON.stringify(sync);
    if (text !== this.lastSent) {
      this.lastSent = text;
      this.bridge.sync(sync);
    }
    const focus = this.focus;
    this.focus = null;
    if (focus?.workspace === sync.workspace && sync.displays.some(row => row.id === focus.id && row.visible && row.rect)) {
      this.bridge.command(focus.workspace, focus.id, "focus");
    }
    // A layer that stays open can still move (a popover following its
    // anchor, a dragged tab); follow it while one is drawn over a page.
    if ((overlays.moving && rects.size > 0) || layers.moving) this.schedule();
  }

  /** The page over the front Workspace as the host places it, or null while its place has no size yet. */
  private placeOver(over: Over, pages: Readonly<Record<string, BrowserPageState>>, layers: readonly BrowserRect[], dragging: boolean, shown: Map<string, boolean>): { workspace: string; display: BrowserPlacement } | null {
    const box = over.element.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0) return null;
    const rect = { x: box.left, y: box.top, width: box.width, height: box.height };
    const page = pages[hostKey(over.workspace, over.row.id)];
    const failed = Boolean(page?.failure);
    const covered = dragging || layers.some((layer) => intersects(layer, rect));
    this.stand(OVER_PAGE, { workspace: over.workspace, id: over.row.id }, page?.url || over.row.url, rect, covered, failed, page?.loading ?? true, shown);
    return { workspace: over.workspace, display: { ...over.row, rect, visible: !failed && !this.frozen.has(OVER_PAGE), escape: true } };
  }

  /** Keeps one placed page's still in step with what covers it and with its load. */
  private stand(key: string, target: { workspace: string; id: string }, url: string, rect: BrowserRect, covered: boolean, failed: boolean, loading: boolean, shown: Map<string, boolean>): void {
    this.follow(key, target, url, rect, covered, failed);
    if (!this.shown.has(key) || (this.shown.get(key) && !loading)) this.stale.add(key);
    shown.set(key, loading);
    if (!covered && !failed && !loading) this.idle(key, target, url, rect);
    else this.unwait(key);
  }

  /**
   * Moves one display's still in step with what covers it. A page newly
   * covered is hidden by the sync this flush sends, its idle still (or
   * nothing) is drawn at once, and a fresh capture is asked for now, ahead of
   * that sync, while the host still shows the page.
   */
  private follow(id: string, target: { workspace: string; id: string }, url: string, rect: BrowserRect, covered: boolean, failed: boolean): void {
    if (covered && !this.frozen.has(id)) {
      this.frozen.add(id);
      // A failed page's place already holds its notice, which is shell HTML.
      if (failed) return;
      const cached = this.cache.get(id);
      const still = stillFits(cached, url, rect) ? cached.still : null;
      useBrowserStore.setState((current) => ({ stills: { ...current.stills, [id]: still } }));
      this.capture(id, target, url, rect);
      return;
    }
    if (!covered && this.frozen.has(id)) {
      this.frozen.delete(id);
      // The page shows again with this sync; its still goes a frame later, so
      // nothing flashes between the two.
      requestAnimationFrame(() => {
        if (this.frozen.has(id)) return;
        useBrowserStore.setState((current) => {
          if (!(id in current.stills)) return current;
          const stills = { ...current.stills };
          delete stills[id];
          return { stills };
        });
      });
    }
  }

  /** Takes a shown, uncovered, loaded page's still once it has been quiet for `STILL_QUIET_MS`, if it wants one. */
  private idle(id: string, target: { workspace: string; id: string }, url: string, rect: BrowserRect): void {
    if (!stillWanted(this.cache.get(id), url, rect, this.stale.has(id))) return this.unwait(id);
    const taken = `${url}\n${Math.round(rect.width)}x${Math.round(rect.height)}`;
    if (this.due.get(id) === taken) {
      // A capture already on its way keeps the trigger; its answer flushes again.
      if (this.capturing.has(id)) return;
      this.due.delete(id);
      this.stale.delete(id);
      this.capture(id, target, url, rect);
      return;
    }
    this.due.delete(id);
    if (this.quiet.get(id)?.taken === taken) return;
    this.unwait(id);
    const timer = setTimeout(() => {
      this.quiet.delete(id);
      this.due.set(id, taken);
      this.schedule();
    }, STILL_QUIET_MS);
    this.quiet.set(id, { taken, timer });
  }

  private unwait(id: string): void {
    const waiting = this.quiet.get(id);
    if (waiting) clearTimeout(waiting.timer);
    this.quiet.delete(id);
    this.due.delete(id);
  }

  /** Drops what is kept for the displays `gone` names: their still, their wait and their triggers. */
  private forget(gone: (id: string) => boolean): void {
    for (const id of new Set([...this.cache.keys(), ...this.quiet.keys(), ...this.due.keys(), ...this.stale, ...this.recapture])) {
      if (!gone(id)) continue;
      this.cache.delete(id);
      this.stale.delete(id);
      this.recapture.delete(id);
      this.unwait(id);
    }
  }

  /**
   * Asks the host for one page's still, unless one is already on its way:
   * whichever arrives becomes the page's cached still and, while the page is
   * covered, the still drawn in its place. A capture that fails leaves
   * nothing on screen; the host logs why.
   */
  private capture(id: string, target: { workspace: string; id: string }, url: string, rect: BrowserRect): void {
    if (this.capturing.has(id)) return;
    this.capturing.add(id);
    const epoch = this.epoch;
    const taken = { url, width: Math.round(rect.width), height: Math.round(rect.height) };
    void this.bridge
      .capture(target.workspace, target.id)
      .catch(() => null)
      .then((still) => {
        if (this.epoch !== epoch) return;
        this.capturing.delete(id);
        if (!this.shown.has(id) && !this.frozen.has(id)) return;
        const kept = this.cache.get(id);
        this.cache.set(id, { ...taken, still: still ?? (stillFits(kept, url, rect) ? kept.still : null) });
        if (still && this.frozen.has(id)) useBrowserStore.setState((current) => ({ stills: { ...current.stills, [id]: still } }));
        if (this.recapture.delete(id)) this.zoomMoved(target.workspace, target.id);
        this.schedule();
      });
  }
}

let loop: BrowserSyncLoop | null = null;

function nodeField(node: string): Pick<BrowserSync, "node"> {
  return node ? { node } : {};
}

function syncLoop(): BrowserSyncLoop | null {
  if (loop) return loop;
  const bridge = browserBridge();
  if (!bridge) return null;
  loop = new BrowserSyncLoop(bridge);
  return loop;
}

/**
 * One retained display as the host needs it: a web page carries its address
 * and the load the core asked of it, so the host loads it while no desk on
 * screen shows it (PRD lane-desk-pair-view B32); an outside HTML file carries
 * neither, since its path stays in the host.
 */
export function retainedRow(row: NonNullable<SnapshotRest["browser_views"]>[number]): BrowserSync["retained"][number] {
  const base = { workspace: workspaceKey(row), id: row.view_id, area_id: row.area_id };
  return row.url ? { ...base, url: row.url, load: row.load ?? 0 } : base;
}

/** The core's browser displays and positive area authority, whenever the snapshot changes them. */
/**
 * Sends the host the front Workspace's pages and the core's inventory.
 * `inventoried` says the inventory is the core's, which it is not before the
 * shell's first snapshot.
 */
/** The outside-file grants a sync names: every one a tab stands on, and the ones drawn now. */
export type ExternalNamed = { grants: string[]; shown: string[] };

export function syncBrowserFront(workspace: ViewWorkspace | null, layout: ViewLayoutSnapshot | null | undefined, inventory: NonNullable<SnapshotRest["browser_views"]>, scopes: NonNullable<SnapshotRest["browser_scopes"]> = [], externalGrants: ExternalNamed | null = null, inventoried = true): void {
  syncLoop()?.setFront(workspace ? { workspace: workspaceKey(workspace), rows: browserDisplays(layout, isRemoteView()) } : null,
    inventory.map(retainedRow),
    scopes.map((row) => ({ workspace: workspaceKey(row), area_id: row.area_id, incarnation: row.incarnation })),
    externalGrants, inventoried);
}

/** One controller mount and connection observer; its owner releases both on unmount. */
export function mountBrowserAttachments(): () => void {
  return syncLoop()?.mountAttachments() ?? (() => undefined);
}

/** The rects of the pages the host shows now, in the shell's points; none in a plain browser tab. */
export function visiblePageRects(): readonly BrowserRect[] {
  return loop?.visibleRects() ?? [];
}

/** Places the pages again when a layout shift moves or hides a slot without resizing it (the right lane or Desk's room). */
export function noteShellLayer(): void {
  loop?.schedule();
}

/** A display's page slot: the host places the page over this element, laid out at `device` when one is set. */
export function registerBrowserSlot(id: string, element: HTMLElement, device: BrowserDevicePlacement | null = null): () => void {
  return syncLoop()?.register(id, element, device) ?? (() => undefined);
}

/**
 * Lays the page `row` of `workspace` over `element`, above the front
 * Workspace, until the function it returns is called: the one page 모아보기
 * has open whole. It is the page a View of it shows, taken nowhere.
 */
export function showPageOver(workspace: ViewWorkspace, row: BrowserDisplayRow, element: HTMLElement): () => void {
  return syncLoop()?.setOver({ workspace: workspaceKey(workspace), row, element }) ?? (() => undefined);
}

/** Whether the page stands over the front Workspace now. */
export function pageStandsOver(workspace: string, id: string): boolean {
  return loop?.isOver(workspace, id) ?? false;
}

/** One focus intent, delivered after the host has the current visible slots. */
/**
 * The still this window already took of a front Workspace's page at `url`,
 * for a session record's tile (PRD session-docs-and-assistant D-40); null
 * when it took none. It never asks for one.
 */
export function browserStillOf(id: string, url: string): string | null {
  return loop?.stillOf(id, url) ?? null;
}

export function focusBrowserDisplay(workspace: string, id: string): void {
  syncLoop()?.requestFocus(workspace, id);
}

/** Records what a page says and places it again, since a failed page gives its place to a notice. */
export function notePageState(event: Extract<BrowserHostEvent, { kind: "state" }>): void {
  const key = hostKey(event.workspace, event.id);
  const zoomed = (useBrowserStore.getState().pages[key]?.zoom ?? 1) !== (event.state.zoom ?? 1);
  useBrowserStore.setState((current) => ({ pages: { ...current.pages, [key]: event.state } }));
  if (zoomed) loop?.zoomMoved(event.workspace, event.id);
  loop?.schedule();
}

/** Attachment facts share BrowserHost's existing event subscription. */
export function noteBrowserAttachment(event: Extract<BrowserHostEvent, { kind: "attached" | "gone" }>): void {
  loop?.noteAttachment(event);
}

/** A host or app connection ended; no attachment fact survives it. */
export function clearBrowserAttachments(): void {
  useBrowserStore.setState((current) => Object.keys(current.attached).length === 0 ? current : { attached: {} });
}
