import type { PairedHost } from "./hosts";
import { asksOf, botAsksOf, botTilesOf, gatheredOf, looksOf, missionAsksOf, type BotTileOf, type GatheredAsk, type GatheredBotAsk, type GatheredLook } from "./gather";
import { LEGACY_OWN_GROUPS, missionsOnWire, refusalOf, withOwnFrame, type AgentGroup, type NoticeStanding, type OwnGroups, type OwnKnown, type PhoneMission, type ServerFrame } from "./protocol";
import { RelaySocket } from "./relaySocket";

export type Presence = {
  online: boolean;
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
  /** Its automations that stopped for a person, from its last automations frame: more of 내 차례 in the gathered view. */
  asks?: GatheredAsk[];
  /** Its once automations whose run ended, from its last automations frame: more of 내 차례 in the gathered view (mission-104 S-5). */
  looks?: GatheredLook[];
  /** Its missions that are their own 내 차례 item, from its last missions frame, as the computer counts them: more of 내 차례 in the gathered view. */
  missions?: PhoneMission[];
  /** Every mission of its last missions frame, from which its rows take their mission chips as on its own list (mission-131). */
  rowMissions?: PhoneMission[];
  /** Its Hide Bot threads' questions, from its last bots frame: more of 내 차례 in the gathered view (PRD Hide Bot 2 B37). */
  botAsks?: GatheredBotAsk[];
  /** Its Hide Bot bots, from its last bots frame: their tiles in the 에이전트 tab's bot section of the gathered view (mission-131). */
  bots?: BotTileOf[];
  /** The group its core puts each kind of these lines in, from its last missions, automations or bots frame. */
  ownGroups?: OwnGroups;
  /** Each own kind's lines as its frames told them, whole or not (`withOwnFrame`), for the app's cleanup and icon number. */
  ownKnown?: OwnKnown;
  /** Its notices to this app that still stand, from its last `notice_state` frame, for the app's cleanup. */
  noticeStanding?: NoticeStanding;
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
    let listed: Pick<Presence, "needs" | "working" | "gathered" | "omitted"> = {};
    let asks: GatheredAsk[] | undefined;
    let looks: GatheredLook[] | undefined;
    let missions: PhoneMission[] | undefined;
    let rowMissions: PhoneMission[] | undefined;
    let botAsks: GatheredBotAsk[] | undefined;
    let bots: BotTileOf[] | undefined;
    let ownGroups: OwnGroups | undefined;
    let ownKnown: OwnKnown = {};
    let noticeStanding: NoticeStanding | undefined;
    const tell = () => changed({ online: true, lastSeen, ...(name ? { name } : {}), ...listed, ...(asks ? { asks } : {}), ...(looks ? { looks } : {}), ...(missions ? { missions } : {}), ...(rowMissions ? { rowMissions } : {}), ...(botAsks ? { botAsks } : {}), ...(bots ? { bots } : {}), ...(ownGroups ? { ownGroups } : {}), ownKnown, ...(noticeStanding ? { noticeStanding } : {}) });
    const ws = new RelaySocket(host, (protocol) => { denied = true; protocolMismatch = protocol; }, () => undefined);
    socket = ws;
    ws.onopen = () => ws.send(JSON.stringify({ client_kind: "phone", token: host.credential }));
    ws.onmessage = (event) => {
      heard = Date.now();
      try {
        const frame = JSON.parse(String(event.data)) as ServerFrame;
        if (frame.type === "hello") { attempt = 0; lastSeen = Date.now(); name = frame.mac_name || name; changed({ online: true, lastSeen, ...(name ? { name } : {}) }); }
        if (frame.type === "agents") {
          listed = {
            needs: frame.groups.find((g) => g.group === "needs_you")?.count ?? 0,
            working: frame.groups.find((g) => g.group === "working")?.count ?? 0,
            gathered: gatheredOf(frame.groups),
            omitted: frame.omitted ?? 0,
          };
          tell();
        }
        // Before its list, a computer is still connecting: its automations' and missions' asks wait for the list rather than stand alone.
        if (frame.type === "automations" || frame.type === "missions" || frame.type === "bots") {
          ownGroups = frame.own_groups ?? LEGACY_OWN_GROUPS;
          ownKnown = withOwnFrame(ownKnown, frame);
        }
        if (frame.type === "automations") {
          asks = asksOf(frame.items, frame.asks ?? []);
          looks = looksOf(frame.items, frame.looks ?? []);
          if (listed.gathered) tell();
        }
        if (frame.type === "missions") {
          missions = missionAsksOf(frame.items, frame.asks ?? []);
          rowMissions = missionsOnWire(frame.items);
          if (listed.gathered) tell();
        }
        if (frame.type === "bots") {
          botAsks = botAsksOf(frame.bots, frame.asks ?? []);
          bots = botTilesOf(frame.bots);
          if (listed.gathered) tell();
        }
        if (frame.type === "notice_state") {
          noticeStanding = { tags: frame.tags, complete: frame.complete };
          if (listed.gathered) tell();
        }
        if (frame.type === "refused") { denied = frame.reason !== "mobile_off"; revoked = refusalOf(frame.reason) === "revoked"; ws.close(); }
      } catch { ws.close(); }
    };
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
