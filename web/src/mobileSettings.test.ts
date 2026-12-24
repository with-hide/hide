import { describe, expect, it } from "vitest";
import { initializeInterfaceI18n } from "./i18n/instance";
import { codeCountdown, phoneLine as phoneLineIn, phoneProblem as phoneProblemIn, phoneRoad, type MobileState, type PhoneRow } from "./mobileSettings";

// Korean is the wording Settings › Devices shipped with; the rules read the same under it.
const t = initializeInterfaceI18n("ko").getFixedT(null, "translation");
const english = initializeInterfaceI18n("en").getFixedT(null, "translation");
const phoneLine = (phone: PhoneRow, nowMs: number) => phoneLineIn(phone, nowMs, t, "ko");

const DAY = 24 * 60 * 60 * 1000;

function state(overrides: Partial<MobileState>): MobileState {
  return {
    relay: { state: "connected" },
    url: null,
    qr: null,
    code_expires_at_ms: null,
    phones: [],
    max_phones: 4,
    push_mode: "app_closed",
    now_ms: 0,
    ...overrides,
  };
}

describe("codeCountdown", () => {
  it("counts down from the daemon clock plus the time since the frame", () => {
    expect(codeCountdown(300_000, 0, 0)).toBe("5:00");
    expect(codeCountdown(300_000, 0, 61_000)).toBe("3:59");
    expect(codeCountdown(300_000, 0, 300_000)).toBeNull();
    expect(codeCountdown(null, 0, 0)).toBeNull();
  });
});

describe("phoneLine", () => {
  const phone: PhoneRow = { id: "p", name: "iPhone", last_seen_ms: 0, connected: false, notifications: "on", revoke_at_ms: 7 * DAY };

  // The row's state says 연결됨 beside it (Settings › Devices, operator review 2026-11-23), so a connected phone's line leaves the time out.
  it("leaves the time out while connected and carries the notification state", () => {
    expect(phoneLine({ ...phone, connected: true }, 3 * DAY)).toBe("알림 받는 중");
    expect(phoneLine({ ...phone, connected: true, notifications: "unasked" }, 3 * DAY)).toBe("");
  });

  it("counts the days to the seven-day revoke once away a day", () => {
    expect(phoneLine(phone, 3 * DAY)).toBe("3일 전 · 알림 받는 중 · 4일 뒤 자동 연결 해제");
    expect(phoneLine({ ...phone, notifications: "unasked" }, 60 * 60 * 1000)).toBe("1시간 전");
  });
});

describe("in English", () => {
  const phone: PhoneRow = { id: "p", name: "iPhone", last_seen_ms: 0, connected: false, notifications: "on", revoke_at_ms: 7 * DAY };

  it("words the phone row and its road without Korean", () => {
    expect(phoneLineIn(phone, 3 * DAY, english, "en")).toBe("3 days ago · Receiving notifications · Automatically revoked in 4 days");
    expect(phoneLineIn({ ...phone, connected: true, notifications: "off" }, 3 * DAY, english, "en")).toBe("Notifications off");
    expect(phoneRoad({ ...phone, connected: true, road: "direct" }, english)).toBe("Direct · Tailscale");
  });
});

describe("phoneRoad", () => {
  const phone: PhoneRow = { id: "p", name: "iPhone", last_seen_ms: 0, connected: true, notifications: "on", revoke_at_ms: 7 * DAY };

  // 연결 정보 names the road a connected phone came by, and nothing while it is away (mission-127).
  it("names the road only while the phone is connected", () => {
    expect(phoneRoad({ ...phone, road: "direct" }, t)).toBe("직접 · Tailscale");
    expect(phoneRoad({ ...phone, road: "relay" }, t)).toBe("Hide 중계 (도쿄)");
    expect(phoneRoad({ ...phone, connected: false, road: null }, t)).toBeNull();
    expect(phoneRoad({ ...phone, road: undefined }, t)).toBeNull();
  });
});

describe("phoneProblem", () => {
  const problem = (over: Partial<MobileState>) => phoneProblemIn(state(over), t);

  it("says nothing while the relay connects or works, or while it is not needed", () => {
    expect(problem({ relay: { state: "connecting" } })).toBeNull();
    expect(problem({ relay: { state: "connected" } })).toBeNull();
    expect(problem({ relay: { state: "off" } })).toBeNull();
  });

  it("names a relay that is down or refused, with the one thing to do about it", () => {
    expect(problem({ relay: { state: "retrying" } })).toEqual({ text: "중계에 닿지 않아요 · 다시 시도 중", action: "retry" });
    expect(problem({ relay: { state: "retrying", reason: "relay_certificate_untrusted" } })).toEqual({ text: "이 컴퓨터가 중계의 인증서를 신뢰하지 않아요 · 회사 보안 프로그램을 쓴다면 담당자에게 문의하세요", action: "retry" });
    expect(problem({ relay: { state: "refused", reason: "daily_limit" } })).toEqual({ text: "오늘의 중계 데이터 상한에 닿았어요", action: "retry" });
    expect(problem({ relay: { state: "refused", reason: "unsupported_version" } })?.action).toBe("update");
    expect(problem({ relay: { state: "refused", reason: "something_new" } })?.text).toBe("중계가 연결을 거부했어요 · 다시 시도 중");
  });
});
