// Files outside every checkout that the operator clicked in this desktop
// window, shown in Hide read-only (PRD outside-path-in-hide). The desktop
// host grants the file to this window; the core holds a tab with the grant's
// id, the file's name and its viewer, never the path (D-05). This window asks
// its host for the bytes, and for the path its badge shows; any other window,
// a browser tab, the phone or another machine's window, sees the tab by name
// alone (B19).
//
// The host lets go of a grant no tab stands on, so every sync names the
// grants the core's tabs hold and the opens still on their way to the core;
// a sync before the shell has the core's tabs names nothing, so a reload of
// this window lets go of nothing (B15). An open the core never answered is
// named for `PENDING_GRANT_MS` and then let go.

import { useEffect, useState } from "react";
import { create } from "zustand";
import { hostBridge, type ExternalBridge, type ExternalGrant, type ExternalKind, type ExternalWakeFailure } from "./host";
import { isRemoteView } from "./remoteView";
import { windowDeviceId } from "./screenMachine";
import { requestOutsideBytes } from "./fileBytes";
import { localDeviceId, type SnapshotRest, type ViewDisplaySnapshot } from "./snapshot";
import type { BrowserOpenReceipt } from "./viewLayout";

/** The bridge, only in a desktop window whose host has it. */
export function externalBridge(): ExternalBridge | null {
  return hostBridge()?.external ?? null;
}

/**
 * Whether this window shows an outside file in Hide: a desktop window on the
 * core's own machine. Any other window hands it to its system (D-09).
 */
export function outsideFilesShown(rest: SnapshotRest | null): boolean {
  return externalBridge() !== null && rest !== null && windowDeviceId(rest.navigator?.devices) === localDeviceId(rest);
}

/** An outside file as the core names it on a tab (`ExternalFile` in `hide-core/src/view_layout.rs`). */
export type OutsideFile = NonNullable<ViewDisplaySnapshot["external"]>;

/**
 * Whether this page shows an outside file it holds no grant of: another
 * machine's screen shows one an agent of that machine opened itself, an
 * HTML file's page from that machine's route and an image, a PDF or a text
 * file read whole from that machine by its View (`requestOutsideBytes`);
 * a file the operator clicked there, and a video, stay that window's
 * (docs/BROWSER_DISPLAYS.md, Its outside files).
 */
export function outsideFromScreen(file: OutsideFile | undefined): boolean {
  return file !== undefined && file.agent_opened === true && file.kind !== "video" && isRemoteView();
}

/** How long an open the core has not answered keeps its grant named. */
export const PENDING_GRANT_MS = 10_000;

type ExternalStore = {
  /** Grants this window opened that the core has not answered yet: the open's request id and when it was sent. */
  pending: Record<string, { request: string; at: number }>;
  /** What this window's host says of each grant asked about: its path and kind, or null when it does not hold it. */
  described: Record<string, { path: string; kind: ExternalKind } | null>;
  /** The grants of the outside files this window draws now, each with how many of its tabs draw it. */
  shown: Record<string, number>;
};

export const useExternalStore = create<ExternalStore>(() => ({ pending: {}, described: {}, shown: {} }));

/** Notes an open on its way to the core, so no sync lets its grant go first. */
export function notePendingGrant(grant: string, requestId: string, now = Date.now()): void {
  useExternalStore.setState((state) => ({ pending: { ...state.pending, [grant]: { request: requestId, at: now } } }));
}

/**
 * Settles the opens on their way: one the core now shows, answered (shown or
 * refused), or sent `PENDING_GRANT_MS` ago, is no longer pending. What the
 * host said of a grant no tab and no open stands on is forgotten, so a grant
 * handed out again is asked about again.
 */
export function settlePendingGrants(shown: readonly string[], receipts: readonly BrowserOpenReceipt[], now = Date.now()): void {
  const { pending, described } = useExternalStore.getState();
  const answered = new Set(receipts.map((receipt) => receipt.request_id));
  const kept = Object.entries(pending).filter(([grant, open]) => !shown.includes(grant) && !answered.has(open.request) && now - open.at < PENDING_GRANT_MS);
  const standing = new Set([...shown, ...kept.map(([grant]) => grant)]);
  const known = Object.entries(described).filter(([grant]) => standing.has(grant));
  if (kept.length !== Object.keys(pending).length) useExternalStore.setState({ pending: Object.fromEntries(kept) });
  if (known.length !== Object.keys(described).length) useExternalStore.setState({ described: Object.fromEntries(known) });
}

/** When the oldest open on its way stops being pending, or null with none. */
export function pendingDeadline(): number | null {
  const sent = Object.values(useExternalStore.getState().pending).map((open) => open.at);
  return sent.length === 0 ? null : Math.min(...sent) + PENDING_GRANT_MS;
}

/**
 * The grants a sync names: the core's tabs' and the opens on their way, and
 * the ones this window draws now, which the host never puts to sleep; null
 * until the shell has the core's tabs.
 */
export function syncedGrants(tabs: readonly string[] | null): { grants: string[]; shown: string[] } | null {
  if (tabs === null) return null;
  const { pending, shown } = useExternalStore.getState();
  return { grants: [...new Set([...tabs, ...Object.keys(pending)])].sort(), shown: Object.keys(shown).sort() };
}

/**
 * Counts `grant`'s file as drawn in this window while the calling tab body is
 * mounted, so every sync tells the host it is seen now and never to put it
 * to sleep; null draws nothing.
 */
export function useShownGrant(grant: string | null): void {
  useEffect(() => {
    if (grant === null) return undefined;
    useExternalStore.setState((state) => ({ shown: { ...state.shown, [grant]: (state.shown[grant] ?? 0) + 1 } }));
    return () =>
      useExternalStore.setState((state) => {
        const { [grant]: count = 1, ...rest } = state.shown;
        return { shown: count > 1 ? { ...rest, [grant]: count - 1 } : rest };
      });
  }, [grant]);
}

/** What showing an outside file's tab found: its file is being woken, is awake, or cannot be shown and why. */
export type ExternalWakeState = { status: "waking" } | { status: "awake" } | { status: "failed"; reason: ExternalWakeFailure };

/**
 * Wakes `grant`'s file as its tab is shown, again whenever `load` moves (a
 * second open), unless `asked` is false; an older host, whose files never
 * sleep, has every file awake.
 */
export function useExternalWake(grant: string, load: number, asked: boolean): ExternalWakeState {
  const [state, setState] = useState<{ shown: string; wake: ExternalWakeState } | null>(null);
  const shown = `${grant}:${load}`;
  useEffect(() => {
    if (!asked) return undefined;
    let live = true;
    const answer = (wake: ExternalWakeState) => {
      if (live) setState({ shown, wake });
    };
    const wake = externalBridge()?.wake;
    if (!wake) {
      answer({ status: "awake" });
      return undefined;
    }
    wake(grant).then(
      (woken) => answer("failure" in woken ? { status: "failed", reason: woken.failure } : { status: "awake" }),
      () => answer({ status: "failed", reason: "unreadable" }),
    );
    return () => {
      live = false;
    };
  }, [grant, shown, asked]);
  return state?.shown === shown ? state.wake : { status: "waking" };
}

/**
 * What this window's host holds of `grant`: its path and kind, null when it
 * holds nothing (another window's tab, or a grant gone with the app), and
 * undefined while the host is asked.
 */
export function useExternalGrant(grant: string, asked = true): { path: string; kind: ExternalKind } | null | undefined {
  const described = useExternalStore((state) => (grant in state.described ? state.described[grant] : undefined));
  useEffect(() => {
    if (!asked || grant in useExternalStore.getState().described) return;
    const bridge = externalBridge();
    const answer = (value: { path: string; kind: ExternalKind } | null) =>
      useExternalStore.setState((state) => ({ described: { ...state.described, [grant]: value } }));
    if (!bridge) {
      answer(null);
      return;
    }
    void bridge.describe(grant).then((found) => answer(found ? { path: found.path, kind: found.kind } : null), () => answer(null));
  }, [grant, asked]);
  return described;
}

/** A granted file's read as the viewers take it, read again whenever `load` moves (a second click, B10). */
export type ExternalBytes =
  | { status: "loading" }
  | { status: "ready"; bytes: Uint8Array }
  | { status: "preview_only" }
  | { status: "failed"; reason: string };

export function useExternalBytes(grant: string, load: number): ExternalBytes {
  // Each answer names the read it belongs to, so the render that brings a
  // new `load` shows loading rather than the last read's bytes, and a view
  // mounts once, on the bytes now on the disk.
  const [state, setState] = useState<{ read: string; bytes: ExternalBytes } | null>(null);
  const read = `${grant}:${load}`;
  useEffect(() => {
    let live = true;
    const answer = (bytes: ExternalBytes) => {
      if (live) setState({ read, bytes });
    };
    const bridge = externalBridge();
    if (!bridge) {
      answer({ status: "failed", reason: "grant_gone" });
      return undefined;
    }
    bridge.read(grant).then(
      (got) => {
        if ("bytes" in got) answer({ status: "ready", bytes: got.bytes });
        else if ("preview_only" in got) answer({ status: "preview_only" });
        else answer({ status: "failed", reason: got.failure });
      },
      () => answer({ status: "failed", reason: "read_failed" }),
    );
    return () => {
      live = false;
    };
  }, [grant, read]);
  return state?.read === read ? state.bytes : { status: "loading" };
}

/**
 * An outside file of another machine read whole in its screen by its View
 * (`outsideFromScreen`), read again whenever its load moves, as the window
 * that granted it reads it again. Past what that machine reads at once it is
 * too large to show, as a text file past a tab's size is in that window.
 */
export function useScreenOutsideBytes(workspace: { device_id: string; path: string }, displayId: string, load: number): ExternalBytes {
  const [state, setState] = useState<{ read: string; bytes: ExternalBytes } | null>(null);
  const read = `${workspace.device_id}\n${workspace.path}\n${displayId}:${load}`;
  useEffect(() => {
    let live = true;
    const answer = (bytes: ExternalBytes) => {
      if (live) setState({ read, bytes });
    };
    requestOutsideBytes({ device_id: workspace.device_id, checkout_path: workspace.path, display_id: displayId, load }).then(
      (bytes) => answer({ status: "ready", bytes }),
      (error: unknown) => {
        const reason = error instanceof Error ? error.message : "read_failed";
        answer(reason === "too_large" ? { status: "preview_only" } : { status: "failed", reason });
      },
    );
    return () => {
      live = false;
    };
  }, [read, workspace.device_id, workspace.path, displayId, load]);
  return state?.read === read ? state.bytes : { status: "loading" };
}

/** The key a text view of an outside file takes a terminal link's line by (`lineRequest.ts`). */
export function externalLineKey(grant: string): string {
  return `external:${grant}`;
}

export type { ExternalGrant };
