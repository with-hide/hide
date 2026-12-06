// The pure decisions behind Settings › 외부 연결 and a bot's 외부 연결 part
// (PRD external-connections B1, B3, B20, B23, B26, B27): what a request's and
// a connection's lines say, which connections and waiting codes belong to a
// bot, the sentence a made connection hands its AI, and whether a request the
// operator pressed changed under them. Every value is the core's `access`
// section; nothing here reads the store.

import type { TFunction } from "i18next";
import type { InterfaceLanguage } from "./i18n/locale";
import { lastSeen } from "./mobileSettings";
import type { AccessConnection, AccessInvite, AccessMode, AccessPending, AccessSection } from "./snapshot";

// Times read as a paired phone's last seen does (`lastSeen`), on the window's
// shared clock: the `access` section carries no clock of the core's.
type Translate = TFunction<"translation">;

/** When `ms` was, as a row says it (`1분 전`). */
export function agoText(ms: number, nowMs: number, t: Translate, language: InterfaceLanguage): string {
  return lastSeen(ms, nowMs, false, t, language);
}

/** The bot a connection's kind names, by id, or null for a full connection. */
export function connectionBot(mode: AccessMode): string | null {
  return mode.kind === "bot" ? mode.bot : null;
}

/** A waiting request as its 내 차례 row and its notices name it: who asks, and what for (PRD external-connections B21, B22). */
export function connectionWords(t: Translate, request: { name: string; bot?: string | null }): { title: string; arrived: string; line: string } {
  return {
    title: t("externalTools.ask.title", { name: request.name }),
    arrived: t("externalTools.ask.arrived", { name: request.name }),
    line: request.bot ? t("externalTools.ask.bot", { bot: request.bot }) : t("externalTools.pending.full"),
  };
}

/**
 * A request's line under its name (B20): what it asks for, a bot connection
 * naming its bot and that a bot can do anything in Hide, a full connection
 * that it would run every command, then when it asked.
 */
export function requestLine(request: AccessPending, botName: string | null, nowMs: number, t: Translate, language: InterfaceLanguage): string {
  const what = request.mode.kind === "bot" ? t("externalTools.pending.bot", { bot: botName ?? request.mode.bot }) : t("externalTools.pending.full");
  return `${what} · ${agoText(request.requested_ms, nowMs, t, language)}`;
}

/**
 * A full connection's line under its name (B26), as the pieces the row joins
 * with ` · `: the agents and the missions it started, each only once there is
 * one, and its last use.
 */
export function fullConnectionLine(connection: AccessConnection, nowMs: number, t: Translate, language: InterfaceLanguage): string[] {
  return [
    ...(connection.agent_count > 0 ? [t("externalTools.agents", { agents: connection.agent_count })] : []),
    ...(connection.mission_count > 0 ? [t("externalTools.missions", { missions: connection.mission_count })] : []),
    t("externalTools.lastUsed", { when: agoText(connection.last_used_ms, nowMs, t, language) }),
  ];
}

/** Whether a disconnect leaves work the connection started with the operator, which its row says before the press (B27). */
export function leavesWork(connection: AccessConnection): boolean {
  return connection.agent_count + connection.mission_count > 0;
}

/** The connections of bot `bot` and the codes made for it that wait for their AI, in the section's order (B1, B5). */
export function botConnections(access: AccessSection | null | undefined, bot: string): { connections: AccessConnection[]; invites: AccessInvite[] } {
  const of = (row: { mode: AccessMode }) => connectionBot(row.mode) === bot;
  return { connections: (access?.connections ?? []).filter(of), invites: (access?.invites ?? []).filter(of) };
}

/** The rows of one kind, full or bot, in the section's order. */
export function ofKind<T extends { mode: AccessMode }>(rows: readonly T[], kind: AccessMode["kind"]): T[] {
  return rows.filter((row) => row.mode.kind === kind);
}

/**
 * The sentence the operator sends to the AI that will use a made connection
 * (B3, B24): it runs `hide bot join <code>` on the core's machine, then reads
 * the bots part of the guide.
 */
export function sentenceText(mode: AccessMode, botName: string | null, machine: string, code: string, t: Translate): string {
  return mode.kind === "bot"
    ? t("externalTools.sentence.text.bot", { bot: botName ?? mode.bot, machine, code })
    : t("externalTools.sentence.text.full", { machine, code });
}

/**
 * A name a connection may take, as the core reads it (`hide_core::access::valid_name`):
 * letters, digits, `.`, `_` and `-`, starting with a letter or a digit, 64 at
 * most. The core also refuses a name that is no file name on Windows (`con`),
 * which the dialog words from its answer.
 */
export const BOT_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

/** The words for a make the core refused, by its code; one it did not name reads as a failure to try again (B4). */
export function createRefusal(code: string): `externalTools.create.error.${"access_name_taken" | "access_limit" | "access_invite_limit" | "invalid_request" | "other"}` {
  switch (code) {
    case "access_name_taken":
    case "access_limit":
    case "access_invite_limit":
    case "invalid_request":
      return `externalTools.create.error.${code}`;
    default:
      return "externalTools.create.error.other";
  }
}

/** A request the operator answered, until the section says what came of it. */
export type RequestPress = { id: string; name: string; verb: "approve" | "refuse" };

/**
 * What came of a pressed request (B23), read from the section after the press:
 * `waiting` while the request still stands as it was; `changed` when a new
 * request of the same name took its place, or when an approval made no
 * connection because the request was already gone (cancelled), since the
 * core changes nothing for a request it no longer holds; `done` otherwise.
 * `changed` names the request that replaced it, if any, whose row says so.
 */
export function pressOutcome(press: RequestPress, access: AccessSection): { kind: "waiting" } | { kind: "done" } | { kind: "changed"; replaced: string | null } {
  if (access.pending.some((request) => request.id === press.id)) return { kind: "waiting" };
  const replacement = access.pending.find((request) => request.name === press.name);
  if (replacement) return { kind: "changed", replaced: replacement.id };
  if (press.verb === "approve" && !access.connections.some((connection) => connection.name === press.name)) return { kind: "changed", replaced: null };
  return { kind: "done" };
}

/**
 * Whether an outside connection can read bot `bot`'s threads (B13): one of
 * that bot's bot connections, or any full connection. An approval card
 * there says only Hide answers it, which no connection can.
 */
export function outsideReaches(access: AccessSection | null | undefined, bot: string): boolean {
  return (access?.connections ?? []).some((connection) => connection.mode.kind === "full" || connection.mode.bot === bot);
}
