import { describe, expect, it } from "vitest";
import { initializeInterfaceI18n } from "../i18n/instance";
import type { PhoneRow } from "../mobileSettings";
import type { Peer } from "../pairing";
import type { Device } from "../snapshot";
import { deviceRowLine, peerLine, phoneRowLine } from "./rowLines";
import { blankDevice, blankPeer, blankRemoteStatus } from "../blankRows";

// What a device row of Settings › 기기 says, in the words the operator reads (mission-127, Doop ① ②).
const t = initializeInterfaceI18n("ko").getFixedT(null, "translation");
const peer = (over: Partial<Peer> = {}): Peer => ({ ...blankPeer(), key: "ab".repeat(32), device_id: "pc", name: "Windows PC", opens: "active", opened_by: null, connected: true, path: "direct", reason: null, update: null, ...over });
const device = (over: Partial<Device> = {}): Device => ({ ...blankDevice(), id: "mini", label: "Mac mini", kind: "remote", state: "ready", message: null, ssh_alias: "mini", agent_count: 0, test: null, ...over }) as Device;
const phone = (over: Partial<PhoneRow> = {}): PhoneRow => ({ id: "p1", name: "iPhone", last_seen_ms: 0, connected: true, notifications: "on", revoke_at_ms: 7 * 86_400_000, ...over });

describe("a paired Hide's row", () => {
  it("says its system with ● 연결됨 while connected, and nothing of the road", () => {
    expect(peerLine(peer({ path: "relay" }), "Windows", undefined, false, t)).toEqual({ line: "Windows", warn: false, dimmed: false, status: { tone: "live", text: "연결됨" }, action: null });
  });

  it("puts a problem in the warning sentence with the one action that answers it", () => {
    expect(peerLine(peer({ connected: false, path: null, reason: "relay_unreachable" }), "Windows", undefined, false, t)).toMatchObject({ line: "중계에 닿지 않아요", warn: true, status: null, action: "retry" });
    expect(peerLine(peer({ connected: false, path: null, update: "there" }), null, undefined, false, t)).toMatchObject({ line: "그 컴퓨터의 Hide가 오래됐어요", warn: true, action: "update_there" });
    expect(peerLine(peer({ opens: "unpaired", connected: false }), null, undefined, false, t)).toMatchObject({ warn: true, action: "remove_outgoing" });
  });

  it("offers no press for a machine simply not connected, which Hide reaches again by itself", () => {
    expect(peerLine(peer({ connected: false, path: null }), "Linux", undefined, false, t)).toEqual({ line: "Linux", warn: false, dimmed: false, status: { tone: "off", text: "연결 안 됨" }, action: null });
  });

  it("dims a machine the other side stopped, and offers 다시 켜기 for one this side stopped", () => {
    expect(peerLine(peer({ opens: "paused_there", connected: false }), "macOS", undefined, false, t)).toMatchObject({ dimmed: true, warn: false, status: { tone: "stopped", text: "멈춤" }, action: null });
    expect(peerLine(peer({ opens: "paused", connected: false }), "macOS", undefined, false, t)).toMatchObject({ line: "macOS · 이 컴퓨터가 멈춤", dimmed: false, action: "resume_outgoing" });
  });

  it("says that logging in reconnects a switched Mac nobody is logged in to", () => {
    expect(peerLine(peer({ connected: false, path: null }), "macOS", undefined, true, t)).toMatchObject({ warn: true, action: null });
  });
});

describe("a device reached over SSH or WSL, and this computer", () => {
  it("says this computer's system and that it is this one, with no state", () => {
    expect(deviceRowLine(device({ id: "local", kind: "local", state: "local" }), undefined, true, "macOS", null, false, t)).toEqual({ line: "macOS · 이 컴퓨터", warn: false, dimmed: false, status: null });
  });

  it("says a connected device's system and ● 연결됨, and why it is not connected as the warning", () => {
    const connected = { ...blankRemoteStatus(), target_id: "mini", state: "connected", message: null };
    expect(deviceRowLine(device(), connected, false, "macOS", null, false, t)).toMatchObject({ line: "macOS", warn: false, status: { tone: "live" } });
    const down = { ...blankRemoteStatus(), target_id: "mini", state: "unavailable", message: null };
    expect(deviceRowLine(device({ state: "unavailable" }), down, false, "macOS", "로그인 필요", true, t)).toEqual({ line: "로그인 필요", warn: true, dimmed: false, status: null });
  });
});

describe("a phone's row", () => {
  it("says what the operator would read and its state, and a phone paired the old Tailscale way asks for the QR again", () => {
    expect(phoneRowLine(phone(), 0, t, "ko")).toMatchObject({ warn: false, status: { tone: "live" } });
    expect(phoneRowLine(phone({ connected: false }), 0, t, "ko")).toMatchObject({ status: { tone: "off" } });
    expect(phoneRowLine(phone({ connected: false, rescan: true }), 0, t, "ko")).toEqual({ line: "QR을 다시 찍어 주세요", warn: true, dimmed: false, status: null });
  });
});
