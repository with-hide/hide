import type { PairedHost } from "./hosts";
import { botTilesOf, gatheredOf, type BotTileOf, type OwnFrames } from "./gather";
import { overReadings } from "./usageModel";
import { ASKS, missionsOnWire, refusalOf, type AgentGroup, type NoticeStanding, type PhoneDevice, type PhoneMessage, type PhoneNotices, type PhoneUsage, type ServerFrame } from "./protocol";
import { RelaySocket } from "./relaySocket";
import { Acks, ASKS_ACKS } from "./acks";
import { Outgoing } from "./outgoing";
import { awayClock, type Away } from "./link";
import { dropFrames, FIRST_LISTS_PING, keepFrame, KEPT_TYPES, type KeptFrame } from "./keptList";

export type Presence = {
  online: boolean;
  /** It has sent everything it sends at first on this connection, so what is not here it has none of (`overLast`). */
  whole?: true;
  /** While not `online`, how far the loss has come (`link.ts`); absent once it is known to take no connection (revoked, another protocol). */
  away?: Away;
  /** Its 내 차례 as its core counts it (its notice list's `needs_you`), once its list came. */
  needs?: number;
  working?: number;
  lastSeen: number | null;
  /** The name its last hello gave it (`mac_name`), which the phone keeps in place of the one it saved. */
  name?: string;
  protocolMismatch?: number;
  revoked?: boolean;
  /** Its last list's groups for the gathered view (`gather.ts`); absent until a list arrived. */
  gathered?: AgentGroup[];
  /** The devices it reaches, from its last list, for a row that waits on one that is away. */
  devices?: readonly PhoneDevice[];
  /** Sends a person's Done to this computer over the line that watches it, while that is up, and says whether it took it. */
  finishTurn?: (done: HumanTurnDone) => Promise<boolean>;
  /** The agents its last list left out to fit one relay message, which the gathered view says it does not show. */
  omitted?: number;
  /**
   * Its own lines' words as its last missions, automations and bots frames carried them: its missions, from which its rows also take
   * their mission chips as on its own list (mission-131), its automations, and Hide Bot's lines.
   */
  frames?: OwnFrames;
  /** Its Hide Bot bots, from its last bots frame: their tiles in the 에이전트 tab's bot section of the gathered view (mission-131). */
  bots?: BotTileOf[];
  /**
   * Its core's notice list from its last `notices` frame: where each of its own lines stands in the gathered view (`ownRowsOf`), and
   * 내 차례's whole count, for the 에이전트 tab, the app's cleanup and the icon number.
   */
  notices?: PhoneNotices;
  /** Its notices to this app that still stand, from its last `notice_state` frame, for the app's cleanup. */
  noticeStanding?: NoticeStanding;
  /** Its agents' usage, from its last `usage` frame; absent until one came, and null from a computer from before it, which sends none. */
  usage?: PhoneUsage | null;
};

type HumanTurnDone = Extract<PhoneMessage, { type: "human_turn_done" }>;

/** What a computer's frames say of it, apart from its connection. */
type Said = Omit<Presence, "online" | "whole" | "away" | "lastSeen" | "name" | "protocolMismatch" | "revoked" | "finishTurn">;

const NO_FRAMES: OwnFrames = { missions: null, automations: null, bots: null };

/** What is known of a computer once `frame` came, over what the frames before it said; the same object for a frame that says nothing of its list. */
function hears(said: Said, frame: ServerFrame): Said {
  switch (frame.type) {
    case "hello":
      return frame.look_code === true ? said : { ...said, usage: null };
    case "agents":
      return { ...said, working: frame.groups.find((g) => g.group === "working")?.count ?? 0, gathered: gatheredOf(frame.groups), devices: frame.devices, omitted: frame.omitted ?? 0 };
    case "automations":
      return { ...said, frames: { ...(said.frames ?? NO_FRAMES), automations: frame.items } };
    case "missions":
      return { ...said, frames: { ...(said.frames ?? NO_FRAMES), missions: missionsOnWire(frame.items) } };
    case "bots":
      return { ...said, frames: { ...(said.frames ?? NO_FRAMES), bots: { bots: frame.bots, rows: frame.rows, asks: frame.asks, resting: frame.resting } }, bots: botTilesOf(frame.bots) };
    case "notices":
      return { ...said, notices: { items: frame.items, omitted: frame.omitted, needs_you: frame.needs_you }, needs: frame.needs_you };
    case "notice_state":
      return { ...said, noticeStanding: { tags: frame.tags, complete: frame.complete } };
    case "usage":
      return { ...said, usage: { preferences: frame.preferences, agents: frame.agents } };
    default:
      return said;
  }
}

/** A computer as this phone kept it (`keptList.ts`), before its own connection said anything; null when nothing was kept. */
export function keptPresence(host: PairedHost, kept: readonly KeptFrame[]): Presence | null {
  const said = kept.reduce(hears, {} as Said);
  return said.gathered ? { ...said, online: false, away: "retrying", lastSeen: host.lastSeen } : null;
}

/** `last` as it stands while nobody watches it, and as the watch starts again: its rows at the first step of a loss (`link.ts`). */
export function atRest(last: Presence): Presence | null {
  if (last.protocolMismatch !== undefined) return last;
  return last.gathered ? { ...last, whole: undefined, online: false, away: "retrying" } : null;
}

/**
 * What is drawn of a computer: what its connection says now over what it last said, which stands through a short loss and until the
 * computer has said everything it says at first (`whole`). One out of reach for good (`unreachable`), let go or of another protocol takes its rows with it (B62).
 */
export function overLast(last: Presence | undefined, now: Presence): Presence {
  // Its usage is never settled by what it did not say: it sends it at first only when it knows it, and unread limits as `loading`.
  const usage = now.usage ? overReadings(now.usage, last?.usage) : now.usage === undefined ? last?.usage : null;
  if (now.online && now.whole) return { ...now, usage };
  if (!last?.gathered || (!now.online && (now.away === undefined || now.away === "unreachable"))) return now;
  const before = last.frames ?? NO_FRAMES;
  const frames = now.frames ? { missions: now.frames.missions ?? before.missions, automations: now.frames.automations ?? before.automations, bots: now.frames.bots ?? before.bots } : before;
  // Not which notices stand (`noticeStanding`): that is the computer's own word of now, never of before.
  const { needs, working, gathered, devices, omitted, bots, notices } = last;
  return { needs, working, gathered, devices, omitted, bots, notices, ...now, usage, frames };
}

/**
 * One list observer, owned by a visible picker or the visible gathered view; it keeps only the groups the gathered view draws and sends
 * one command, a person's Done on a row of its computer (`finishTurn`). A revoked host is never watched.
 */
export function watchHost(host: PairedHost & { credential: string }, changed: (presence: Presence) => void): () => void {
  let ended = false;
  let socket: RelaySocket | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let lastSeen = host.lastSeen;
  let name: string | undefined;
  let attempt = 0;
  // What a loss changes is said by its steps: the first on the loss itself, the rest as it lasts.
  let away: Away = "retrying";
  const lost = (more: Partial<Presence> = {}) => changed({ online: false, away, lastSeen, ...(name ? { name } : {}), ...more });
  const clock = awayClock((step) => { away = step; if (step !== "retrying") lost(); });
  const clear = () => { if (timer) clearTimeout(timer); timer = null; };
  // The Dones on their way, answered by their request, and as not taken once the line that carries them is gone.
  const asked = new Map<string, (ok: boolean) => void>();
  const answered = (requestId: string | undefined, ok: boolean) => {
    asked.get(requestId ?? "")?.(ok);
    asked.delete(requestId ?? "");
  };
  const unanswered = () => { for (const requestId of [...asked.keys()]) answered(requestId, false); };
  const open = () => {
    if (ended) return;
    clock.lost();
    let heard = Date.now();
    let denied = false;
    let protocolMismatch: number | undefined;
    let revoked = false;
    let said: Said = {};
    let whole = false;
    const came = new Set<string>();
    const finishTurn: Presence["finishTurn"] = (done) => new Promise((settle) => {
      if (ws.readyState !== WebSocket.OPEN) return settle(false);
      asked.set(done.request_id, settle);
      if (!out.press(done)) answered(done.request_id, false);
    });
    const tell = () => changed({ online: true, lastSeen, ...(name ? { name } : {}), ...said, ...(whole ? { whole } : {}), finishTurn });
    const ws = new RelaySocket(host, (protocol) => { denied = true; protocolMismatch = protocol; }, () => undefined);
    socket = ws;
    // It asks to be paced like the phone's own session, and confirms what it reads to a computer that does (`acks.ts`).
    const acks = new Acks();
    const put = (text: string) => {
      if (ws.readyState !== WebSocket.OPEN) return;
      try { ws.send(text); } catch { ws.close(); }
    };
    // It counts what it sends as the session does (`outgoing.ts`); it sends no file and no sound.
    const out: Outgoing = new Outgoing(put, () => out.ping(FIRST_LISTS_PING), () => undefined);
    ws.onopen = () => out.first({ client_kind: "phone", token: host.credential, ...ASKS_ACKS, ...ASKS });
    const read = (text: string) => {
      heard = Date.now();
      try {
        const frame = JSON.parse(text) as ServerFrame;
        if (frame.type === "hello") { acks.hello(frame); attempt = 0; clock.rest(); lastSeen = Date.now(); name = frame.mac_name || name; changed({ online: true, lastSeen, ...(name ? { name } : {}), finishTurn }); out.ping(FIRST_LISTS_PING); }
        if (frame.type === "pong" && !whole) {
          whole = true;
          dropFrames(host, KEPT_TYPES.filter((type) => type !== "usage" && !came.has(type)));
          tell();
        }
        if (frame.type === "human_turn_result") answered(frame.request_id, frame.ok);
        came.add(frame.type);
        keepFrame(host, frame);
        const before = said;
        said = hears(said, frame);
        // Before its list, a computer is still connecting: its own lines wait for the list rather than stand alone.
        if (said !== before && said.gathered) tell();
        // The computer closes the socket once it hears that its refusal was read (`Acks.refused`).
        if (frame.type === "refused") { acks.refused(); denied = frame.reason !== "mobile_off"; revoked = refusalOf(frame.reason) === "revoked"; if (!denied) clock.refused(); }
        out.heard(frame);
      } catch { ws.close(); }
    };
    ws.onmessage = (event) => { const text = String(event.data); acks.take(text, () => read(text), put); };
    const health = () => {
      if (Date.now() - heard >= 30_000) { ws.close(); return; }
      out.ping(FIRST_LISTS_PING);
      timer = setTimeout(health, 10_000);
    };
    timer = setTimeout(health, 10_000);
    ws.onclose = () => {
      clear(); socket = null;
      unanswered();
      if (denied) clock.rest(); else clock.lost();
      lost(denied ? { away: undefined, protocolMismatch, ...(revoked ? { revoked } : {}) } : {});
      if (!ended && !denied) timer = setTimeout(open, Math.min(10_000, 1000 * 2 ** Math.min(attempt++, 4)) * (0.75 + Math.random() * 0.5));
    };
  };
  open();
  return () => {
    ended = true; clear(); clock.rest();
    if (socket) { socket.onclose = socket.onmessage = socket.onopen = null; socket.close(); socket = null; }
    unanswered();
  };
}
