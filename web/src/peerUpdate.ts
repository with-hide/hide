// A paired computer whose Hide is older than this computer's, while the two
// are connected (with-hide/hide#3786): its tile wears the amber dot, its
// hint says its version and that it needs an update, and while its screen
// shows, `?` Help is that computer's and leads with what can be done about
// it. The core says what that computer's Hide is (`Peer.hide`) and where an
// update this computer asked of it stands (`Peer.update`); this module only
// reads the two.

import type { MessageKey } from "./i18n/catalogs";
import { appUpdateFailure, type Peer } from "./pairing";
import { parseVersion } from "./releases";
import type { SnapshotRest } from "./snapshot";

/**
 * A connected computer whose Hide's release is older than this computer's.
 * A Hide this computer started there over SSH (`kept`, its device switched)
 * is brought to this computer's build by this computer itself, whose row
 * says how that went (B23): it is never behind here.
 */
export function behind(peer: Peer | null | undefined, kept = false): boolean {
  return !kept && peer?.connected === true && peer.hide?.older === true;
}

/** Whether this computer keeps `peer`'s Hide at its own build over SSH: its device was switched to it (B23). */
export function keptOverSsh(rest: SnapshotRest | null | undefined, peer: Peer | null | undefined): boolean {
  return peer != null && (rest?.navigator?.devices ?? []).some((device) => device.peer_key === peer.key && device.switched === true);
}

/**
 * What `?` leads with on an older computer's screen:
 * - `update`: an official install whose app updates itself: its Update and
 *   the choice to keep it matched (`autoMatch`);
 * - `updating`: this computer asked, and its app is updating;
 * - `failed`: its app did not update (`reason`); Update asks again;
 * - `manual`: an official install whose update needs a person there;
 * - `source`: a build from source, which takes only an install there.
 */
export type UpdateBox =
  | { kind: "update"; version: string; autoMatch: boolean }
  | { kind: "updating"; version: string }
  | { kind: "failed"; version: string; reason: MessageKey; autoMatch: boolean }
  | { kind: "manual"; version: string }
  | { kind: "source"; version: string };

/** The box for `peer`, or null where it is not older, not connected or kept by this computer (`behind`). */
export function updateBox(peer: Peer | null | undefined, kept = false): UpdateBox | null {
  const hide = peer?.hide;
  if (!peer || !hide || !behind(peer, kept)) return null;
  const version = hide.version;
  if (hide.takes === "source") return { kind: "source", version };
  // Only a computer this one opens asks that computer to update.
  if (hide.takes === "manual" || peer.opens !== "active") return { kind: "manual", version };
  if (peer.update === "there_asked" || peer.update === "updating") return { kind: "updating", version };
  const reason = appUpdateFailure(peer.update);
  if (reason) return { kind: "failed", version, reason, autoMatch: hide.auto_match };
  return { kind: "update", version, autoMatch: hide.auto_match };
}

/**
 * The version the update history opens at for a computer that runs
 * `version`: a release's own, else the release a build from source was made
 * on (`1.3.2-main.abc` opens at `1.3.2`), since only releases have notes.
 */
export function historyVersion(version: string): string {
  return parseVersion(version) ? version : (version.split(/[-+]/)[0] ?? version);
}
