import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore, type Notice } from "./ui";
import { isViewRefusal } from "./viewLayout";
import { archiveNotice } from "./archive";
import { translate } from "./i18n/client";
import { coreErrorKey, coreErrorText } from "./coreError";

type Shell = { rest: SnapshotRest | null };

/** The failures of an open the keyboard may be waiting on, each an open that showed nothing: a file whose read failed, a refused page, and focus mode refused for a View's chip (its pane in no Agent tab, or its Workspace gone). */
const OPEN_FAILURES: ReadonlySet<string> = new Set(["file.open_failed", "browser.open_refused", "pair_view.no_agent_tab", "pair_view.other_workspace", "agent_group.workspace_unavailable"]);

/** Typed keys a connected pane did not take: held keys that could not be delivered, keys never sent or past a full writer, and keys sent just before a connection dropped that may not have arrived. The node's `KEYS_NOT_SENT` (hide-node/src/terminal/mod.rs) plus the core's hold failure; a Rust test holds the two lists together. */
const KEYS_LOST: ReadonlySet<string> = new Set(["terminal.input_hold_failed", "terminal.input_discarded", "terminal.input_unconfirmed", "terminal.input_overflow"]);

/** The core's `last_error` when it is new in `state` (a different occurrence than `previous` carried), else null. */
export function freshError(state: Shell, previous: Shell) {
  const error = state.rest?.status?.last_error;
  return error && error.occurred_at !== previous.rest?.status?.last_error?.occurred_at ? error : null;
}

/**
 * What the operator is told from a failure the core published, and kept until they dismiss it or leave the
 * device it was about. The core clears `last_error` at its next event of any kind, so a line that
 * only read it would vanish before it could be read; a notice is the shell's own and stays.
 * Only a failure the operator can act on is one (design principle 13):
 * - a command a remote host refused (a lost connection, a close that needs confirming);
 * - a View action or open the core refused (S7 B19);
 * - a Reopen that ended the agent and could not start it again, which the operator answers by Reopening
 *   again: nothing is left on the pane to carry it, since the Not connected chip is read from the agent's row;
 * - a close with children that closed nothing (a limit, an unresolved close) or left some open;
 * - a saved state the core could not read and set aside as it started, which the operator can put back from
 *   `stateDir`, the folder the daemon says it keeps its state in.
 */
export function errorNotice(error: { kind: string; message: string } | null | undefined, stateDir = "~/.hide/state"): Notice | null {
  if (!error) return null;
  // Each line is worded by its kind; the core's sentence stays in the log (docs/LOCALIZATION.md, Translation boundary).
  // A notice that offers a status check, or reports typed keys or an agent lost, stays until dismissed; the rest leave on their own.
  const said = (text: string, refreshable = false, important = refreshable): Notice => ({ level: important ? "important" : "info", text, refreshable });
  if (KEYS_LOST.has(error.kind)) return said(coreErrorText(error, translate), false, true);
  if (error.kind.startsWith("remote.control.")) return said(coreErrorText(error, translate, "coreError.notice.remoteFailed"), error.kind === "remote.control.close_status_unknown");
  if (isViewRefusal(error)) return said(coreErrorText(error, translate, "coreError.view.failed"));
  if (error.kind.startsWith("pane_reopen.")) return said(coreErrorText(error, translate, "coreError.notice.reopenNotRestarted"), false, true);
  if (error.kind === "ui_state.set_aside") return said(translate("coreError.notice.stateSetAside", { folder: shortHome(stateDir) }), false, true);
  // A close with children that closed nothing, or left some open, says why and what to do; the rest
  // (already closing, a target already gone) has nothing to act on and stays in the log.
  if (error.kind.startsWith("tree_close.") && coreErrorKey(error.kind)) return said(coreErrorText(error, translate), error.kind === "tree_close.status_unknown");
  // An archive that closed, saved or deleted nothing says why in one line (PRD session-archive B10, B12, B30).
  const archive = archiveNotice(error.kind);
  if (archive) return said(archive, error.kind === "archive.status_unknown");
  // A ★ or 다시 볼 것에서 빼기 that did not hold leaves the row as it was and says so once (PRD revisit-group B22, B23).
  if (error.kind === "revisit.save_failed") return said(translate("taskLens.revisit.saveFailed"));
  if (error.kind === "revisit.capacity") return said(translate("taskLens.revisit.capacity"));
  // A pin past the cap pins nothing and says so once (issue 3587).
  if (error.kind === "session_pin.capacity") return said(translate("taskLens.pin.capacity"));
  return null;
}

/**
 * The notice for an `error` frame a daemon sent this page about the keys it typed, by the frame's kind: a linked
 * node's daemon refuses a key it could not send up to the core's panes, or says keys may not have arrived, in the
 * words the core's own refusals take. Every other error frame stays the page's diagnostic note.
 */
export function frameKeysNotice(frame: { payload?: unknown; message?: string }): Notice | null {
  const kind = (frame.payload as { kind?: unknown } | undefined)?.kind;
  if (typeof kind !== "string" || !KEYS_LOST.has(kind)) return null;
  return errorNotice({ kind, message: frame.message ?? "" });
}

/** `folder` with an account's home on macOS or Linux as `~`; any other folder, one on Windows included, as it is. */
function shortHome(folder: string): string {
  return folder.replace(/^(\/Users\/[^/]+|\/home\/[^/]+|\/root)(?=\/)/, "~");
}

/** Raises the notice for each new failure the core publishes, and drops one that was about another device. */
export function watchErrorNotices(): () => void {
  return useShellStore.subscribe((state, previous) => {
    if (state.rest === previous.rest) return;
    // A notice about one device's command does not outlive the device context it was about.
    if (state.rest?.navigator?.focused_device_id !== previous.rest?.navigator?.focused_device_id) {
      useUiStore.getState().dismissNotices();
    }
    const fresh = freshError(state, previous);
    const notice = errorNotice(fresh, state.daemon?.state_dir);
    if (notice) useUiStore.getState().showNotice(notice);
    // A refused View action, a file whose read failed or a refused page showed nothing, so the keyboard stays
    // where it is rather than waiting for a move that will not land and taking a later, unrelated one.
    if (isViewRefusal(fresh) || OPEN_FAILURES.has(fresh?.kind ?? "")) useUiStore.getState().setViewFocusRequest(null);
  });
}
