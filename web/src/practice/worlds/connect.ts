// The devices flow's world: one invented project with the learner's agent at work, and
// the Hosts of this computer's ~/.ssh/config, the What's new devices card's:
// `home-server` and `nas`, each a Linux machine that runs Hide. The machines
// cannot be on a practice screen, so hided's side is staged: the Hosts are
// listed (`status.ssh_hosts`), a Host chosen is read as running Hide
// (`pairing_look_ssh`), and 서버로 연결 pairs with it (`pairing_pair_ssh`),
// answered as hided answers this window (`pairingResult`). The machine is then
// a paired Hide, as the core tells it: a device with that machine's key and
// its row in Settings › Devices, connected. Nothing leaves the page.

import type { PairingResult, Peer } from "../../pairing";
import type { Device, SshHost } from "../../snapshot";
import type { CoreEvent, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, deskSnapshot, oneTabDesk, type DeskModel, type PracticePlace } from "./kit";
import { blankPeer } from "../../blankRows";

const PLACE: PracticePlace = { project: "hide-practice", label: "hide-practice", branch: "main" };

/** The Host the chapter picks, and the other one listed. */
export const HOST = "home-server";
const HOSTS: SshHost[] = [
  { alias: HOST, address: "me@192.168.0.20:22", added_as: null, problem: null },
  { alias: "nas", address: "me@192.168.0.30:22", added_as: null, problem: null },
];

/**
 * What the world can change: the desk, the Host read last and the request that asked (its answer is this window's
 * `pairingResult` until 서버로 연결 is pressed), and the Host paired by that press, with its request.
 */
export type ConnectModel = { desk: DeskModel; look: { alias: string; request: string } | null; paired: { alias: string; request: string } | null };

/** Whether a Host was connected as a server. */
export const paired = (model: ConnectModel) => model.paired !== null;

const TITLE = "Fix the checkout 500";

function initial(): ConnectModel {
  const lead = agent({ pane_id: "lead", identity_label: TITLE, agent_kind: "claude", group: "working", mark: "going", status_code: "working", activity: "working", elapsed: "4m" });
  return { desk: oneTabDesk({ id: "lead", agent: lead, title: TITLE }), look: null, paired: null };
}

/** A Host the list holds, and the request that asked about it. */
function asked(payload: CoreEvent["payload"]): { alias: string; request: string } | null {
  const alias = typeof payload.alias === "string" ? payload.alias : null;
  const request = typeof payload.request_id === "string" ? payload.request_id : null;
  return alias && request && HOSTS.some((host) => host.alias === alias) ? { alias, request } : null;
}

function apply(model: ConnectModel, event: CoreEvent): ConnectModel | null {
  switch (event.kind) {
    // A Host chosen in the list: hided reads it once, over an ssh that asks nobody.
    case "pairing_look_ssh": {
      const look = asked(event.payload);
      return look && !model.paired ? { ...model, look } : null;
    }
    // 서버로 연결: the two connect as Hides, with no words to compare.
    case "pairing_pair_ssh": {
      const pair = asked(event.payload);
      return pair && !model.paired ? { ...model, paired: pair } : null;
    }
    default: {
      const desk = applyDesk(model.desk, event);
      return desk ? { ...model, desk } : null;
    }
  }
}

/** hided's answer to this window's last pairing press: the pairing, else the look, as a Host that runs Hide on Linux. */
function answer(model: ConnectModel): PairingResult | null {
  if (model.paired) return { verb: "pair_ssh", ok: true, request_id: model.paired.request };
  if (model.look) return { verb: "look_ssh", ok: true, request_id: model.look.request, looked: { state: "ready", system: "linux" }, system: "linux", leaves: null };
  return null;
}

function snapshot(model: ConnectModel, nowMs: number): WorldSnapshot {
  const drawn = deskSnapshot([{ place: PLACE, model: model.desk }], PLACE.project, nowMs);
  const navigator = drawn.rest.navigator!;
  const local = navigator.devices![0]!;
  const alias = model.paired?.alias ?? null;
  // The core makes a device of a machine this one opens, under that machine's key (`peer_devices`).
  const key = "4f".repeat(32);
  const peer: Peer | null = alias ? { ...blankPeer(), key, device_id: alias, name: alias, system: "linux", opens: "active", opened_by: "active", connected: true, path: "direct", reason: null, update: null } : null;
  const machine: Device | null = alias ? { ...local, id: alias, label: alias, kind: "remote", state: "ready", ssh_alias: null, agent_count: 0, peer_key: key } : null;
  return {
    ...drawn,
    rest: {
      ...drawn.rest,
      navigator: { ...navigator, devices: machine ? [local, machine] : [local], peers: peer ? [peer] : [], peer_work: [] },
      status: {
        ...drawn.rest.status,
        remote: alias ? [{ target_id: alias, state: "connected", message: null, session: null, files: { root_path: null, state: "", entries: [], message: null, generation: 0 }, catalog: { state: "unavailable", refused: [] } }] : [],
        ssh_hosts: { state: "ready", hosts: HOSTS.map((host) => (host.alias === alias ? { ...host, added_as: alias } : host)), truncated: false, wsl: [], wsl_problem: null },
      },
      ui_state: { ...drawn.rest.ui_state, device_rail_visible: true },
    },
    frames: { pairingResult: answer(model) },
  };
}

const CLAUDE = "\x1b[38;2;215;119;87m";
const DIM = "\x1b[90m";
const BOLD = "\x1b[1m";
const RESET = "\x1b[0m";

function screen(): string {
  return [
    "", `${CLAUDE}✻${RESET} ${BOLD}Claude Code${RESET}`, `  ${DIM}~/${PLACE.project} · ${PLACE.branch}${RESET}`,
    "", `${DIM}>${RESET} Checkout returns a 500 when I pay. Fix it`, "",
    `${CLAUDE}●${RESET} ${BOLD}Update${RESET}(src/payment/checkout.ts)`, `  ${DIM}⎿  Catch the timeout and retry once${RESET}`, "",
    `${CLAUDE}✻${RESET} ${DIM}Running the payment tests… (esc to interrupt)${RESET}`,
  ].join("\r\n");
}

export const CONNECT_WORLD: PracticeWorld<ConnectModel> = {
  initial,
  apply,
  snapshot,
  panes: (model) => model.desk.panes.map((pane) => pane.id),
  screen,
};
