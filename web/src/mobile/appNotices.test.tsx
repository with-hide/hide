// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { computerTurn, presenceTurn, resetSettled, settleComputer, sweepComputers, SWEEP_LISTEN_MS, useAppNoticeSweep, type SweepWatch } from "./appNotices";
import { watchHost, type Presence } from "./presence";
import type { AgentGroup, NoticeStanding, PhoneAgent, PhoneBotAsk, PhoneNotices } from "./protocol";

/** The sockets the real watcher opened; each is a stand-in the test speaks for as the computer. */
const sockets = vi.hoisted(() => [] as { onmessage: ((event: { data: string }) => void) | null }[]);
vi.mock("./relaySocket", () => ({
  RelaySocket: class {
    readyState = 1;
    onopen: unknown = null;
    onmessage: unknown = null;
    onclose: unknown = null;
    constructor() { sockets.push(this as never); }
    send() {}
    close() {}
  },
}));

// mission-126: the app closes a notification whose line left its computer's 내 차례 when the app opens, only that computer's,
// only a line's, only once its list came and only where the list is whole, and sets the icon number to every computer's
// 내 차례 count added (the native side adds them), or leaves it where a count cannot be known.

const MAC = "a".repeat(43);
const MINI = "b".repeat(43);
const OFF = "c".repeat(43);

type Settle = { room: string; close: string[]; count?: number };
let delivered: { room: string; tag: string }[];
let rooms: string[];
let settles: Settle[];
/** The native answers to `notices`, released by the test when it holds them back. */
let held: (() => void)[] | null;

beforeEach(() => {
  vi.stubGlobal("location", { ...window.location, protocol: "capacitor:" });
  delivered = [];
  rooms = [MAC, MINI];
  settles = [];
  held = null;
  resetSettled();
  vi.stubGlobal("Capacitor", {
    isPluginAvailable: (name: string) => name === "HidePush",
    nativePromise: async (_plugin: string, method: string, options?: Record<string, unknown>) => {
      if (method === "notices") {
        const answer = { rooms, delivered: [...delivered] };
        if (!held) return answer;
        return new Promise((resolve) => held!.push(() => resolve(answer)));
      }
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

/** 내 차례 with these agents' rows, counted `count` (more than the rows when the frame left some out). */
function groups(waiting: string[], count = waiting.length): AgentGroup[] {
  return count > 0 ? [{ group: "needs_you", count, rows: waiting.map((pane) => agent(pane, true)) }] : [];
}

/** A computer's notice list naming these own lines, 내 차례 counted `needsYou` as its core counts it, and its bots frame's questions. */
type Listed = { notices: PhoneNotices; asks: PhoneBotAsk[] };
function list(own: { missions?: string[]; asks?: string[]; bots?: string[]; omitted?: number } = {}, needsYou = 0): Listed {
  const alerts = { dot: false, count: true, push: true };
  const item = (kind: PhoneNotices["items"][number]["kind"], place: PhoneNotices["items"][number]["place"]) => ({ kind, place, group: "needs_you" as const, alerts });
  const bots = own.bots ?? [];
  return {
    notices: {
      items: [
        ...(own.missions ?? []).map((id) => item("mission_ask", { kind: "mission", device: "mac", id })),
        ...(own.asks ?? []).map((id) => item("automation_paused", { kind: "automation", device: "mac", id })),
        ...bots.map((_, index) => item("bot_thread_asks", { kind: "bot", device: "mac", bot: "hide", thread: index + 1 })),
      ],
      omitted: own.omitted ?? 0,
      needs_you: needsYou,
    },
    asks: bots.map((id, index) => ({ id, thread: index + 1, bot: "hide", ask: {} }) as never),
  };
}

/** A computer's turn from its list, `null` before its notice list came. */
function turnOf(waiting: AgentGroup[], omitted: number, listed: Listed | null, standing?: NoticeStanding): ReturnType<typeof computerTurn> {
  return computerTurn(waiting, omitted, listed?.notices ?? null, listed?.asks ?? null, standing ?? null);
}

/** What a watcher heard of a computer whose list, bots frame and notice list came. */
function heard(listed: Listed, waiting = groups([])): Presence {
  return { online: true, lastSeen: 1, gathered: waiting, omitted: 0, frames: { missions: null, automations: null, bots: { bots: [], rows: [], asks: listed.asks } }, notices: listed.notices };
}

describe("settling one computer's notifications", () => {
  it("closes only that computer's notices whose lines left, never a new phone's or the app's own, and gives its count", async () => {
    delivered = [
      { room: MAC, tag: "mac|w1:p1" }, { room: MAC, tag: "mac|w2:p1" }, { room: MAC, tag: "hide:mission|m1" }, { room: MAC, tag: "hide:mission|m9" },
      { room: MAC, tag: "|" }, { room: MAC, tag: "hide.demo" },
      { room: MINI, tag: "mac|w2:p1" }, { room: MINI, tag: "hide:mission|m2" },
    ];
    await settleComputer(MAC, turnOf(groups(["w1:p1"]), 0, list({ missions: ["m1"] }, 2)));
    expect(settles).toEqual([{ room: MAC, close: ["mac|w2:p1", "hide:mission|m9"], count: 2 }]);
  });

  it("closes no agent's notice when the list left agents out, yet counts what the group counted", async () => {
    delivered = [{ room: MAC, tag: "mac|w2:p1" }, { room: MAC, tag: "hide:mission|m9" }];
    await settleComputer(MAC, turnOf(groups(["w1:p1"], 3), 2, list({}, 3)));
    expect(settles).toEqual([{ room: MAC, close: ["hide:mission|m9"], count: 3 }]);
  });

  it("closes no own line's notice past the list's budget, counts what its core counted, and counts nothing before its list came", async () => {
    delivered = [{ room: MAC, tag: "hide:mission|m25" }];
    await settleComputer(MAC, turnOf(groups([]), 0, list({ missions: ["m1"], omitted: 1 }, 2)));
    expect(settles).toEqual([{ room: MAC, close: [], count: 2 }]);
    await settleComputer(MAC, turnOf(groups(["w1:p1"]), 0, null));
    expect(settles.at(-1), "no list yet: the icon keeps its number").toEqual({ room: MAC, close: [] });
  });

  it("asks nothing of a computer this phone takes no notices from, and nothing again for the same list until the app comes to the front", async () => {
    await settleComputer(OFF, turnOf([], 0, list()));
    expect(settles).toEqual([]);
    const turn = turnOf(groups(["w1:p1"]), 0, list({}, 1));
    await settleComputer(MAC, turn);
    await settleComputer(MAC, turn);
    expect(settles).toHaveLength(1);
    resetSettled();
    await settleComputer(MAC, turn);
    expect(settles).toHaveLength(2);
    await settleComputer(MAC, turnOf(groups(["w1:p1"], 3), 0, list({}, 3)));
    expect(settles.at(-1)!.count).toBe(3);
  });

  it("ends as the newest list says however the native answers come back, and a list from before the app left the front has no say", async () => {
    held = [];
    const partial = settleComputer(MAC, turnOf(groups(["w1:p1", "w2:p1"]), 0, null));
    const whole = settleComputer(MAC, turnOf(groups(["w1:p1", "w2:p1"]), 0, list({}, 2)));
    await vi.waitFor(() => expect(held).toHaveLength(1));
    await flush();
    expect(held, "one at a time").toHaveLength(1);
    held.shift()!();
    await vi.waitFor(() => expect(held).toHaveLength(1));
    held.shift()!();
    await Promise.all([partial, whole]);
    expect(settles, "the list that waited replaced the one in flight").toEqual([{ room: MAC, close: [], count: 2 }]);
    const late = settleComputer(MAC, turnOf(groups([]), 0, list()));
    await vi.waitFor(() => expect(held).toHaveLength(1));
    resetSettled();
    held.shift()!();
    await late;
    expect(settles).toHaveLength(1);
  });

  it("closes by the computer's whole set of what stands, nothing by a part of it, and never a new phone's notice or the app's own", async () => {
    delivered = [
      { room: MAC, tag: "mac|w1:p1" }, { room: MAC, tag: "hide:mission|m9" }, { room: MAC, tag: "hide:list|x" },
      { room: MAC, tag: "|" }, { room: MAC, tag: "hide.demo" }, { room: MINI, tag: "hide:mission|m9" },
    ];
    // The lists would keep m9 (still asked); the computer's set, which counts what the lists cannot, decides instead.
    await settleComputer(MAC, turnOf(groups([]), 0, list({ missions: ["m9"] }, 1), { tags: ["mac|w1:p1"], complete: true }));
    expect(settles).toEqual([{ room: MAC, close: ["hide:mission|m9", "hide:list|x"], count: 1 }]);
    await settleComputer(MAC, turnOf(groups([]), 0, list({ missions: ["m9"] }, 1), { tags: [], complete: false }));
    expect(settles.at(-1), "a part of the set").toEqual({ room: MAC, close: [], count: 1 });
  });

  it("does nothing in a browser, which has no app notifications", async () => {
    vi.stubGlobal("location", { ...window.location, protocol: "https:" });
    await settleComputer(MAC, turnOf([], 0, list()));
    expect(settles).toEqual([]);
  });
});

describe("another computer's list as its watcher heard it", () => {
  it("counts its 내 차례 as its core's notice list does, and nothing before its list or its notice list came", () => {
    const presence = heard(list({ missions: ["m1"], asks: ["nightly"] }, 4), groups(["w1:p1", "w2:p1"]));
    const turn = presenceTurn(presence)!;
    expect(turn.count).toBe(4);
    expect(turn.own).toEqual({ bot: [], mission: ["m1"], automation: ["nightly"] });
    expect(presenceTurn({ online: true, lastSeen: 1 }), "before its list came").toBeNull();
    expect(presenceTurn({ online: true, lastSeen: 1, gathered: groups([]) })!.count, "before its notice list").toBeNull();
    expect(presenceTurn({ ...presence, noticeStanding: { tags: ["mac|w1:p1"], complete: true } })!.standing).toEqual({ tags: ["mac|w1:p1"], complete: true });
    expect(turn.standing, "a computer that says none").toBeNull();
  });
});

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
const flush = async () => { for (let index = 0; index < 10; index++) await Promise.resolve(); };

describe("the sweep when the app opens", () => {
  it("asks every other computer whose notices the phone opens, settles each once its list came, and stops", async () => {
    const { watch, watched } = watcher();
    delivered = [{ room: MINI, tag: "mac|w9:p1" }];
    const stop = sweepComputers([host(MAC), host(MINI), host(OFF)], MAC, rooms, watch);
    expect([...watched.keys()], "not the open computer, not one it takes no notices from").toEqual([MINI]);
    watched.get(MINI)!({ online: true, lastSeen: 1 });
    await flush();
    expect(settles, "nothing before its list came").toEqual([]);
    watched.get(MINI)!({ online: true, lastSeen: 1, gathered: groups([]), omitted: 0 });
    await flush();
    expect(settles).toEqual([{ room: MINI, close: ["mac|w9:p1"] }]);
    expect(watched.has(MINI), "still listening for the frames that did not come").toBe(true);
    watched.get(MINI)!(heard(list()));
    await flush();
    expect(settles.at(-1), "its whole turn counts it").toEqual({ room: MINI, close: ["mac|w9:p1"], count: 0 });
    expect(watched.has(MINI), "every frame came").toBe(false);
    stop();
  });

  it("closes by a computer's set of what stands from the first list on, as that computer sends its frames", async () => {
    sockets.length = 0;
    // A batch whose lines were answered while another line (w3:p1) still waits, and the same batch tag from another computer.
    delivered = [{ room: MINI, tag: "hide:list|1234-1" }, { room: MINI, tag: "mac|w3:p1" }, { room: MAC, tag: "hide:list|1234-1" }];
    const stop = sweepComputers([host(MAC), host(MINI)], MAC, rooms, watchHost);
    const send = async (frame: unknown) => { sockets[0]!.onmessage!({ data: JSON.stringify(frame) }); await flush(); };
    // hided's order on connect: hello, the set, then the lists (hided/src/mobile/phone.rs, `run`).
    await send({ type: "hello" });
    await send({ type: "notice_state", tags: ["mac|w3:p1"], complete: true });
    await send({ type: "meta" });
    await send({ type: "agents", groups: groups(["w3:p1"]), devices: [], omitted: 0 });
    for (const frame of [{ type: "missions", items: [], failed: false }, { type: "prs" }, { type: "automations", items: [] }, { type: "bots", bots: [], rows: [], asks: [] }, { type: "notices", items: [], omitted: 0, needs_you: 1 }]) await send(frame);
    expect(settles.map((settle) => settle.close), "every settle by the set, the first included").toEqual(settles.map(() => ["hide:list|1234-1"]));
    expect(settles.every((settle) => settle.room === MINI)).toBe(true);
    expect(settles.at(-1)).toEqual({ room: MINI, close: ["hide:list|1234-1"], count: 1 });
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

  it("sweeps every computer from the start page's list, where none is open, and again each time the app comes back to the front", async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    const { watch, watched } = watcher();
    const hosts = [host(MAC), host(MINI)];
    function StartPage() { useAppNoticeSweep(hosts, null, watch); return null; }
    const root = createRoot(document.createElement("div"));
    await act(async () => root.render(<StartPage />));
    await act(flush);
    expect([...watched.keys()].sort()).toEqual([MAC, MINI]);
    held = [];
    watched.get(MAC)!(heard(list()));
    await act(async () => { await vi.waitFor(() => expect(held).toHaveLength(1)); });
    let hidden = true;
    vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
    await act(async () => { document.dispatchEvent(new Event("visibilitychange")); });
    expect(watched.size, "the app left the front").toBe(0);
    await act(async () => { held!.shift()!(); await flush(); });
    expect(settles, "a list read before the app left the front settles nothing").toEqual([]);
    held = null;
    hidden = false;
    await act(async () => { document.dispatchEvent(new Event("visibilitychange")); await flush(); });
    expect([...watched.keys()].sort()).toEqual([MAC, MINI]);
    await act(async () => root.unmount());
    expect(watched.size).toBe(0);
  });
});
