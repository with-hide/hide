import { describe, expect, it } from "vitest";
import type { Peer, PeerHide } from "./pairing";
import { behind, historyVersion, updateBox } from "./peerUpdate";
import { blankPeer } from "./blankRows";

// issue 3786: what this computer shows of a paired computer whose Hide is older, from what its core read of it.

function peer(hide: Partial<PeerHide> | null, over: Partial<Peer> = {}): Peer {
  return { ...blankPeer(),
    key: "ab".repeat(32),
    device_id: "mini",
    name: "Mac mini",
    opens: "active",
    connected: true,
    hide: hide === null ? undefined : { version: "1.3.2", older: true, takes: "auto", auto_match: false, tells: true, ...hide },
    ...over,
  };
}

describe("an older paired computer", () => {
  it("is behind only while connected and its release is older", () => {
    expect(behind(peer({}))).toBe(true);
    expect(behind(peer({ older: false }))).toBe(false);
    expect(behind(peer({}, { connected: false }))).toBe(false);
    expect(behind(peer(null))).toBe(false);
    expect(behind(null)).toBe(false);
    // A Hide this computer started there over SSH is kept at this computer's build by this computer (B23).
    expect(behind(peer({}), true)).toBe(false);
    expect(updateBox(peer({}), true)).toBeNull();
  });

  it("leads Help with its update, or the one line, by how its Hide takes one", () => {
    expect(updateBox(peer({}))).toEqual({ kind: "update", version: "1.3.2", autoMatch: false });
    expect(updateBox(peer({ auto_match: true }))).toEqual({ kind: "update", version: "1.3.2", autoMatch: true });
    expect(updateBox(peer({ takes: "source", version: "1.3.2-main.abc" }))).toEqual({ kind: "source", version: "1.3.2-main.abc" });
    // An official install whose update needs a person there, and one this computer does not open, take no button.
    expect(updateBox(peer({ takes: "manual" }))).toEqual({ kind: "manual", version: "1.3.2" });
    expect(updateBox(peer({}, { opens: null, opened_by: "active" }))).toEqual({ kind: "manual", version: "1.3.2" });
    expect(updateBox(peer({ older: false }))).toBeNull();
  });

  it("says where an update it was asked for stands, and why one did not happen", () => {
    expect(updateBox(peer({}, { update: "there_asked" }))).toEqual({ kind: "updating", version: "1.3.2" });
    expect(updateBox(peer({}, { update: "updating" }))).toEqual({ kind: "updating", version: "1.3.2" });
    expect(updateBox(peer({}, { update: "update_none_newer" }))).toEqual({ kind: "failed", version: "1.3.2", reason: "pairing.update.noneNewer", autoMatch: false });
    expect(updateBox(peer({}, { update: "update_check_failed" }))?.kind).toBe("failed");
    expect(updateBox(peer({}, { update: "update_download_failed" }))?.kind).toBe("failed");
    expect(updateBox(peer({}, { update: "update_not_installed" }))?.kind).toBe("failed");
  });

  it("opens the update history at its release, a build from source at the release it was made on", () => {
    expect(historyVersion("1.3.2")).toBe("1.3.2");
    expect(historyVersion("1.4.1-rc.2")).toBe("1.4.1-rc.2");
    expect(historyVersion("1.3.2-main.abc")).toBe("1.3.2");
  });
});
