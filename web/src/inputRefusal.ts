// Why words typed into a session's terminal were not sent, in the operator's language: the session input's box and a
// pane's sheet say it alike.

import type { TFunction } from "i18next";
import { refusalText } from "./attachments";
import type { MessageKey } from "./i18n/catalogs";

/** The refusals a session's input words itself; any other is an attachment's, worded as a terminal attachment's is. */
const INPUT_WORDS = new Set(["pane_changed", "pane_gone", "closed", "asleep", "uncertain", "unavailable", "device_unreachable", "too_long", "control_characters", "attachment_failed", "input_refused", "switch_unsupported", "needs_model", "invalid_model", "invalid_effort", "invalid_request", "agent_asking", "agent_busy", "draft", "agent_not_working", "interrupt_unsupported", "composer_unreadable", "composer_unconfirmed"]);

export function inputRefusal(reason: string, t: TFunction<"translation">): string {
  return INPUT_WORDS.has(reason) ? t(`desk.thread.input.${reason}` as MessageKey) : refusalText(reason, t);
}
