import { expect, it } from "vitest";
import { computerTiles, numberedComputers, screenState, screenStateKey } from "./computers";
import { peerState, type Peer } from "./pairing";
import type { SnapshotRest } from "./snapshot";
import { blankPeer } from "./blankRows";

const peer = (over: Partial<Peer>): Peer => ({ ...blankPeer(), key: "k", device_id: "host-a", name: "studio", opens: "active", opened_by: null, connected: true, ...over });

// PRD device-connect-iroh D-37, B47: this computer, its devices and its
// paired machines are one group, numbered together; a paired machine's tile
// shows that computer's screen, a device's its part of this one.
it("numbers this computer, each device and each paired machine together, a paired machine's tile showing its screen", () => {
  const switched = peer({ key: "k-mini", device_id: "mini-host", name: "mini" });
  const opened = peer({ key: "k-win", device_id: "win-host", name: "win" });
  const rest = {
    navigator: {
      devices: [
        { id: "local", kind: "local", label: "This Mac" },
        { id: "ssh-box", kind: "remote", label: "box" },
        { id: "mini", kind: "remote", label: "mini", peer_key: "k-mini" },
      ],
      peers: [switched, opened, peer({ key: "k-in", device_id: "in-only", opens: null, opened_by: "active" })],
    },
  } as unknown as SnapshotRest;
  const tiles = computerTiles(rest);
  expect(tiles.map((tile) => [tile.id, tile.screen?.device_id ?? null])).toEqual([
    ["local", null],
    ["ssh-box", null],
    ["mini", "mini-host"],
    ["win-host", "win-host"],
  ]);
  expect([...numberedComputers(tiles)]).toEqual([[1, "local"], [2, "ssh-box"], [3, "mini"], [4, "win-host"]]);
});

// B21: each reason a screen cannot show has its own words.
it("says why a paired machine's screen cannot show", () => {
  expect(screenState(peer({}))).toBe("ready");
  expect(screenState(peer({ connected: false }))).toBe("not_connected");
  expect(screenState(peer({ opens: "paused" }))).toBe("paused");
  expect(screenState(peer({ opens: "paused_there" }))).toBe("paused_there");
  expect(screenState(peer({ update: "there" }))).toBe("update_there");
  // Asked to update, the screen still says which side must update, never that it is not connected.
  expect(screenState(peer({ update: "here_asked", connected: false }))).toBe("update_here");
  expect(screenState(peer({ update: "there_asked", connected: false }))).toBe("update_there");
  // Asked while the two are connected (issue 3786), the screen shows until that computer restarts into the update.
  expect(screenState(peer({ update: "there_asked" }))).toBe("ready");
  expect(screenState(peer({ update: "here_asked" }))).toBe("ready");
  expect(screenState(peer({ update: "there_asked", opens: "paused_there" }))).toBe("paused_there");
  // That computer's app did not update: its screen shows as before.
  expect(screenState(peer({ update: "update_download_failed" }))).toBe("ready");
  // While this computer updates the Hide there, its core restarts: the screen waits, as the row says, though the two are connected.
  expect(screenState(peer({ update: "updating" }))).toBe("updating");
  // A failed update leaves the Hide there running, and its screen shows.
  expect(screenState(peer({ update: "update_not_reached" }))).toBe("ready");
  expect(screenState(peer({ opens: "unpaired" }))).toBe("no_grant");
  expect(screenState(peer({ opens: "confirming", connected: false }))).toBe("confirming");
  // A pause of the direction only the other computer opens leaves this one's screen as its connection is.
  expect(screenState(peer({ opened_by: "paused" }))).toBe("ready");
});

// The stage reads the machine's one state, the row's (`peerState`): where both have words, they are the same words, in the same order.
it("says on the stage what the machine's row says first", () => {
  const rows = [{}, { connected: false }, { opens: "paused" }, { opens: "paused_there" }, { opens: "confirming", connected: false }, { update: "here" }, { update: "there" }, { update: "updating" }, { update: "there", opens: "paused" }, { update: "updating", opens: "confirming" }] as const;
  for (const row of rows) {
    const machine = peer(row);
    const state = screenState(machine);
    if (state === "ready" || state === "no_grant") continue;
    expect(screenStateKey(state), JSON.stringify(row)).toBe(peerState(machine).key);
  }
});

it("stops the stage at this computer's own grant when the row says a failed update or the other direction first", () => {
  // Each stage state is the one these machines had before the stage read the row's state.
  expect(screenState(peer({ opens: "paused", update: "update_not_reached" }))).toBe("paused");
  expect(screenState(peer({ opens: "paused_there", opened_by: "paused" }))).toBe("paused_there");
  expect(screenState(peer({ opens: "confirming", opened_by: "paused", connected: false }))).toBe("confirming");
  expect(screenState(peer({ opens: "confirming", opened_by: "paused" }))).toBe("confirming");
});
