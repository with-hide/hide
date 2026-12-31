import { emptyScope } from "../test/legacyAgentScope";
import { beforeAll, describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { createInterfaceI18n } from "./i18n/instance";
import {
  bufferDecision,
  bufferFor,
  closeWithSaveOutcome,
  documentCloseCarries,
  draftStorageHold,
  storedDraftOnClose,
  identity,
  recoveryBuffers,
  tabBufferKey,
  type BufferKey,
  type CloseWatch,
  type CloseWatchFrame,
  type StoredBuffer,
} from "./buffers";
import { draftPlace } from "./DraftRecovery";
import type { SnapshotRest } from "./snapshot";

let t: TFunction<"translation">;
beforeAll(async () => {
  t = (await createInterfaceI18n("en")).t;
});

const HOST = "host-a";
const KEY: BufferKey = { host: HOST, device: "local", root: "/repo", path: "/repo/a.ts" };

function buffer(key: BufferKey, contents: string, updatedAt = 0): StoredBuffer {
  return { id: identity(key), host: key.host, device: key.device, root: key.root, path: key.path, contents, updated_at: updatedAt };
}

function legacy(root: string, path: string): StoredBuffer {
  return { id: ["", "", root, path].join("\u0000"), host: null, device: null, root, path, contents: "old", updated_at: 1 };
}

function rest(focusedDevice = "local"): SnapshotRest {
  const checkout = (workspace: string, id: string, path: string) => ({ agent_scope: emptyScope(), id, workspace_id: workspace, label: id, path, tabs: [], strip: [] });
  return {
    navigator: {
      focused_device_id: focusedDevice,
      focused_workspace_id: "w-local",
      focused_checkout_id: "c-local",
      devices: [{ id: "local", label: "This Mac", kind: "local" }, { id: "studio", label: "Studio", kind: "remote" }],
      workspaces: [{ agent_scope: emptyScope(), id: "w-local", device_id: "local", checkouts: [checkout("w-local", "c-local", "/repo")] }],
    },
    status: {
      remote: [
        {
          target_id: "studio",
          state: "connected",
          session: {
            workspaces: [{ agent_scope: emptyScope(), id: "remote:studio:project:p", device_id: "studio", checkouts: [checkout("remote:studio:project:p", "remote:studio:checkout:w1", "/repo")] }],
            focused_workspace_id: "remote:studio:project:p",
            focused_checkout_id: "remote:studio:checkout:w1",
          },
        },
      ],
    },
  } as unknown as SnapshotRest;
}

describe("draft reconciliation", () => {
  it("restores the draft over a core copy that differs", () => {
    expect(bufferDecision(buffer(KEY, "edited"), { contents_utf8: "disk", dirty: false })).toBe("restore");
    expect(bufferDecision(buffer(KEY, "edited"), { contents_utf8: "older", dirty: true })).toBe("restore");
  });

  it("drops the draft only when the core holds the same contents saved", () => {
    expect(bufferDecision(buffer(KEY, "same"), { contents_utf8: "same", dirty: false })).toBe("drop");
    expect(bufferDecision(buffer(KEY, ""), { contents_utf8: null, dirty: false })).toBe("drop");
  });

  it("does not take a file whose line ends another tool rewrote for one the draft changes", () => {
    expect(bufferDecision(buffer(KEY, "one\ntwo\n"), { contents_utf8: "one\r\ntwo\r\n", dirty: false })).toBe("drop");
    expect(bufferDecision(buffer(KEY, "one\ntwo!\n"), { contents_utf8: "one\r\ntwo\r\n", dirty: false })).toBe("restore");
    expect(bufferDecision(buffer(KEY, "one\n\ntwo\n"), { contents_utf8: "one\r\ntwo\r\n", dirty: false })).toBe("restore");
  });

  it("keeps the draft the core holds only in memory, as after a refused save", () => {
    expect(bufferDecision(buffer(KEY, "same"), { contents_utf8: "same", dirty: true })).toBe("keep");
  });

  it("keeps a draft for a document the editor is not showing", () => {
    expect(bufferDecision(buffer(KEY, "x"), null)).toBe("keep");
  });
});

describe("a full draft store (B44)", () => {
  it("keeps the unstored tab editable and holds every other clean document", () => {
    expect(draftStorageHold({ storageFull: true, unstored: true, dirty: true })).toBe("unstored");
    expect(draftStorageHold({ storageFull: true, unstored: false, dirty: false })).toBe("held");
    expect(draftStorageHold({ storageFull: true, unstored: false, dirty: true })).toBeNull();
    expect(draftStorageHold({ storageFull: false, unstored: false, dirty: false })).toBeNull();
  });
});

describe("draft identity", () => {
  it("keeps the same path on two devices and two hosts apart (B2, B9)", () => {
    const studio = { ...KEY, device: "studio" };
    const otherHost = { ...KEY, host: "host-b" };
    const drafts = [buffer(KEY, "local"), buffer(studio, "studio"), buffer(otherHost, "other host")];
    expect(bufferFor(drafts, KEY)?.contents).toBe("local");
    expect(bufferFor(drafts, studio)?.contents).toBe("studio");
    expect(bufferFor(drafts, otherHost)?.contents).toBe("other host");
    expect(new Set(drafts.map((row) => row.id)).size).toBe(3);
  });

  it("files a tab's draft under this host and the device of its checkout", () => {
    expect(tabBufferKey(HOST, rest(), { checkout_id: "remote:studio:checkout:w1", path: "/repo/a.ts" })).toEqual({ ...KEY, device: "studio" });
    expect(tabBufferKey(HOST, rest(), { checkout_id: "c-local", path: "/repo/a.ts" })).toEqual(KEY);
    expect(tabBufferKey(null, rest(), { checkout_id: "c-local", path: "/repo/a.ts" })).toBeNull();
    expect(tabBufferKey(HOST, rest(), { checkout_id: "gone", path: "/repo/a.ts" })).toBeNull();
  });
});

describe("draft recovery (B10-B12)", () => {
  it("keeps every draft no open tab stands for, whatever its age or origin", () => {
    const ancient = buffer({ ...KEY, path: "/repo/old.ts" }, "x", 1);
    const studio = buffer({ ...KEY, device: "studio" }, "y", 2);
    const unverified = legacy("/repo", "/repo/a.ts");
    const open = new Set([identity(KEY)]);
    const kept = recoveryBuffers([buffer(KEY, "open"), ancient, studio, unverified], open);
    expect(kept.map((row) => row.id).sort()).toEqual([ancient.id, studio.id, unverified.id].sort());
  });

  it("opens a draft only in its own checkout on its own device and host", () => {
    expect(draftPlace(buffer(KEY, "x"), HOST, rest(), t)).toEqual({ kind: "front" });
    expect(draftPlace(buffer({ ...KEY, device: "studio" }, "x"), HOST, rest(), t)).toMatchObject({ kind: "device", device: "studio" });
    expect(draftPlace(buffer({ ...KEY, device: "studio" }, "x"), HOST, rest("studio"), t)).toEqual({ kind: "front" });
    expect(draftPlace(buffer({ ...KEY, host: "host-b" }, "x"), HOST, rest(), t)).toMatchObject({ kind: "none" });
    expect(draftPlace(buffer({ ...KEY, root: "/elsewhere", path: "/elsewhere/a.ts" }, "x"), HOST, rest(), t)).toMatchObject({ kind: "none" });
  });

  it("offers an unverified draft only to this machine's own checkout at its root", () => {
    expect(draftPlace(legacy("/repo", "/repo/a.ts"), HOST, rest(), t)).toEqual({ kind: "front" });
    expect(draftPlace(legacy("/repo", "/repo/a.ts"), HOST, rest("studio"), t)).toMatchObject({ kind: "device", device: "local" });
    expect(draftPlace(legacy("", "/repo/a.ts"), HOST, rest(), t)).toMatchObject({ kind: "none" });
  });

  it("reads a closing tab's stored draft only after its queued write settled", async () => {
    const { queueBuffer, settledBuffer } = await import("./buffers");
    const key = { ...KEY, path: "/repo/typed-before-close.ts" };
    let settled: boolean | null | undefined;
    queueBuffer(key, "typed", (ok) => { settled = ok; });
    expect(settled).toBeUndefined();
    await settledBuffer(key);
    expect(settled).not.toBeUndefined();
  });

  it("is a no-op without IndexedDB, and says a write did not land", async () => {
    const { allBuffers, deleteBuffer, queueBuffer } = await import("./buffers");
    const landed = await new Promise<boolean | null>((resolve) => queueBuffer(KEY, "x", resolve));
    expect(landed).toBe(false);
    await deleteBuffer(KEY);
    await expect(allBuffers()).resolves.toEqual([]);
  });
});

describe("a stored draft when its tab closes (S5.5 B10-B12, B44)", () => {
  it("goes only when the clean text the core holds has the same lines", () => {
    const stored = buffer(KEY, "draft");
    expect(storedDraftOnClose(null, null)).toBe("none");
    expect(storedDraftOnClose(stored, { contents_utf8: "draft", dirty: false })).toBe("delete");
    expect(storedDraftOnClose(buffer(KEY, "a\nb"), { contents_utf8: "a\r\nb", dirty: false })).toBe("delete");
    // A background tab this page never showed, a changed file, a read-only document.
    expect(storedDraftOnClose(stored, null)).toBe("keep");
    expect(storedDraftOnClose(stored, { contents_utf8: "disk", dirty: false })).toBe("keep");
    expect(storedDraftOnClose(stored, { contents_utf8: null, dirty: false })).toBe("keep");
  });

  it("goes after a close with a save only when that close landed", () => {
    const watch: CloseWatch = { tabId: "t", workspace: "w", displayId: "d2", hostId: "host-a", device: "mac", errorAt: 5, contents: "draft", sawSave: false };
    const next: CloseWatchFrame = {
      connection: "live",
      hostId: "host-a",
      tabIds: [],
      deviceIds: ["mac"],
      node: "local",
      workspace: "w",
      displayIds: ["d2"],
      error: { kind: "file.save_failed", occurred_at: 5 },
      draft: "draft",
      save: "hidden",
    };
    const outcome = (w: CloseWatch, n: CloseWatchFrame) => closeWithSaveOutcome(w, n).outcome;
    expect(outcome(watch, { ...next, tabIds: ["t"] })).toBe("wait");
    // A save failure or a refusal after the close was asked for, with the
    // tab still there, is that close refused: the watch ends and the draft is
    // kept, so a later removal of the tab cannot count as the close landing.
    expect(outcome(watch, { ...next, tabIds: ["t"], error: { kind: "file.save_conflict", occurred_at: 9 } })).toBe("keep");
    expect(outcome(watch, { ...next, tabIds: ["t"], error: { kind: "view_layout.unsaved", occurred_at: 9 } })).toBe("keep");
    expect(outcome(watch, { ...next, tabIds: ["t"], error: { kind: "device.test_failed", occurred_at: 9 } })).toBe("wait");
    expect(outcome(watch, next)).toBe("landed");
    expect(outcome(watch, { ...next, deviceIds: [] })).toBe("keep");
    expect(outcome(watch, { ...next, connection: "reconnecting" })).toBe("keep");
    expect(outcome(watch, { ...next, hostId: "host-b" })).toBe("keep");
    expect(outcome({ ...watch, device: "local" }, { ...next, deviceIds: [] })).toBe("landed");
  });

  it("ends as keep while the tab stays once nothing more can come of the close (interface-2)", () => {
    const watch: CloseWatch = { tabId: "t", workspace: "w", displayId: "d2", hostId: "host-a", device: "local", errorAt: null, contents: "draft", sawSave: false };
    const open: CloseWatchFrame = { connection: "live", hostId: "host-a", tabIds: ["t"], deviceIds: [], node: "local", workspace: "w", displayIds: ["d2"], error: null, draft: "draft", save: "settled" };
    // The frame before the core took the close says nothing yet.
    expect(closeWithSaveOutcome(watch, open)).toEqual({ outcome: "wait", sawSave: false });
    // The save runs, then settles with the document still open (a newer
    // draft kept it dirty, or a queued device save wrote older text).
    const saving = closeWithSaveOutcome(watch, { ...open, save: "in_flight" });
    expect(saving).toEqual({ outcome: "wait", sawSave: true });
    expect(closeWithSaveOutcome({ ...watch, sawSave: saving.sawSave }, open).outcome).toBe("keep");
    // The operator edits the document again.
    expect(closeWithSaveOutcome(watch, { ...open, draft: "draft and more" }).outcome).toBe("keep");
    // The display went and the document stayed: the core found another view of it.
    expect(closeWithSaveOutcome(watch, { ...open, displayIds: ["d5"] }).outcome).toBe("keep");
    // Another Workspace is in front, whose ids say nothing about this close
    // (and a close that arrived after the front moved is only logged).
    expect(closeWithSaveOutcome(watch, { ...open, workspace: "other" }).outcome).toBe("keep");
  });
});

describe("what a view's close carries (S7 B5, contract 4.1)", () => {
  const document = (patch: Partial<{ contents_utf8: string | null; dirty: boolean; readonly_reason: string | null; save: unknown }> = {}) => ({
    contents_utf8: "disk",
    dirty: false,
    readonly_reason: null,
    save: null,
    ...patch,
  });

  it("carries the newest unsaved text whether or not this page thinks the view is the last", () => {
    expect(documentCloseCarries({ draft: "typed", document: document(), dirty: false })).toEqual({ kind: "save", contents: "typed" });
    expect(documentCloseCarries({ draft: null, document: document({ contents_utf8: "edited", dirty: true }), dirty: true })).toEqual({ kind: "save", contents: "edited" });
    // A document whose save failed is not clean even when the frame's flag lags.
    expect(documentCloseCarries({ draft: null, document: document({ contents_utf8: "edited", save: { state: "refused" } }), dirty: false })).toEqual({ kind: "save", contents: "edited" });
  });

  it("carries nothing for a clean document", () => {
    expect(documentCloseCarries({ draft: null, document: document(), dirty: false })).toEqual({ kind: "clean" });
    expect(documentCloseCarries({ draft: null, document: null, dirty: false })).toEqual({ kind: "clean" });
  });

  it("names unsaved work this page cannot reproduce, which only an explicit Don't save may drop", () => {
    expect(documentCloseCarries({ draft: null, document: null, dirty: true })).toEqual({ kind: "unloaded" });
    expect(documentCloseCarries({ draft: "typed", document: document({ readonly_reason: "too large", dirty: true }), dirty: true })).toEqual({ kind: "unloaded" });
  });
});
