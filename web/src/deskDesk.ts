// Desk's own desks of Views (PRD desk-own-desk D-01-D-04, D-10): the same
// View areas a Workspace's Agent tab has, kept by the core apart from every
// Workspace, one per bot and per Hide Bot thread (operator decision
// 2026-12-04), each under a reserved workspace every `view_layout`,
// `browser_open` and `browser_state` names it by: the core's own machine,
// where Desk runs and its pages load, and a folder no checkout can be. The
// rest carries the desk in front (`desk_view`), which the window names.

import { catalogWorkspaces, checkoutAtRoot, checkoutPlaces, localDeviceId, type DeskOutput, type DeskViewSnapshot, type DetailItem, type SnapshotRest } from "./snapshot";
import type { ExternalKind } from "./host";
import { previewKind } from "./filePreview";
import type { PressPlace } from "./deskRoom";
import { baseName, wireKey } from "./terminalLinks";
import type { ViewWorkspace } from "./viewLayout";

/** The folder the room's own desk goes by on the wire, and before a thread's number a thread's (`DeskSlot::path` in `hide-core/src/desk.rs`). */
const DESK_PATH = "hide:desk";
const DESK_THREAD_PATH = /^hide:desk\/thread\/[1-9][0-9]*$/u;

/** The folder the desk of `thread` goes by, the legacy room path for null. */
export function deskPath(thread: number | null): string {
  return thread === null ? DESK_PATH : `${DESK_PATH}/thread/${thread}`;
}

/**
 * The keyboard owner's name for Desk's room (`data-workspace-screen`), where
 * a Workspace's screen names its checkout id; no checkout id has this shape.
 */
export const DESK_SCREEN = "hide:desk";

/** Whether `workspace` is one of Desk's desks. */
export function isDeskWorkspace(workspace: ViewWorkspace | null | undefined): boolean {
  return workspace?.path === DESK_PATH || DESK_THREAD_PATH.test(workspace?.path ?? "");
}

/**
 * The desk of `thread` (null on an older core before the first message) when it is the one in front, absent while Desk is off or while the core
 * has not yet brought it in front, so a move to another thread never draws the last one's tabs.
 */
export function deskViewOf(rest: SnapshotRest | null | undefined, thread: number | null): DeskViewSnapshot | null {
  const view = rest?.desk_view ?? null;
  return view && (view.thread ?? null) === thread ? view : null;
}

/** The desk in front when it is the one `workspace` names. */
export function deskViewAt(rest: SnapshotRest | null | undefined, workspace: ViewWorkspace | null | undefined): DeskViewSnapshot | null {
  const view = rest?.desk_view ?? null;
  return view && workspace && view.device_id === workspace.device_id && view.path === workspace.path ? view : null;
}

/** The workspace the desk of `thread` goes by, on the core's machine; null while Desk is off. */
export function deskWorkspaceOf(rest: SnapshotRest | null | undefined, thread: number | null): ViewWorkspace | null {
  const view = rest?.desk_view ?? null;
  return view ? { device_id: view.device_id, path: deskPath(thread) } : null;
}

/** Desk's desk as its View areas draw it: its workspace and its layout. */
export type DeskWorkspace = DeskViewSnapshot;

/** What a window last saw of the desk of the thread it shows: the thread, and that desk's `opened`, none before the core sent it. */
export type DeskOpenSeen = { thread: number | null; opened: number | null };

/**
 * Whether Desk's agent put something on the desk the window shows since the window last looked (B35): the number grew
 * on the same thread's desk, or, on the first desk the window sees of a thread it just came to (straight after the
 * switch or after one with no desk yet), an open was made after a window brought that desk in front, which a switch and
 * an open arriving together would otherwise hide; an open made while that desk was behind stays folded.
 */
export function agentOpenedHere(before: DeskOpenSeen, thread: number | null, view: DeskViewSnapshot | null): boolean {
  if (view === null) return false;
  if (before.thread !== thread || before.opened === null) return view.opened > view.in_front_since;
  return view.opened > before.opened;
}

/** How many tabs Desk's desk holds. */
export function deskTabCount(view: DeskViewSnapshot | null): number {
  return view?.layout.display_count ?? 0;
}

/**
 * What a press in Desk's room opens on Desk's desk (D-12, D-15, B10, B11,
 * B39): a file of a checkout, an output a session opened, or one of Hide's
 * cards (a mission's map, a pull request). `project` is the project of the
 * session whose output it is, where a pull request the catalog does not list
 * is looked for. `listed` says the core lists the output as a View of its own
 * (a Hide Bot thread's `made`), so it opens by its id though no card the
 * window holds lists it now.
 */
export type DeskOpen =
  | { kind: "file"; device_id: string; root: string; path: string }
  | { kind: "output"; output: DeskOutput; project?: string | null; listed?: true }
  | { kind: "card"; card: DetailItem }
  /** A file outside every checkout, as this computer's desktop host granted it: the grant, never the path. */
  | { kind: "outside"; grant: string; name: string; file_kind: ExternalKind };

/**
 * A picture an open names, which opens large where it was pressed (design.md, Where a press opens, rule 1): an image
 * file of a checkout, or a View of one, read from `device` under `root`; null for anything else.
 */
export type DeskPicture = { device: string | null; root: string | null; path: string; name: string };

export function deskPicture(open: DeskOpen): DeskPicture | null {
  if (open.kind === "file") return previewKind(open.path) === "image" ? { device: open.device_id, root: open.root, path: open.path, name: baseName(open.path) } : null;
  if (open.kind === "output" && open.output.path !== null && previewKind(open.output.path) === "image") return { device: open.output.device_id, root: open.output.checkout, path: open.output.path, name: open.output.label };
  return null;
}

/**
 * The Views not looked at yet that a picture opened in the room shows: the View pressed, or, for a picture named by its
 * path, every View of the bots' that shows that file (`files`, the core's record). A picture opens no tab, so the core
 * cannot tell from its desk that these were looked at; each is told to it (`desk_output_seen`).
 */
export function pictureLooks(open: DeskOpen, files: readonly DeskOutput[]): { device_id: string; checkout: string; id: string }[] {
  const shown = open.kind === "output" ? [open.output] : open.kind === "file" ? files.filter((one) => one.path !== null && one.device_id === open.device_id && wireKey(one.path) === wireKey(open.path)) : [];
  return shown.flatMap((one) => (one.seen || one.device_id === null || one.checkout === null ? [] : [{ device_id: one.device_id, checkout: one.checkout, id: one.id }]));
}

/** A `desk_view_open` payload, a page to open outside Hide, or why nothing opens (the log's). */
export type DeskOpenSend =
  | { send: Record<string, unknown>; focus: { card: DetailItem } | { opened: { path: string; kind: "file"; committed: null } } | { receipt: true } }
  | { link: string }
  | { refused: string };

/**
 * The event an open is (D-12): a View a session listed opens the same file or
 * address as a tab of Desk's own, through the core, which marks the
 * session's View seen; a file is named by its checkout; a pull request is
 * its card, in the project that lists it.
 */
/**
 * How a file opens on Desk's desk: `preview` in the area's italic tab, `beside` in the area to the right, and `source`
 * an HTML file as its source, where a caller chose that as the Workspace's does (the Explorer's Open source, ⌘P).
 */
/** How an open lands: a preview tab, beside, an HTML file's source, and where it was pressed (`from`, the room's own place by default), which `tabFor` reads. */
export type DeskOpenOptions = { preview?: boolean; beside?: boolean; source?: boolean; from?: PressPlace };

export function deskOpenSend(rest: SnapshotRest | null | undefined, open: DeskOpen, listed: (output: DeskOutput) => boolean, options: DeskOpenOptions = {}): DeskOpenSend {
  if (open.kind === "card") return { send: { kind: "card", card: open.card }, focus: { card: open.card } };
  // The core places it under a display id the window cannot know ahead, and names it in the open's receipt.
  if (open.kind === "outside") return { send: { kind: "outside", grant: open.grant, name: open.name, file_kind: open.file_kind }, focus: { receipt: true } };
  if (open.kind === "file") return fileSend(rest, open.device_id, open.root, open.path, options);
  const output = open.output;
  if (output.kind === "pr") {
    const url = output.url ?? "";
    const card = pullRequestCard(rest, url, open.project ?? null);
    if (card) return { send: { kind: "card", card }, focus: { card } };
    return url ? { link: url } : { refused: "desk open: a pull request with no address" };
  }
  if (output.device_id !== null && output.checkout !== null && (open.listed || listed(output))) {
    // The core places it under a display id the window cannot know ahead,
    // and names it in the open's receipt, which the keyboard follows.
    return { send: { kind: "output", device_id: output.device_id, checkout: output.checkout, id: output.id }, focus: { receipt: true } };
  }
  if (output.path === null) return { refused: `desk open: output ${output.id} names no file Hide lists` };
  const device = output.device_id ?? localDeviceId(rest ?? null);
  const root = output.checkout ?? checkoutHolding(rest, device, output.path);
  if (!root) return { refused: "desk open: the output's file is in no registered checkout" };
  return fileSend(rest, device, root, output.path, options);
}

/**
 * A file of a checkout on Desk's desk. The core opens an HTML file as its
 * page, as a terminal's click on it does, unless the caller asked for its
 * `source`; the keyboard follows the View that shows the file, either form.
 */
function fileSend(rest: SnapshotRest | null | undefined, device: string, root: string, path: string, options: DeskOpenOptions): DeskOpenSend {
  const place = checkoutAtRoot(rest ?? null, device, root);
  if (!place) return { refused: "desk file: its checkout is not registered" };
  return {
    send: { kind: "file", workspace_id: place.workspace, checkout_id: place.checkout.id, device_id: device, path, preview: options.preview === true, beside: options.beside === true, ...(options.source ? { source: true } : {}) },
    focus: { opened: { path, kind: "file", committed: null } },
  };
}

/** The checkout of `device` whose folder holds `path`, the deepest one. */
function checkoutHolding(rest: SnapshotRest | null | undefined, device: string, path: string): string | null {
  const roots = checkoutPlaces(rest ?? null).filter((place) => place.device === device && (path === place.checkout.path || path.startsWith(`${place.checkout.path.replace(/\/$/u, "")}/`)));
  return roots.sort((a, b) => b.checkout.path.length - a.checkout.path.length)[0]?.checkout.path ?? null;
}

/**
 * The card the pull request at `url` opens as on a desk: in the project the catalog lists it under, else `project` (the
 * project of the session that made it), by its number; null with no project or no number, where only its page opens.
 */
export function pullRequestCard(rest: SnapshotRest | null | undefined, url: string, project: string | null): DetailItem | null {
  const listing = catalogWorkspaces(rest ?? null).find((row) => row.pull_requests?.some((pr) => pr.url === url));
  const number = listing?.pull_requests?.find((pr) => pr.url === url)?.number ?? pullNumber(url);
  const workspace = listing?.id ?? project;
  return workspace && number !== null ? { kind: "pull_request", workspace_id: workspace, number } : null;
}

/** A pull request's number from its address's last part (`…/pull/12`, `…/merge_requests/12`). */
export function pullNumber(url: string): number | null {
  const found = /\/(\d+)\/?(?:[?#].*)?$/u.exec(url);
  return found ? Number(found[1]) : null;
}
