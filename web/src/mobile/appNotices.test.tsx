// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { presenceTurn, resetSettled, settleComputer, sweepComputers, SWEEP_LISTEN_MS, type ComputerTurn, type SweepWatch } from "./appNotices";
import type { Presence } from "./presence";
import type { AgentGroup, PhoneAgent, PhoneMission } from "./protocol";

// mission-126: the app closes a notification whose line left its computer's 내 차례 when the app opens, only that computer's
// and only once its list came, and sets the icon number to every computer's 내 차례 count added (the native side adds them).

const MAC = "a".repeat(43);
const MINI = "b".repeat(43);
const OFF = "c".repeat(43);

type Settle = { room: string; close: string[]; count: number };
let delivered: { room: string; tag: string }[];
let rooms: string[];
let settles: Settle[];

beforeEach(() => {
  vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
  delivered = [];
  rooms = [MAC, MINI];
  settles = [];
  resetSettled();
  vi.stubGlobal("Capacitor", {
    isPluginAvailable: (name: string) => name === "HidePush",
    nativePromise: async (_plugin: string, method: string, options?: Record<string, unknown>) => {
      if (method === "notices") return { rooms, delivered };
      if (method === "settle") { settles.push(options as Settle); return { closed: 0 }; }
      throw new Error(`unexpected ${method}`);
    },
    addListener: () => ({ remove: () => undefined }),
  });
});
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

function agent(pane: string, waits: boolean): { kind: "agent" } & PhoneAgent {
  return {
    kind: "agent", device_id: "mac", pane_id: pane, root_pane_id: pane, group: waits ? "needs_you" : "seen", mark: "turn", wait: null, descendants_working: 0,
    agent_kind: "claude", title: pane, place: null, device_label: null, changed_at_unix_ms: 1, line: null, status_code: "question", demand: waits ? "question" : "",
    emphasized: waits, holds_notification: waits,
  };
}

function groups(...waiting: string[]): AgentGroup[] {
  return waiting.length > 0 ? [{ group: "needs_you", count: waiting.length, rows: waiting.map((pane) => agent(pane, true)) }] : [];
}

const listed = (over: Partial<ComputerTurn["own"]> = {}): ComputerTurn["own"] => ({ bot: [], mission: [], automation: [], ...over });

describe("settling one computer's notifications", () => {
  it("closes only that computer's notifications whose lines left its 내 차례, and gives its count", async () => {
    delivered = [
      { room: MAC, tag: "mac|w1:p1" }, { room: MAC, tag: "mac|w2:p1" }, { room: MAC, tag: "hide:mission|m1" },
      { room: MINI, tag: "mac|w2:p1" }, { room: MINI, tag: "hide:mission|m2" },
    ];
    await settleComputer(MAC, { groups: groups("w1:p1"), own: listed({ mission: ["m1"] }), count: 2 });
    expect(settles).toEqual([{ room: MAC, close: ["mac|w2:p1"], count: 2 }]);
  });

  it("asks nothing of a computer this phone takes no notices from, and nothing again for the same list", async () => {
    await settleComputer(OFF, { groups: [], own: listed(), count: 0 });
    expect(settles).toEqual([]);
    const turn = { groups: groups("w1:p1"), own: listed(), count: 1 };
    await settleComputer(MAC, turn);
    await settleComputer(MAC, turn);
    expect(settles).toHaveLength(1);
    // The app came to the front: the same list settles again, for notifications that arrived meanwhile.
    resetSettled();
    await settleComputer(MAC, turn);
    expect(settles).toHaveLength(2);
    await settleComputer(MAC, { ...turn, count: 3 });
    expect(settles.at(-1)!.count).toBe(3);
  });

  it("does nothing in a browser, which has no app notifications", async () => {
    vi.stubGlobal("location", { ...window.location, protocol: "https:" });
    await settleComputer(MAC, { groups: [], own: listed(), count: 0 });
    expect(settles).toEqual([]);
  });
});

describe("another computer's list as its watcher heard it", () => {
  it("counts its 내 차례 as the agents tab does, in the groups its core puts its own lines in", () => {
    const presence: Presence = {
      online: true, lastSeen: 1, gathered: groups("w1:p1", "w2:p1"),
      missions: [{ id: "m1" } as PhoneMission],
      asks: [{ id: "nightly", name: "nightly", once: false, reason: "failed" as never }],
      looks: [{ id: "weekly", name: "weekly", look_run: 3, records: [] }],
      ownGroups: { mission_asks: "needs_you", automation_asks: "needs_you", automation_looks: "done", desk_asks: "needs_you" },
    };
    const turn = presenceTurn(presence)!;
    expect(turn.count).toBe(4);
    expect(turn.own).toEqual({ bot: null, mission: ["m1"], automation: ["nightly", "weekly"] });
    expect(presenceTurn({ online: true, lastSeen: 1 }), "before its list came").toBeNull();
  });
});

describe("the sweep when the app opens", () => {
  /** A stand-in watcher the test drives. */
  function watcher() {
    const watched = new Map<string, (presence: Presence) => void>();
    const watch: SweepWatch = (host, changed) => {
      watched.set(host.room, changed);
      return () => { watched.delete(host.room); };
    };
    return { watch, watched };
  }
  const host = (room: string) => ({ room, name: room.slice(0, 1), noiseKey: "k", credential: "c", protocol: 1, lastSeen: null });
  const flush = async () => { for (let index = 0; index < 5; index++) await Promise.resolve(); };

  it("asks every other computer whose notices the phone opens, settles each once its list came, and stops", async () => {
    const { watch, watched } = watcher();
    delivered = [{ room: MINI, tag: "mac|w9:p1" }];
    const stop = sweepComputers([host(MAC), host(MINI), host(OFF)], MAC, rooms, watch);
    expect([...watched.keys()], "not the open computer, not one it takes no notices from").toEqual([MINI]);
    watched.get(MINI)!({ online: true, lastSeen: 1 });
    await flush();
    expect(settles, "nothing before its list came").toEqual([]);
    watched.get(MINI)!({ online: true, lastSeen: 1, gathered: groups(), asks: [], looks: [] });
    await flush();
    expect(settles).toEqual([{ room: MINI, close: ["mac|w9:p1"], count: 0 }]);
    expect(watched.has(MINI), "still listening for the frames that did not come").toBe(true);
    watched.get(MINI)!({ online: true, lastSeen: 1, gathered: groups(), asks: [], looks: [], missions: [], botAsks: [] });
    await flush();
    expect(watched.has(MINI), "every frame came").toBe(false);
    stop();
  });

  it("stops listening to a computer out of reach after a while, and all at once when the app leaves the front", () => {
    vi.useFakeTimers();
    const { watch, watched } = watcher();
    sweepComputers([host(MINI)], MAC, rooms, watch);
    vi.advanceTimersByTime(SWEEP_LISTEN_MS - 1);
    expect(watched.has(MINI)).toBe(true);
    vi.advanceTimersByTime(1);
    expect(watched.has(MINI)).toBe(false);
    const stop = sweepComputers([host(MINI)], MAC, rooms, watch);
    stop();
    expect(watched.size).toBe(0);
  });
});
