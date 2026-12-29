import type { TFunction } from "i18next";
import type { CoreLink } from "./coreLink";
import type { Away } from "./mobile/link";
import { deviceProblemLine, retryCanHelp, retrySignsIn } from "./settings";
import type { DeviceSignIn } from "./snapshot";

export type ConnectionState = "connecting" | "live" | "reconnecting" | "gone";

export const BACKOFF_START_MS = 500;
export const BACKOFF_MAX_MS = 30_000;
export const HEALTH_FAILS_TO_GONE = 3;

export function nextBackoff(currentMs: number): number {
  return Math.min(BACKOFF_MAX_MS, Math.max(BACKOFF_START_MS, currentMs * 2));
}

export function connectionAfterHealthFails(fails: number): ConnectionState {
  return fails >= HEALTH_FAILS_TO_GONE ? "gone" : "reconnecting";
}

/**
 * What the window's corner says while it waits for its core (docs/ui-behavior/workspace.md, Notices); `reconnect` offers
 * the operator's way back after they ended the link (B16), `retry` the dial a link that stopped on what only they can fix
 * waits for, and `sign_in` the same dial where the link stopped on a sign-in. A link that stopped
 * on a changed server key carries the terminal `command` that checks it and no retry, as the device row does; `signIn` is what ssh
 * asks the dial the operator started, which the notice shows below its line (PRD system-ssh-device-link B33).
 */
export type ConnectionNote = {
  kind: ConnectionState | "refused" | "updating" | "unreachable" | "stopped" | "disconnected" | "sign_in";
  text: string;
  /** Whether it waits for the operator; anything else ends by itself. */
  asks: boolean;
  action?: "reconnect" | "retry" | "sign_in";
  command?: string;
  signIn?: DeviceSignIn;
};

/**
 * Whether the corner says `note` now. What only the operator can settle is said at once; what ends by itself waits until
 * it lasted (`QUIET_MS`, the phone's own wait), so a switch to another computer shows nothing, unless typed keys were
 * lost meanwhile. A daemon that does not answer (`gone`) waits too, since the desktop app attaches to the next one by itself;
 * one that refused this page does not.
 */
export function noteShown(note: ConnectionNote, away: Away, keysUnsent: boolean): boolean {
  return (note.asks && note.kind !== "gone") || away !== "retrying" || keysUnsent;
}

/**
 * What the notice says while the link waits for the operator, by the ssh failure it stopped on as the device row
 * groups it: a sign-in their Sign in asks for, a changed server key they check in a terminal, a Hide an update replaced
 * that only opening Hide again mends, or a connection to retry.
 */
function stoppedText(link: CoreLink, machine: string, t: TFunction<"translation">): string {
  switch (link.problem) {
    case "sign_in_needed":
      return t("coreLink.notice.signIn", { machine });
    case "sign_in_refused":
      return t("coreLink.notice.signInRefused", { machine });
    case "host_key_changed":
      return t("coreLink.notice.hostKeyChanged", { machine });
    case "hide_updated":
      return t("coreLink.notice.hideUpdated", { machine });
    default:
      return t("coreLink.notice.stopped", { machine, alias: link.alias });
  }
}

/**
 * What the window waits on (PRD core-host-node-move B16): the node's update of its
 * core, its failed link or the link the operator ended while its screen waits
 * for the core, else the window's own connection.
 * `coreMachine` is the core's machine as the window last knew it, for a
 * node whose link has not named it yet; `shownAs` is what the window that
 * shows this screen calls this machine, null in a window of its own.
 */
export function connectionNote(
  input: { connection: ConnectionState; refused: boolean; link: CoreLink | null; coreMachine: string; shownAs: string | null },
  t: TFunction<"translation">,
): ConnectionNote | null {
  const { connection, link } = input;
  if (connection === "live") return null;
  if (link) {
    // The core's machine as the window's rows name it once it drew the core; before that by the name the
    // core's hello gave, which is its host name, or the alias it is dialed by.
    const machine = input.coreMachine || link.machine || link.alias;
    if (link.sign_in) return { kind: "sign_in", text: t("coreLink.notice.signingIn", { machine }), asks: true, signIn: link.sign_in };
    switch (link.phase) {
      case "updating":
        return { kind: "updating", text: t("coreLink.notice.updating", { machine }), asks: false };
      case "disconnected":
        return { kind: "disconnected", text: t("coreLink.notice.disconnected", { machine }), asks: true, action: "reconnect" };
      case "waiting":
        // A machine that is split from its core once it reaches it waits for that; any other only reconnects.
        return { kind: "unreachable", text: t(link.splits ? "coreLink.notice.splitWaits" : "coreLink.notice.unreachable", { machine }), asks: false };
      case "stopped": {
        // A changed server key is checked in a terminal and a Hide an update replaced is opened again; neither offers
        // a Retry, as on the device row: a retry would meet the same key, or start the same replaced program.
        const command = deviceProblemLine(link.problem, link.alias, t)?.command ?? undefined;
        if (!retryCanHelp(link.problem)) return { kind: "stopped", text: stoppedText(link, machine, t), asks: true, ...(command ? { command } : {}) };
        return { kind: "stopped", text: stoppedText(link, machine, t), asks: true, action: retrySignsIn(link.problem) ? "sign_in" : "retry" };
      }
      case "connecting":
        break;
    }
  }
  switch (connection) {
    case "connecting":
      return { kind: connection, text: t("shell.connection.connecting"), asks: false };
    case "reconnecting":
      return { kind: connection, text: input.shownAs ? t("shell.connection.reconnectingTo", { machine: input.shownAs }) : t("shell.connection.reconnecting"), asks: false };
    case "gone":
      return input.refused ? { kind: "refused", text: t("shell.connection.refused"), asks: true } : { kind: connection, text: t("shell.connection.gone"), asks: true };
  }
}
