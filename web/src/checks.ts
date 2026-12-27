// `확인할 것` over a bot's main box: what the core lists as waiting on the operator (`desk_threads.bots[].checks`), in its
// order, and the words each says. The desktop's window and the phone read the same list through this; neither decides what
// is on it.

import { askedParts } from "./components/desk/bot-ask-card";
import { pauseReasonText } from "./automationWords";
import { lostWords } from "./deviceBots";
import { limitWords } from "./deskLimit";
import { deskAskItem, deskAskLine } from "./ownAsks";
import type { DeskQuote } from "./deskQuote";
import { questionQuote } from "./deskQuote";
import type { DeskCheck, DeskCheckKind } from "./snapshot";
import type { TFunction } from "i18next";

type T = TFunction<"translation">;

/**
 * What a check asks, as either screen draws it: the core's own words, or a phone's, which is sent only a long question's
 * first line (`cut`, answered in its thread) and no session's pane.
 */
export type CheckAsk =
  | Exclude<DeskCheckKind, { kind: "question" | "session" }>
  | (Extract<DeskCheckKind, { kind: "question" }> & { cut?: boolean })
  | (Omit<Extract<DeskCheckKind, { kind: "session" }>, "pane_id"> & { pane_id?: string });
/** One thing that waits on the operator over a bot's main box, on either screen. */
export type Check = Omit<DeskCheck, "what"> & { what: CheckAsk };

/** What a check asks, in its parts: the line a folded row says too, what could not be shown, and the words that go with a step hard to undo. */
export function checkWords(check: Check, t: T, language: string, now = Date.now()): { line: string; note: string; words: string } {
  const plain = (line: string) => ({ line, note: "", words: "" });
  const { what, device_bot, lost } = check;
  if (lost) return plain(lostWords(device_bot ?? null, t, language).question);
  switch (what.kind) {
    case "question":
      if (what.cut) return { line: `${what.question} …`, note: t("desk.checks.cut"), words: "" };
      // Hide's own question for the screen is the one the operator's words do not answer and that holds what goes with it.
      return what.writes ? plain(what.question) : askedParts(what.question);
    case "blocked":
      return plain(what.line);
    case "stopped":
      return plain(what.limit ? limitWords(what.limit, now, t, language) : t("desk.checks.stopped"));
    case "automation_stopped":
      if (what.reason !== "unchecked") return plain(pauseReasonText(what.reason, t));
      return plain(what.note ? t("autoCard.stop.because", { note: what.note }) : t("autoCard.stop.plain"));
    default:
      return plain(deskAskLine({ ask: what, device_bot, lost }, t));
  }
}

/** The thread a check's name opens: the one it stands in, whoever's seat its answer goes to. */
export const checkThread = (check: Check): number | null => check.in_thread ?? check.thread ?? null;

/**
 * The message of that thread a check's name goes to: a question's or a waiting card's own, none for the rest, whose ids may
 * end in a time. A guest's reply read as a question is named by its item in the guest's own seat, not by the thread's copy.
 */
export function checkItem(check: Check): number | null {
  if (check.what.kind === "question") return check.what.item ?? (check.in_thread === undefined ? deskAskItem(check.id) : null);
  return check.what.kind === "approval" ? deskAskItem(check.id) : null;
}

/** `직접 쓰기`: `check` over the box of main conversation `conversation`, whose next message answers it wherever it was asked. */
export function checkQuote(check: Check, conversation: number | null, words: string): DeskQuote | null {
  const quote = questionQuote({ id: check.id, text: words, at_unix_ms: check.since_unix_ms }, check.thread === conversation ? undefined : check.thread);
  return quote && check.what.kind === "question" && check.what.item !== undefined ? { ...quote, card: check.what.item } : quote;
}

/** Hide's words of an answer that work lost with a device takes, by its place; the core reads the choice it wrote. */
export const LOST_ANSWERS = ["deviceBot.lost.go", "deviceBot.lost.stop"] as const;
