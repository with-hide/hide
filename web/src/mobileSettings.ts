// The pure rules behind Settings › Devices' phone group (PRD mobile-companion
// B10, B14, B15, B29; settings-cleanup B58-B59; operator review 2026-11-23;
// mission-127): how the code countdown and a phone's row read, the road a
// connected phone came by, when the group says why phones cannot connect,
// and the phone push setting. hided owns every value; this only words what
// its `mobile` frame reported, so each rule is tested without a browser.

import type { TFunction } from "i18next";
import { formatRelativeTime } from "./i18n/format";
import type { MessageKey } from "./i18n/catalogs";
import type { InterfaceLanguage } from "./i18n/locale";

/** The iPhone app's App Store page, the same address the site's downloads page links (`site/public/downloads.js`, `APP_STORE_URL`). */
export const APP_STORE_URL = "https://apps.apple.com/app/hide-remote-coding-agents/id6832780181";

/** The Android app's Google Play page, the same address the site's downloads page links (`site/public/downloads.js`, `PLAY_STORE_URL`). */
export const PLAY_STORE_URL = "https://play.google.com/store/apps/details?id=me.grab.hide.android";

/** The daemon's `mobile` frame (hided/src/mobile/mod.rs `frame_value`). */
export type MobileState = {
  /** The relay link, which runs only while a phone is paired or the QR window wants a code. */
  relay: { state: "off" | "connecting" | "connected" | "retrying" | "refused" | "key_unavailable"; reason?: string };
  url: string | null;
  qr: string | null;
  code_expires_at_ms: number | null;
  phones: PhoneRow[];
  max_phones: number;
  push_mode: PushMode;
  now_ms: number;
};

export type PhoneRow = {
  id: string;
  /** The name it is shown under: the operator's choice, else the one it paired with. */
  name: string;
  /** The name it paired with, sent only once the operator renamed it; absent from a daemon older than renaming. */
  own_name?: string | null;
  last_seen_ms: number;
  connected: boolean;
  /** The road its session came by while it is connected (mission-127); absent from an older daemon. */
  road?: "direct" | "relay" | null;
  /** Paired the old Tailscale way: it connects no more until it scans the QR again (mission-127). */
  rescan?: boolean;
  notifications: "on" | "off" | "unasked";
  revoke_at_ms: number;
};

export type PushMode = "app_closed" | "always";

/** What 연결 정보 names as a connected phone's road, or null while it is not connected. */
export function phoneRoad(phone: PhoneRow, t: TFunction<"translation">): string | null {
  if (!phone.connected || !phone.road) return null;
  return t(phone.road === "direct" ? "mobileSetup.roadDirect" : "mobileSetup.roadRelay");
}

/** `m:ss` until the code expires, from the daemon's clock; null once expired. */
export function codeCountdown(expiresAtMs: number | null, daemonNowMs: number, elapsedSinceFrameMs: number): string | null {
  if (expiresAtMs === null) return null;
  const left = Math.ceil((expiresAtMs - daemonNowMs - elapsedSinceFrameMs) / 1000);
  if (left <= 0) return null;
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
}

const DAY_MS = 24 * 60 * 60 * 1000;

/** "Just now" under a minute, then minutes, hours and days ago in the interface language. */
export function lastSeen(lastSeenMs: number, nowMs: number, connected: boolean, t: TFunction<"translation">, language: InterfaceLanguage): string {
  if (connected) return t("mobileSetup.justNow");
  const ago = Math.max(0, nowMs - lastSeenMs);
  if (ago < 60_000) return t("mobileSetup.justNow");
  if (ago < 3_600_000) return formatRelativeTime(language, -Math.floor(ago / 60_000), "minute");
  if (ago < DAY_MS) return formatRelativeTime(language, -Math.floor(ago / 3_600_000), "hour");
  return formatRelativeTime(language, -Math.floor(ago / DAY_MS), "day");
}

/**
 * A phone row's second line (B15): when it was last seen while it is not
 * connected (its row's state says connected otherwise), the notification
 * state when the phone answered the permission question, and the days until
 * the seven-day revoke once it has been away a day. Empty when there is
 * nothing to say.
 */
export function phoneLine(phone: PhoneRow, nowMs: number, t: TFunction<"translation">, language: InterfaceLanguage): string {
  const parts = phone.connected ? [] : [lastSeen(phone.last_seen_ms, nowMs, phone.connected, t, language)];
  if (phone.notifications === "on") parts.push(t("mobileSetup.notificationsOn"));
  if (phone.notifications === "off") parts.push(t("mobileSetup.notificationsOff"));
  const away = nowMs - phone.last_seen_ms;
  if (!phone.connected && away >= DAY_MS) {
    const days = Math.max(1, Math.ceil((phone.revoke_at_ms - nowMs) / DAY_MS));
    parts.push(t("mobileSetup.autoRevoke", { count: days }));
  }
  return parts.join(" · ");
}

/** What the group's one reason line offers: try the relay again, or update this Hide. */
export type PhoneProblemAction = "retry" | "update" | null;

/**
 * Why no phone can connect now, said once over the phone rows, or null
 * (operator review 2026-11-23): only while the relay runs (a phone is paired
 * or the QR window wants a code) and it is down or refused; a relay still
 * connecting, or a connection that works, says nothing. The direct road's
 * trouble is never here: the relay carries the phone, and hided records it.
 */
export function phoneProblem(state: MobileState, t: TFunction<"translation">): { text: string; action: PhoneProblemAction } | null {
  const status = state.relay.state;
  if (status === "retrying") return { text: t("mobileSetup.relay.retrying"), action: "retry" };
  if (status === "key_unavailable") return { text: t("mobileSetup.relay.keyUnavailable"), action: "retry" };
  if (status === "refused") {
    const outdated = state.relay.reason === "unsupported_version";
    return { text: t(RELAY_REFUSAL[state.relay.reason as keyof typeof RELAY_REFUSAL] ?? "mobileSetup.relay.refused"), action: outdated ? "update" : "retry" };
  }
  return null;
}

const RELAY_REFUSAL = {
  connection_limit: "mobileSetup.relay.connectionLimit",
  room_limit: "mobileSetup.relay.roomLimit",
  rate_limit: "mobileSetup.relay.rateLimit",
  frame_limit: "mobileSetup.relay.frameLimit",
  daily_limit: "mobileSetup.relay.dailyLimit",
  room_occupied: "mobileSetup.relay.occupied",
  unsupported_version: "mobileSetup.relay.outdated",
} as const satisfies Record<string, MessageKey>;
