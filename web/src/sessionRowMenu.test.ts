import { describe, expect, it } from "vitest";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { initializeInterfaceI18n } from "./i18n/instance";
import { sessionRowItems, type SessionRowPlace } from "./sessionRowMenu";
import type { AgentRow, SnapshotRest } from "./snapshot";

const { t } = initializeInterfaceI18n("en");
const rest = { navigator: { devices: [{ id: "local", kind: "local" }] } } as unknown as SnapshotRest;
const tasks: SessionRowPlace = { recordKey: "Space", paneKey: "↩", disabled: false };
const projects: SessionRowPlace = { recordKey: "", paneKey: "⌥3", disabled: false };

/** A root session at rest that the core would resolve and archive. */
const root = (patch: Partial<AgentRow> = {}) =>
  legacyAgentRow({ id: "a", pane_id: "p1", device_id: "local", identity_label: "봇이 부모 되기", agent_kind: "claude", group: "seen", status_code: "idle", demand: "none", session_id: "s-1", ...patch });

/** Each item as the menu draws it: a separator line before it, its label with its key, and `(off)` when disabled. */
const drawn = (agent: AgentRow, place: SessionRowPlace) =>
  sessionRowItems(agent, rest, place, t).flatMap((item) => [...(item.separated ? ["─"] : []), [item.label, item.shortcut || null, item.unavailable === null ? null : "(off)"].filter(Boolean).join(" ")]);

describe("one menu for a session's row in every list", () => {
  it("draws the same items in the 태스크 list and the project tree, each with the keys its list binds", () => {
    const items = ["Go to terminal", "─", "Pin", "Revisit later", "Resolve", "─", "Rename…", "Copy name and ID", "Copy session id", "─", "Archive session", "Close session"];
    expect(drawn(root(), tasks)).toEqual(["View record Space", "Go to terminal ↩", ...items.slice(1)]);
    expect(drawn(root(), projects)).toEqual(["View record", "Go to terminal ⌥3", ...items.slice(1)]);
  });

  it("leaves 다시 볼 것, 해결 and 세션 보관 to the root on a delegated child", () => {
    expect(drawn(root({ delegated: true, lineage_parent_pane_id: "p0" }), tasks)).toEqual(["View record Space", "Go to terminal ↩", "─", "Rename…", "Copy name and ID", "Copy session id", "─", "Close session"]);
  });

  it("offers 치우기 on a read ask and 다시 볼 것에서 빼기 on a starred one", () => {
    expect(drawn(root({ revisit: { read_ask: true, starred: false } as AgentRow["revisit"] }), tasks)).toContain("Put away");
    expect(drawn(root({ revisit: { read_ask: false, starred: true } as AgentRow["revisit"] }), tasks)).toContain("Done revisiting");
  });

  it("offers 고정 on a root and 고정 해제 on a pinned one (with-hide/hide#3587)", () => {
    expect(drawn(root(), tasks)).toContain("Pin");
    expect(drawn(root({ pinned_at_unix_ms: 1 }), tasks)).toContain("Unpin");
    expect(drawn(root({ delegated: true, lineage_parent_pane_id: "p0" }), tasks)).not.toContain("Pin");
  });

  it("disables what needs a session id until the agent reports one", () => {
    const items = sessionRowItems(root({ session_id: null }), rest, tasks, t);
    expect(Object.fromEntries(items.filter((item) => item.unavailable !== null).map((item) => [item.id, item.unavailable]))).toEqual({
      record: "",
      rename_session: "This agent has reported no session id.",
      copy_session_id: "This agent has reported no session id.",
      archive: "Hide does not know this agent's conversation yet",
    });
  });

  it("keeps the record and the copies while the row's device does not answer, and disables the rest", () => {
    const items = sessionRowItems(root(), rest, { ...tasks, disabled: true }, t);
    expect(items.filter((item) => item.unavailable === null).map((item) => item.id)).toEqual(["record", "copy_reference", "copy_session_id", "archive"]);
  });
});
