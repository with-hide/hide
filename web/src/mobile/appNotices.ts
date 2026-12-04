// The app's notifications against each computer's 내 차례 (mission-126). Hide's relay sends the apps alert pushes only, so
// a notification whose line left 내 차례 closes when that computer's next notice arrives (the notice names it in `clear`)
// or here, when the app opens: each computer this phone takes notices from is asked for its list, and once its list
// came, that computer's notifications whose lines are not in it close and its 내 차례 count joins the iOS icon number.
// Another computer's notifications are never touched, and a computer whose list has not come closes nothing.

import { useEffect, useState } from "react";
import { useConnectableHosts } from "./Gathered";
import { nativeCode, push } from "./appBridge";
import { appPushAvailable } from "./appHost";
import type { PairedHost } from "./hosts";
import { watchHost, type Presence } from "./presence";
import { ownListed, useOwnLines, usePhone } from "./store";
import { keyTag, LEGACY_OWN_GROUPS, listedAgents, ownCount, staleTags, type AgentGroup, type OwnListed, type OwnLines } from "./protocol";

/** One computer's 내 차례 as the phone has it: its groups, what each own kind lists (null before its frame came), and its count. */
export type ComputerTurn = { groups: readonly AgentGroup[]; own: OwnListed; count: number };

/** 내 차례's count as the agents tab says it: the group's rows and the own lines its core puts there, the desktop's number. */
export function needsYouCount(groups: readonly AgentGroup[], own: readonly OwnLines[]): number {
  return (groups.find((group) => group.group === "needs_you")?.count ?? 0) + ownCount(own, "needs_you");
}

/** Another computer's 내 차례 from what its watcher heard, or null before its list came. */
export function presenceTurn(presence: Presence): ComputerTurn | null {
  if (!presence.gathered) return null;
  const groups = presence.ownGroups ?? LEGACY_OWN_GROUPS;
  const lines: OwnLines[] = [
    { kind: "desk_asks", group: groups.desk_asks, count: presence.botAsks?.length ?? 0 },
    { kind: "automation_asks", group: groups.automation_asks, count: presence.asks?.length ?? 0 },
    { kind: "mission_asks", group: groups.mission_asks, count: presence.missions?.length ?? 0 },
    { kind: "automation_looks", group: groups.automation_looks, count: presence.looks?.length ?? 0 },
  ];
  return {
    groups: presence.gathered,
    own: {
      bot: presence.botAsks ? presence.botAsks.map(({ ask }) => ask.id) : null,
      mission: presence.missions ? presence.missions.map((mission) => mission.id) : null,
      automation: presence.asks ? [...presence.asks.map((ask) => ask.id), ...(presence.looks ?? []).map((look) => look.id)] : null,
    },
    count: needsYouCount(presence.gathered, lines),
  };
}

/** Whether every own kind's frame came: until then a computer's list may still grow, and the sweep keeps listening. */
function complete(turn: ComputerTurn): boolean {
  return turn.own.bot !== null && turn.own.mission !== null && turn.own.automation !== null;
}

/** What a settle decides by: a list that says the same settles nothing new, so a busy computer's frames do not repeat it. */
function signature(turn: ComputerTurn): string {
  const live = listedAgents(turn.groups).filter((agent) => agent.holds_notification).map((agent) => keyTag({ device_id: agent.device_id, pane_id: agent.root_pane_id }));
  return JSON.stringify([turn.count, live.sort(), turn.own]);
}

const settled = new Map<string, string>();

/** Forgets what was settled, so the next list of each computer settles again: the app came to the front. */
export function resetSettled(): void {
  settled.clear();
}

/** Settles one computer's notifications against its list (`room`'s, which came): those whose lines left close, and its count joins the icon number. */
export async function settleComputer(room: string, turn: ComputerTurn): Promise<void> {
  if (!appPushAvailable()) return;
  const said = signature(turn);
  if (settled.get(room) === said) return;
  settled.set(room, said);
  try {
    const shown = await push.notices();
    // A computer this phone takes no notices from has none here and adds nothing to the number.
    if (!shown.rooms.includes(room)) return;
    const tags = shown.delivered.filter((one) => one.room === room).map((one) => one.tag);
    await push.settle(room, staleTags(tags, turn.groups, turn.own), turn.count);
  } catch (error) {
    settled.delete(room);
    console.warn("phone.notices_settle_failed", { code: nativeCode(error) });
  }
}

/**
 * How long the sweep listens to a computer: one out of reach is not waited for, and one whose list came without every frame
 * (an older computer sends no bots frame) has been settled by what came.
 */
export const SWEEP_LISTEN_MS = 30_000;

/** How the sweep watches a computer; tests pass values in place of sockets. */
export type SweepWatch = (host: PairedHost & { credential: string }, changed: (presence: Presence) => void) => () => void;

/**
 * Asks every other computer this phone takes notices from for its list, once: each is settled as its list comes and every
 * time it grows, and its watch ends once every frame came or `SWEEP_LISTEN_MS` after it began, whichever is first. The open
 * computer is settled from its own connection (`App`). Returns the way to end every watch now.
 */
export function sweepComputers(hosts: readonly (PairedHost & { credential: string })[], openRoom: string | null, rooms: readonly string[], watch: SweepWatch = watchHost): () => void {
  const stops: (() => void)[] = [];
  for (const host of hosts) {
    if (host.room === openRoom || !rooms.includes(host.room)) continue;
    let ended = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let stop: (() => void) | null = null;
    const end = () => {
      if (ended) return;
      ended = true;
      if (timer) clearTimeout(timer);
      stop?.();
    };
    stop = watch(host, (presence) => {
      if (ended) return;
      const turn = presenceTurn(presence);
      if (!turn) return;
      void settleComputer(host.room, turn);
      if (complete(turn)) end();
    });
    // A watch that answered before it returned has already ended.
    if (ended) stop();
    else timer = setTimeout(end, SWEEP_LISTEN_MS);
    stops.push(end);
  }
  return () => { for (const end of stops) end(); };
}

/**
 * While the app is in front: each time it comes to the front, what was settled is forgotten and every other computer this phone
 * takes notices from is swept (`sweepComputers`); the watches end when the app leaves the front. Returns how many times it came to
 * the front, for the open computer's own settle to run again then.
 */
export function useAppNoticeSweep(hosts: readonly (PairedHost & { credential: string })[] | null, openRoom: string | null, watch: SweepWatch = watchHost): number {
  const [fronts, setFronts] = useState(0);
  useEffect(() => {
    if (!hosts || !appPushAvailable()) return;
    let stop = () => {};
    let generation = 0;
    const follow = () => {
      stop();
      stop = () => {};
      const mine = ++generation;
      if (document.hidden) return;
      resetSettled();
      setFronts((count) => count + 1);
      void push.notices().then(
        (shown) => { if (mine === generation) stop = sweepComputers(hosts, openRoom, shown.rooms, watch); },
        (error: unknown) => console.warn("phone.notices_read_failed", { code: nativeCode(error) }),
      );
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => { generation++; stop(); document.removeEventListener("visibilitychange", follow); };
  }, [hosts, openRoom, watch]);
  return fronts;
}

/**
 * The app's own notifications, wherever the page is: the open computer's once its list came (and again each time the app comes
 * to the front), and every other computer's when the app comes to the front, each closing what left its 내 차례 and setting the
 * icon number to 내 차례's count. `on` is false in the demo, which has no computer.
 */
export function useAppNotices(on: boolean): void {
  const hosts = useConnectableHosts();
  const room = usePhone((s) => s.room);
  const connected = usePhone((s) => s.connected);
  const groups = usePhone((s) => s.groups);
  const own = useOwnLines();
  const listed = usePhone((s) => JSON.stringify(ownListed(s)));
  const fronts = useAppNoticeSweep(on ? hosts : null, room);
  const count = groups ? needsYouCount(groups, own) : 0;
  useEffect(() => {
    if (on && groups && connected && room) void settleComputer(room, { groups, own: JSON.parse(listed) as OwnListed, count });
  }, [on, groups, connected, listed, room, count, fronts]);
}
