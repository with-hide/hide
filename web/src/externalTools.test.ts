import { expect, it } from "vitest";
import { botConnections, outsideReaches, pressOutcome } from "./externalTools";
import type { AccessConnection, AccessPending, AccessSection } from "./snapshot";

// The decisions Settings › 외부 연결 and a bot's 외부 연결 part draw from (PRD external-connections B1, B5, B13, B23).

const asked = (id: string, name: string): AccessPending => ({ id, name, mode: { kind: "full" }, program: "/bin/x", requested_ms: 0 });
const link = (id: string, name: string, mode: AccessConnection["mode"]): AccessConnection => ({
  id, name, mode, program: null, created_ms: 0, last_used_ms: 0, post_count: 0, agent_count: 0, mission_count: 0,
} as AccessConnection);
const section = (over: Partial<AccessSection>): AccessSection => ({ machine: "m", limit: 16, pending: [], invites: [], connections: [], ...over });

it("reads what came of a pressed request: still waiting, done, or changed under the operator (B23)", () => {
  const approve = { id: "r1", name: "Hermes", verb: "approve" as const };
  expect(pressOutcome(approve, section({ pending: [asked("r1", "Hermes")] }))).toEqual({ kind: "waiting" });
  expect(pressOutcome(approve, section({ connections: [link("r1", "Hermes", { kind: "full" })] }))).toEqual({ kind: "done" });
  // Asked again under the same name: the new request is the one that changed.
  expect(pressOutcome(approve, section({ pending: [asked("r2", "Hermes")] }))).toEqual({ kind: "changed", replaced: "r2" });
  // Cancelled before the approval reached the core, which made nothing.
  expect(pressOutcome(approve, section({}))).toEqual({ kind: "changed", replaced: null });
  expect(pressOutcome({ ...approve, verb: "refuse" }, section({}))).toEqual({ kind: "done" });
});

it("gives a bot its own connections and codes, and says an outside AI reaches it through them or any full connection (B1, B5, B13)", () => {
  const access = section({
    connections: [link("c1", "Hermes", { kind: "bot", bot: "b1" }), link("c2", "orca", { kind: "bot", bot: "b2" })],
    invites: [{ id: "i1", name: "new", mode: { kind: "bot", bot: "b1" }, created_ms: 0, expires_ms: 1 }],
  });
  expect(botConnections(access, "b1").connections.map((row) => row.id)).toEqual(["c1"]);
  expect(botConnections(access, "b1").invites.map((row) => row.id)).toEqual(["i1"]);
  expect(outsideReaches(access, "b1")).toBe(true);
  expect(outsideReaches(access, "b3")).toBe(false);
  expect(outsideReaches(section({ connections: [link("c3", "all", { kind: "full" })] }), "b3")).toBe(true);
  expect(outsideReaches(null, "b1")).toBe(false);
});
