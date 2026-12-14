import type { TFunction } from "i18next";
import type { InterfaceLanguage } from "./i18n/locale";
import { lastSeen } from "./mobileSettings";
import type { AccessConnection, AccessInvite, AccessMode, AccessSection } from "./snapshot";

// Times read as a paired phone's last seen does (`lastSeen`), on the window's
// shared clock: the `access` section carries no clock of the core's.
type Translate = TFunction<"translation">;

/** When `ms` was, as a row says it (`1분 전`). */
export function agoText(ms: number, nowMs: number, t: Translate, language: InterfaceLanguage): string {
  return lastSeen(ms, nowMs, false, t, language);
}

/** The connections of bot `bot` and the codes made for it that wait for their AI, in the section's order (B1, B5). */
export function botConnections(access: AccessSection | null | undefined, bot: string): { connections: AccessConnection[]; invites: AccessInvite[] } {
  const of = (row: { mode: AccessMode }) => row.mode.kind === "bot" && row.mode.bot === bot;
  return { connections: (access?.connections ?? []).filter(of), invites: (access?.invites ?? []).filter(of) };
}

export function sentenceText(bot: string, machine: string, code: string, t: Translate): string {
  return t("externalTools.sentence.text.bot", { bot, machine, code });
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

/** Only this bot's connections can read its threads. */
export function outsideReaches(access: AccessSection | null | undefined, bot: string): boolean {
  return (access?.connections ?? []).some(({ mode }) => mode.kind === "bot" && mode.bot === bot);
}
