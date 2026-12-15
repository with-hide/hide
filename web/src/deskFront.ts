// The one card the core reads (PRD lane-desk-pair-view D-13): the card in
// front of the active area of the desk the lane draws. A record card and a
// pull request's card ask this one question before they read, and one out of
// front keeps what it last drew, so two areas never take the read in turns.

import { createContext } from "react";
import { useShallow } from "zustand/react/shallow";
import { deskViewOf } from "./deskDesk";
import type { DeskRoomWindow } from "./deskRoom";
import { deskOnScreen } from "./pairView";
import { sameDetailItem, type DeskThreadsSection, type DetailItem, type SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { conversationRow } from "./talkLines";
import { useUiStore } from "./ui";
import { frontCard, workspaceViewOf } from "./workspace";

/**
 * The thread whose desk the room shows (operator decision 2026-12-04): the thread at the right, else the bot's lasting
 * conversation (contract Q-11), by the number the core gives that bot; null, the desk no conversation has yet, before its
 * first message and from a core before conversations. The window names its room to the core, which brings this desk in
 * front (`desk_front`, `deskSides.ts`), and an open in the room lands on it.
 */
export function deskThread(room: Pick<DeskRoomWindow, "thread" | "bot">, threads: Pick<DeskThreadsSection, "bots"> | null): number | null {
  return room.thread ?? conversationRow(threads, room.bot)?.number ?? null;
}

/** The thread whose desk this window's room shows (`deskThread`). */
export function deskThreadNow(): number | null {
  return deskThread(useUiStore.getState().deskRoom, useShellStore.getState().deskThreads);
}

/** `deskThreadNow`, drawn again when it changes. */
export function useDeskThread(): number | null {
  const room = useUiStore(useShallow((s) => ({ bot: s.deskRoom.bot, thread: s.deskRoom.thread })));
  return useShellStore((s) => deskThread(room, s.deskThreads));
}

/** Whether `item` is the card the core reads now; a folded desk's card is not, since its read would open the desk again. */
export function isDeskFront(rest: SnapshotRest | null, item: DetailItem): boolean {
  const view = workspaceViewOf(rest);
  return deskOnScreen(view) && sameDetailItem(frontCard(view), item);
}

/**
 * Whether `item` is the card the core reads now, drawn on Desk's own desk
 * (`onDesk`), which is drawn only while it shows, its front card (PRD
 * desk-own-desk B4); elsewhere the lane's.
 */
export function useDeskFront(item: DetailItem, onDesk: boolean): boolean {
  const thread = useDeskThread();
  return useShellStore((state) => (onDesk ? sameDetailItem(frontCard(deskViewOf(state.rest, thread)), item) : isDeskFront(state.rest, item)));
}

/**
 * Set by Desk's own desk around its cards (PRD desk-own-desk B36), false on a Workspace's: a card there is the desk's,
 * and a mission node's ways to its worker open that session at the room's left (operator decision 2026-12-09, thread #66).
 */
export const CardOnDesk = createContext(false);

/**
 * What cards out of front last drew, by card, so one keeps its content rather
 * than a read in flight for another; the oldest goes past `cap`.
 */
export class KeptDrawings<T> {
  private readonly rows = new Map<string, T>();
  constructor(private readonly cap: number) {}
  keep(key: string, value: T): void {
    this.rows.delete(key);
    this.rows.set(key, value);
    if (this.rows.size > this.cap) this.rows.delete(this.rows.keys().next().value!);
  }
  get(key: string): T | null {
    return this.rows.get(key) ?? null;
  }
}

/** A desk laid out with its column not drawn (a tool alone, or stacked in front of it): nobody looks at what it holds, so a session's tab shows no terminal there. */
export const DeskOutOfSight = createContext(false);
