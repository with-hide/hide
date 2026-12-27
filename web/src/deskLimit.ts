// The usage limit a bot's turn stopped at (`DeskLimit`): whether it still holds, and its words, the same in the conversation,
// `확인할 것`, a thread's line and under the box, on the desktop and the phone.

import type { TFunction } from "i18next";
import { agentProductName } from "./agentAdapters";
import { useClockText } from "./components/elapsed";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { failureReason } from "./desk";
import type { DeskLimit } from "./snapshot";
import { resetTime } from "./usage";

/** Whether the account is still past its limit as far as its agent said: until the time it named, else until the next turn. */
export function limitStands(limit: DeskLimit | null | undefined, now: number): limit is DeskLimit {
  return limit != null && (limit.opens_at_unix_ms === undefined || limit.opens_at_unix_ms > now);
}

/** Whose limit it is and when it opens, only as far as the agent said it; `past`: a turn it cut, whose time may be over since. */
export function limitWords(limit: DeskLimit, now: number, t: TFunction<"translation">, language: string, past = false): string {
  const agent = agentProductName(limit.agent);
  if (!past && !limitStands(limit, now)) return t("desk.limit.over", { agent });
  if (limit.opens_at_unix_ms !== undefined) return t("desk.limit.until", { agent, time: resetTime(requireInterfaceLanguage(language), limit.opens_at_unix_ms, new Date(now)) });
  if (limit.rolling_hours !== undefined) return t("desk.limit.rolling", { agent, hours: limit.rolling_hours });
  const said = failureReason(limit.said ?? null, null);
  return said ? `${t("desk.limit.plain", { agent })} · ${said}` : t("desk.limit.plain", { agent });
}

/** A stopped thread's limit in words for its one line, where it has one. */
export function useLimitWords(limit: DeskLimit | undefined): string | undefined {
  const { t, i18n } = useInterfaceTranslation();
  return useClockText((now) => (limit ? limitWords(limit, now, t, i18n.language) : null)) ?? undefined;
}
