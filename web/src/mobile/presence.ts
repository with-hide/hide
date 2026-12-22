import type { PairedHost } from "./hosts";
import { botTilesOf, gatheredOf, type BotTileOf, type OwnFrames } from "./gather";
import { ASKS, missionsOnWire, refusalOf, type AgentGroup, type NoticeStanding, type PhoneNotices, type PhoneUsage, type ServerFrame } from "./protocol";
import { RelaySocket } from "./relaySocket";
import { Acks, ASKS_ACKS } from "./acks";

export type Presence = {
  online: boolean;
  /** Its 내 차례 as its core counts it (its notice list's `needs_you`), once its list came. */
  needs?: number;
  working?: number;
  lastSeen: number | null;
  /** The name its last hello gave it (`mac_name`), which the phone keeps in place of the one it saved. */
  name?: string;
  protocolMismatch?: number;
  revoked?: boolean;
  /** Its last list's groups for the gathered view (`gather.ts`); absent until a list arrived and once the socket closed. */
  gathered?: AgentGroup[];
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
  /** Its agents' usage, from its last `usage` frame; absent until one came and from a computer that sends none. */
  usage?: PhoneUsage;
};

/**
 * One list observer, owned by a visible picker or the visible gathered view; it sends no command and keeps only the groups the
 * gathered view draws. A revoked host is never watched.
 */
export function watchHost(host: PairedHost & { credential: string }, changed: (presence: Presence) => void): () => void {
  let ended = false;
  let socket: RelaySocket | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let lastSeen = host.lastSeen;
  let name: string | undefined;
  let attempt = 0;
  const clear = () => { if (timer) clearTimeout(timer); timer = null; };
  const open = () => {
    if (ended) return;
    let heard = Date.now();
    let denied = false;
    let protocolMismatch: number | undefined;
    let revoked = false;
    // The list, the automations and the missions arrive in separate frames; each keeps the others' last value.
    let listed: Pick<Presence, "working" | "gathered" | "omitted"> = {};
    let frames: OwnFrames = { missions: null, automations: null, bots: null };
    let bots: BotTileOf[] | undefined;
    let notices: PhoneNotices | undefined;
    let noticeStanding: NoticeStanding | undefined;
    let usage: PhoneUsage | undefined;
    const tell = () => changed({ online: true, lastSeen, ...(name ? { name } : {}), ...listed, frames, ...(bots ? { bots } : {}), ...(notices ? { notices, needs: notices.needs_you } : {}), ...(noticeStanding ? { noticeStanding } : {}), ...(usage ? { usage } : {}) });
    const ws = new RelaySocket(host, (protocol) => { denied = true; protocolMismatch = protocol; }, () => undefined);
    socket = ws;
    // It asks to be paced like the phone's own session, and confirms what it reads to a computer that does (`acks.ts`).
    const acks = new Acks();
    const confirm = (ack: string) => {
      if (ws.readyState !== WebSocket.OPEN) return;
      try { ws.send(ack); } catch { ws.close(); }
    };
    ws.onopen = () => ws.send(JSON.stringify({ client_kind: "phone", token: host.credential, ...ASKS_ACKS, ...ASKS }));
    const read = (event: MessageEvent) => {
      heard = Date.now();
      try {
        const frame = JSON.parse(String(event.data)) as ServerFrame;
        if (frame.type === "hello") { acks.hello(frame); attempt = 0; lastSeen = Date.now(); name = frame.mac_name || name; changed({ online: true, lastSeen, ...(name ? { name } : {}) }); }
        if (frame.type === "agents") {
          listed = {
            working: frame.groups.find((g) => g.group === "working")?.count ?? 0,
            gathered: gatheredOf(frame.groups),
            omitted: frame.omitted ?? 0,
          };
          tell();
        }
        // Before its list, a computer is still connecting: its own lines wait for the list rather than stand alone.
        if (frame.type === "automations") {
          frames = { ...frames, automations: frame.items };
          if (listed.gathered) tell();
        }
        if (frame.type === "missions") {
          frames = { ...frames, missions: missionsOnWire(frame.items) };
          if (listed.gathered) tell();
        }
        if (frame.type === "bots") {
          frames = { ...frames, bots: { bots: frame.bots, rows: frame.rows, asks: frame.asks, resting: frame.resting } };
          bots = botTilesOf(frame.bots);
          if (listed.gathered) tell();
        }
        if (frame.type === "notices") {
          notices = { items: frame.items, omitted: frame.omitted, needs_you: frame.needs_you };
          if (listed.gathered) tell();
        }
        if (frame.type === "notice_state") {
          noticeStanding = { tags: frame.tags, complete: frame.complete };
          if (listed.gathered) tell();
        }
        if (frame.type === "usage") {
          usage = { preferences: frame.preferences, agents: frame.agents };
          if (listed.gathered) tell();
        }
        if (frame.type === "refused") { denied = frame.reason !== "mobile_off"; revoked = refusalOf(frame.reason) === "revoked"; ws.close(); }
      } catch { ws.close(); }
    };
    ws.onmessage = (event) => acks.take(() => read(event), confirm);
    const health = () => {
      if (Date.now() - heard >= 30_000) { ws.close(); return; }
      if (ws.readyState === WebSocket.OPEN) {
        try { ws.send(JSON.stringify({ type: "ping", id: 0 })); } catch { ws.close(); return; }
      }
      timer = setTimeout(health, 10_000);
    };
    timer = setTimeout(health, 10_000);
    ws.onclose = () => {
      clear(); socket = null;
      changed({ online: false, lastSeen, ...(name ? { name } : {}), protocolMismatch, ...(revoked ? { revoked } : {}) });
      if (!ended && !denied) timer = setTimeout(open, Math.min(10_000, 1000 * 2 ** Math.min(attempt++, 4)) * (0.75 + Math.random() * 0.5));
    };
  };
  open();
  return () => {
    ended = true; clear();
    if (socket) { socket.onclose = socket.onmessage = socket.onopen = null; socket.close(); socket = null; }
  };
}
