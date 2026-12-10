// The app's notifications against each computer's 내 차례 (mission-126). Hide's relay sends the apps alert pushes only, so
// a notification whose line left 내 차례 closes when that computer's next notice arrives (the notice names it in `clear`)
// or here, when the app opens, on its start page or on a computer's: each computer this phone takes notices from is asked for
// its list, and once its list came, that computer's notifications whose lines are not in it close and its 내 차례 count joins
// the iOS icon number. Another computer's notifications are never touched, nor a notice that is no line's (a new phone's); a
// computer whose list has not come, or whose list left lines out, closes nothing it cannot see is gone and sets no number it
// cannot count.

import { useEffect, useState } from "react";
import { nativeCode, push } from "./appBridge";
import { appPushAvailable } from "./appHost";
import type { PairedHost } from "./hosts";
import { watchHost, type Presence } from "./presence";
import { keyTag, listedAgents, ownListedOf, standingStale, staleTags, type AgentGroup, type NoticeStanding, type OwnListed, type PhoneBotAsk, type PhoneNotices } from "./protocol";

/**
 * One computer's 내 차례 as the phone has it: its groups and whether they carried every agent (`agentsWhole`), the ids each own
 * kind lists whole (null while it does not), 내 차례's whole count (null while it cannot be counted, which sets no number), and
 * what the computer says stands of its notices (`standing`, null from a computer that says none), which decides what closes
 * in place of the lists when it is there.
 */
export type ComputerTurn = { groups: readonly AgentGroup[]; agentsWhole: boolean; own: OwnListed; count: number | null; standing: NoticeStanding | null };

/**
 * A computer's turn from its frames: the list and how many agents it left out, its core's notice list (`notices`, null before it
 * came) with its bot questions' ids (`asks`, the bots frame's, null before it came), and its set of what stands. The count is the
 * notice list's, the 에이전트 tab's number.
 */
export function computerTurn(groups: readonly AgentGroup[], omitted: number, notices: PhoneNotices | null, asks: readonly PhoneBotAsk[] | null, standing: NoticeStanding | null = null): ComputerTurn {
  return { groups, agentsWhole: omitted === 0, own: ownListedOf(notices, asks), count: notices?.needs_you ?? null, standing };
}

/** Of `tags`, the computer's notices its turn closes: by its set of what stands where it says one, else by its lists. */
function closing(tags: readonly string[], turn: ComputerTurn): string[] {
  return turn.standing ? standingStale(tags, turn.standing) : staleTags(tags, turn.groups, turn.own, turn.agentsWhole);
}

/** Another computer's turn from what its watcher heard, or null before its list came. */
export function presenceTurn(presence: Presence): ComputerTurn | null {
  if (!presence.gathered) return null;
  const bots = presence.frames?.bots;
  return computerTurn(presence.gathered, presence.omitted ?? 0, presence.notices ?? null, bots ? bots.asks ?? [] : null, presence.noticeStanding ?? null);
}

/** Whether the notice list and the bots frame its questions' ids come from came: until then a computer's turn may still grow, and the sweep keeps listening. */
function everyFrameCame(presence: Presence): boolean {
  return presence.notices !== undefined && Boolean(presence.frames?.bots);
}

/** What a settle decides by: a turn that says the same settles nothing new, so a busy computer's frames do not repeat it. */
function signature(turn: ComputerTurn): string {
  const live = listedAgents(turn.groups).filter((agent) => agent.holds_notification).map((agent) => keyTag({ device_id: agent.device_id, pane_id: agent.root_pane_id }));
  return JSON.stringify([turn.count, turn.agentsWhole, live.sort(), turn.own, turn.standing]);
}

/**
 * Each computer's settling, one at a time: the newest turn waits while one is applied, and replaces any turn that waited, so the
 * phone's notifications and number end as the newest turn says however the native answers interleave. `era` is the app's time in
 * front; a turn of an earlier one closes nothing and counts nothing.
 */
type Settling = { next: { turn: ComputerTurn; era: number } | null; said: string | null; running: Promise<void> | null };
const settling = new Map<string, Settling>();
let era = 0;

/** The app came to the front or left it: what was settled is forgotten, and a turn read before has no say any more. */
export function resetSettled(): void {
  era++;
  for (const one of settling.values()) one.said = null;
}

/** Settles one computer's notifications against its turn (`room`'s, which came): those whose lines left close, and its count joins the icon number. */
export function settleComputer(room: string, turn: ComputerTurn): Promise<void> {
  if (!appPushAvailable()) return Promise.resolve();
  let one = settling.get(room);
  if (!one) settling.set(room, one = { next: null, said: null, running: null });
  one.next = { turn, era };
  // Cleared after the drain, never inside it: a drain with nothing to apply ends before this line would have kept it.
  one.running ??= drain(room, one).finally(() => { one.running = null; });
  return one.running;
}

async function drain(room: string, one: Settling): Promise<void> {
  for (let job = one.next; job; job = one.next) {
    one.next = null;
    const said = signature(job.turn);
    if (job.era !== era || one.said === said) continue;
    try {
      const shown = await push.notices();
      // A newer turn, or the app's next time in front, decides instead.
      if (one.next || job.era !== era) continue;
      // A computer this phone takes no notices from has none here and adds nothing to the number.
      if (shown.rooms.includes(room)) {
        const tags = shown.delivered.filter((notice) => notice.room === room).map((notice) => notice.tag);
        await push.settle(room, closing(tags, job.turn), job.turn.count);
      }
      if (job.era === era) one.said = said;
    } catch (error) {
      console.warn("phone.notices_settle_failed", { code: nativeCode(error) });
    }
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
 * computer, if any, is settled from its own connection. Returns the way to end every watch now.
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
      if (everyFrameCame(presence)) end();
    });
    // A watch that answered before it returned has already ended.
    if (ended) stop();
    else timer = setTimeout(end, SWEEP_LISTEN_MS);
    stops.push(end);
  }
  return () => { for (const end of stops) end(); };
}

/**
 * The app's time in front, wherever the page is (the start page's list of computers, or a computer's page): each time it comes to
 * the front, what was settled is forgotten and every computer this phone takes notices from but `openRoom` is swept
 * (`sweepComputers`); when it leaves the front the watches end and what they had started has no say. Returns how many times it came
 * to the front, for the open computer's own settle to run again then.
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
      resetSettled();
      if (document.hidden) return;
      setFronts((count) => count + 1);
      void push.notices().then(
        (shown) => { if (mine === generation) stop = sweepComputers(hosts, openRoom, shown.rooms, watch); },
        (error: unknown) => console.warn("phone.notices_read_failed", { code: nativeCode(error) }),
      );
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => { generation++; stop(); resetSettled(); document.removeEventListener("visibilitychange", follow); };
  }, [hosts, openRoom, watch]);
  return fronts;
}
