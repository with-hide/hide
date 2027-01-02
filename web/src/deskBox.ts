// What a Hide Bot box decides before and after a send, read alike by the desktop's box (`DeskScreen`) and the
// phone's (`mobile/BotBox.tsx`), so both say the same thing at the same moment (operator 2026-12-07, mission-135):
// which agent a post goes to, a box with none asking for one before a send, and a refusal in words.

import type { TFunction } from "i18next";
import { fileRefusal } from "./attachments";
import { deskTakesMessage, type DeskSelection } from "./desk";
import type { DeskAgent } from "./snapshot";

/**
 * The agent a box's next post goes to: the one its selection names among the agents the box offers, else none. A
 * box with none asks for one under it before anything is sent, since the core refuses that post (`no_agent`).
 */
export function deskChosenAgent(selection: DeskSelection, agents: readonly DeskAgent[]): DeskAgent | undefined {
  return selection.agent === null ? undefined : agents.find((one) => one.id === selection.agent);
}

/**
 * Whether a box sends to its agent now: one chosen that the core takes a message to (`deskTakesMessage`). Otherwise send
 * waits, the agent bar saying why beside the agent, as the core would refuse the post (`agent_not_ready`, `no_agent`).
 */
export function deskBoxSends(agent: DeskAgent | null | undefined): boolean {
  return deskTakesMessage(agent?.state);
}

const PROFILE_REFUSED_HINT = {
  profile_gone: "desk.profileRefusedHint.gone",
  profile_removing: "desk.profileRefusedHint.removing",
  profile_signed_out: "desk.profileRefusedHint.signed_out",
  profile_program: "desk.profileRefusedHint.program",
} as const;

/** What a box says when the core refused a post, a reply or a card's answer (PRD hide-bot-threads B22, B23, B32): its words stay. */
export function deskSendRefusal(code: string, agent: string | null, t: TFunction<"translation">): string {
  switch (code) {
    case "desk_posts_full":
    case "desk_queued_full":
    case "desk_thread_blocked":
    case "desk_conversation_unreadable":
    case "desk_threads_unreadable":
    case "desk_ask_not_waiting":
    case "desk_thread_unsaved":
    case "agent_not_ready":
      return t(`desk.send.${code}`);
    // The window's own answer, with or without a file: the send never left it.
    case "not_connected":
      return t("desk.send.not_connected");
    case "desk_command_left_out":
      return t("desk.send.desk_command_left_out", { agent: agent ?? "" });
    case "no_agent":
      return t("desk.composer.pickAgent");
    // Bots talking to bots (PRD bot-to-bot-talk 5): one bot too many, calls turned off, `3번 더` with calls left, a bot gone.
    // `desk_thread_two_bots` is the same from a core that takes two.
    case "desk_thread_bots_full":
    case "desk_thread_two_bots":
    case "desk_talk_off":
    case "desk_talk_not_out":
    case "desk_bot_unknown":
      return t(`botTalk.refused.${code}`);
    // A bot of another device that nothing reaches now (PRD bot-other-device 5).
    case "machine_unavailable":
    case "machine_not_permitted":
    case "update_needed":
      return t(`deviceBot.send.${code}`);
    // A profile a bot cannot take says why, as its line in the agent menu does (mission-132).
    case "profile_gone":
    case "profile_removing":
    case "profile_signed_out":
    case "profile_program":
      return t(PROFILE_REFUSED_HINT[code]);
    default:
      return fileRefusal(code, t) ?? t("desk.send.failed");
  }
}
