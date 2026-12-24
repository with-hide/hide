import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { errorNotice, frameKeysNotice, watchErrorNotices } from "./errorNotice";
import type { SnapshotRest } from "./snapshot";
import { type DaemonInfo, useShellStore } from "./store";
import { useUiStore } from "./ui";

const error = (kind: string, occurredAt: number) => ({ kind, message: `reason for ${kind}`, retryable: false, occurred_at: occurredAt });
const rest = (lastError: ReturnType<typeof error> | null, device = "local") =>
  ({ navigator: { focused_device_id: device }, status: { last_error: lastError } }) as unknown as SnapshotRest;
const publish = (next: SnapshotRest) => useShellStore.setState({ rest: next });

describe("a daemon's error frame about the keys it typed", () => {
  it("words a linked node's key refusals as the core's and leaves every other error frame to the diagnostic log", () => {
    expect(frameKeysNotice({ payload: { kind: "terminal.input_discarded" }, message: "A key for one of the core's panes was not sent: they waited too long" })).toEqual({ level: "important", text: "Queued input could not be delivered. Type it again once the terminal is ready.", refreshable: false });
    expect(frameKeysNotice({ payload: { kind: "terminal.input_unconfirmed" }, message: "The relay to the core ended just after 1 key lines for its panes were sent, so they may not have arrived" })).toEqual({ level: "important", text: "The connection ended before anything came back after your last keys, so they may not have arrived. Check the terminal before typing them again.", refreshable: false });
    expect(frameKeysNotice({ payload: { kind: "view_feedback", reason: "busy" }, message: "busy" })).toBeNull();
    expect(frameKeysNotice({ payload: {}, message: "device listing failed" })).toBeNull();
  });
});

describe("the failures the operator is told about", () => {
  it("picks the ones the operator can act on, words each by its kind, and leaves the rest to the diagnostic log (design 13)", () => {
    expect(errorNotice(error("pane_reopen.not_restarted", 1))).toEqual({ level: "important", text: "Reopening ended the agent but could not start it again. Its conversation is kept.", refreshable: false });
    // The folder is the daemon's own: a home on macOS or Linux as `~`, one on Windows or elsewhere as it is there.
    for (const [dir, shown] of [["/Users/me/.hide/state", "~/.hide/state"], ["/home/me/.hide/state", "~/.hide/state"], ["C:\\Users\\me\\.hide\\state", "C:\\Users\\me\\.hide\\state"], ["/srv/hide", "/srv/hide"]]) {
      expect(errorNotice(error("ui_state.set_aside", 1), dir)).toEqual({ level: "important", text: `Hide could not read its saved state, so it started fresh. The original is kept in ${shown}.`, refreshable: false });
    }
    expect(errorNotice(error("ui_state.save_failed", 1))).toBeNull();
    expect(errorNotice(error("terminal.input_hold_failed", 1))).toEqual({ level: "important", text: "Queued input could not be delivered. Type it again once the terminal is ready.", refreshable: false });
    // Keys a pane's hold, a stopped device link or a guest's unconnected tap never sent, or a full writer refused, read as the held keys do (with-hide/hide issue 2710).
    expect(errorNotice(error("terminal.input_discarded", 1))).toEqual({ level: "important", text: "Queued input could not be delivered. Type it again once the terminal is ready.", refreshable: false });
    expect(errorNotice(error("terminal.input_overflow", 1))).toEqual({ level: "important", text: "That was more than the terminal can take at once, so not all of it was sent. Check the terminal, then send the rest in smaller parts.", refreshable: false });
    expect(errorNotice(error("terminal.input_unconfirmed", 1))).toEqual({ level: "important", text: "The connection ended before anything came back after your last keys, so they may not have arrived. Check the terminal before typing them again.", refreshable: false });
    expect(errorNotice(error("remote.control.close_status_unknown", 1))).toEqual({ level: "important", text: "This terminal's state is unknown, so it was not closed. Refresh the state, then close it.", refreshable: true });
    // A kind this build does not word gets its family's general line; the core's sentence is never drawn.
    expect(errorNotice(error("remote.control.refused", 1))).toEqual({ level: "info", text: "The device could not do this. Try again.", refreshable: false });
    expect(errorNotice(error("view_layout.display_limit", 1))?.text).toBe("No more views can be open. Close one, then open another.");
    expect(errorNotice(error("view_layout.unsaved", 1))?.text).toBe("This file has unsaved changes, so its last view stays open. Close it with Save or Don't save.");
    expect(errorNotice(error("view_layout.unknown_display", 1))?.text).toBe("The view did not change. Try again.");
    expect(errorNotice(error("view_layout.stale_workspace", 1))).toBeNull();
    expect(errorNotice(error("file.save_failed", 1))).toBeNull();
    // A close with children says the limit it met, never an earlier close that is not there.
    expect(errorNotice(error("tree_close.capacity", 1))).toEqual({ level: "info", text: "Hide is already running as many closes as it can at once, so nothing was closed. Close again once some of them finish.", refreshable: false });
    expect(errorNotice(error("tree_close.status_unknown", 1))).toMatchObject({ level: "important", refreshable: true });
    expect(errorNotice(error("tree_close.in_progress", 1))).toBeNull();
    expect(errorNotice(null)).toBeNull();
  });
});

describe("the notice a failed Reopen leaves", () => {
  let stop = () => {};
  beforeEach(() => {
    useUiStore.getState().dismissNotices();
    useShellStore.setState({ rest: rest(null) });
    stop = watchErrorNotices();
  });
  afterEach(() => {
    stop();
    useUiStore.getState().dismissNotices();
    useShellStore.setState({ rest: null });
  });

  it("appears from the snapshot's last_error and stays when the core clears it at its next event", () => {
    publish(rest(error("pane_reopen.not_restarted", 7)));
    expect(useUiStore.getState().notices).toMatchObject([{ level: "important", text: "Reopening ended the agent but could not start it again. Its conversation is kept.", refreshable: false }]);

    // The core takes last_error at the next event of any kind; the operator has not read the line yet.
    publish(rest(null));
    expect(useUiStore.getState().notices[0]?.text).toBe("Reopening ended the agent but could not start it again. Its conversation is kept.");
  });

  it("names the folder of the daemon this window is connected to", () => {
    useShellStore.setState({ daemon: { state_dir: "D:\\hide" } as unknown as DaemonInfo });
    publish(rest(error("ui_state.set_aside", 7)));
    expect(useUiStore.getState().notices[0]?.text).toContain("kept in D:\\hide.");
    useShellStore.setState({ daemon: null });
  });

  it("is raised once per occurrence: a dismissed notice does not come back with the next snapshot", () => {
    publish(rest(error("pane_reopen.not_restarted", 7)));
    useUiStore.getState().dismissNotices();
    publish(rest(error("pane_reopen.not_restarted", 7)));
    expect(useUiStore.getState().notices).toEqual([]);
    publish(rest(error("pane_reopen.not_restarted", 8)));
    expect(useUiStore.getState().notices).toHaveLength(1);
  });

  it("drops the keyboard's wait for an open that was refused, a file that could not be read or a page refused, and keeps it otherwise", () => {
    const opened = { workspace: "local\u0000/repo", opened: { path: "/repo/a.md", kind: "file" as const, committed: null } };
    const cases = [["file.save_failed", true], ["file.open_failed", false], ["browser.open_refused", false], ["view_layout.display_limit", false]] as const;
    for (const [index, [kind, kept]] of cases.entries()) {
      useUiStore.getState().setViewFocusRequest(opened);
      publish(rest(error(kind, index + 1)));
      expect(useUiStore.getState().viewFocusRequest, kind).toEqual(kept ? opened : null);
    }
  });

  it("does not outlive the device it was about, and an unrelated failure raises none", () => {
    publish(rest(error("file.save_failed", 3)));
    expect(useUiStore.getState().notices).toEqual([]);
    publish(rest(error("pane_reopen.not_restarted", 7)));
    publish(rest(null, "studio"));
    expect(useUiStore.getState().notices).toEqual([]);
  });
});
