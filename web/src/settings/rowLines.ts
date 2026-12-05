// What each device row of Settings › Devices says (mission-127, Doop ① ②):
// one sentence under its name, which is a problem's warning when there is
// one, whether it is dimmed, and the state at its right, which the action
// its state offers takes the place of (`DeviceListRow`). Every kind answers
// the same shape here, from the rules that already read its state
// (`peerState`, `deviceState` and `deviceReason`, `phoneLine`), so a row is
// tested without a browser.

import type { TFunction } from "i18next";
import type { Tone } from "../components/settings-rows";
import type { InterfaceLanguage } from "../i18n/locale";
import { phoneLine, type PhoneRow } from "../mobileSettings";
import { mayRequest, peerState, requestLine, sshTip, type PairRequest, type Peer, type PeerAction } from "../pairing";
import { deviceState } from "../settings";
import type { Device, RemoteStatus } from "../snapshot";

type Translate = TFunction<"translation">;

/** A row's sentence and state: `warn` colours the sentence, `dimmed` greys a device stopped with nothing to do here. */
export type RowLine = { line: string | null; warn: boolean; dimmed: boolean; status: { tone: Tone; text: string } | null };

const plain = (line: string | null, status: RowLine["status"] = null): RowLine => ({ line, warn: false, dimmed: false, status });
const warning = (line: string, status: RowLine["status"] = null): RowLine => ({ line, warn: true, dimmed: false, status });
const joined = (...parts: (string | null | undefined)[]) => parts.filter((part): part is string => Boolean(part)).join(" · ") || null;

/**
 * A paired Hide's row and the one action it offers. A problem is the warning
 * sentence, with its action at the right; a stop this computer made is said
 * after the system, with 다시 켜기; a stop the other computer made dims the
 * row; a connection that works says the system, or why this computer's SSH
 * route to it waits on the operator (`sshTip`), and `● 연결됨`. A machine that
 * is simply not connected and has nothing to act on says `● 연결 안 됨`; the
 * path a connection takes is its 연결 정보's.
 */
export function peerLine(peer: Peer, system: string | null, request: PairRequest | undefined, signedOut: boolean, t: Translate): RowLine & { action: PeerAction | "request" } {
  const state = peerState(peer);
  const word = t(state.key);
  const offer = (line: RowLine, action: PeerAction | "request" = null) => ({ ...line, action });
  switch (state.state) {
    case "connected": {
      const asked = requestLine(request);
      const tip = sshTip(peer);
      const action = state.action ?? (tip?.retry ? "retry" : null) ?? (mayRequest(peer) && request?.state !== "waiting" ? "request" : null);
      if (asked) return offer({ ...plain(t(asked), { tone: "live", text: word }), warn: request?.state !== "waiting" }, action);
      return offer(plain(tip ? t(tip.key, { name: peer.name }) : system, { tone: "live", text: word }), action);
    }
    case "not_connected":
      if (signedOut) return offer(warning(t("devices.ways.loginReconnects", { device: peer.name })));
      // Hide tries again by itself; the press is offered only where a reason says what stopped it.
      if (state.reason) return offer(warning(t(state.reason)), state.action);
      return offer(plain(system, { tone: "off", text: word }));
    case "confirming":
      return offer(plain(system, { tone: "pending", text: word }));
    case "paused":
    case "paused_incoming":
      return offer(plain(joined(system, word)), state.action);
    case "paused_there":
      return offer({ ...plain(joined(system, word), { tone: "stopped", text: t("devices.status.stopped") }), dimmed: true });
    case "updating":
      return offer(plain(system, { tone: "pending", text: word }));
    case "update_there_asked":
      return offer(plain(joined(system, word)));
    case "update_failed":
      return offer(warning(joined(word, state.reason ? t(state.reason) : null) ?? word), state.action);
    default:
      return offer(warning(word), state.action);
  }
}

/**
 * A device reached over SSH or WSL, or this computer. This computer says its
 * system and that it is this one; another says why it is not connected as
 * the warning sentence (its Retry, a sign-in, at the right), or its system
 * and its state.
 */
export function deviceRowLine(device: Device, status: RemoteStatus | undefined, own: boolean, system: string | null, reason: string | null, retry: boolean, t: Translate): RowLine {
  if (own) return plain(joined(system, t("devices.line.thisComputer")));
  const { state } = deviceState(device, status);
  const word = t(`devices.line.${state}`);
  if (state === "ready") return reason ? warning(reason, { tone: "live", text: word }) : plain(system, { tone: "live", text: word });
  if (state === "connecting") return plain(system, { tone: "pending", text: word });
  if (reason) return warning(reason);
  // A device with nothing to say of why: its state, which a Retry beside it then carries as the sentence.
  if (retry) return warning(word);
  return plain(system, { tone: state === "disabled" ? "stopped" : "off", text: word });
}

/**
 * A phone: when it was last seen while away, its notifications and the days
 * until it is let go (`phoneLine`), and `● 연결됨` or `● 연결 안 됨`; one
 * paired the old Tailscale way says to scan the QR again, as a warning with
 * the button that opens it.
 */
export function phoneRowLine(phone: PhoneRow, nowMs: number, t: Translate, language: InterfaceLanguage): RowLine {
  if (phone.rescan) return warning(t("mobileSetup.rescan"));
  const status = phone.connected ? { tone: "live" as const, text: t("devices.line.ready") } : { tone: "off" as const, text: t("devices.state.unavailable") };
  return plain(phoneLine(phone, nowMs, t, language) || null, status);
}
