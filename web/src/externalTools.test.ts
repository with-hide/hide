import { expect, it } from "vitest";
import { botConnections, outsideReaches } from "./externalTools";
import type { AccessConnection, AccessSection } from "./snapshot";

const link = (id: string, name: string, mode: AccessConnection["mode"]): AccessConnection => ({
  id, name, mode, program: null, created_ms: 0, last_used_ms: 0, post_count: 0, agent_count: 0, mission_count: 0,
} as AccessConnection);
const section = (over: Partial<AccessSection>): AccessSection => ({ machine: "m", limit: 16, pending: [], invites: [], connections: [], ...over });

it("gives a bot its own connections and codes, and says an outside AI reaches it only through them (B1, B5, B13)", () => {
  const access = section({
    connections: [link("c1", "Hermes", { kind: "bot", bot: "b1" }), link("c2", "orca", { kind: "bot", bot: "b2" })],
    invites: [{ id: "i1", name: "new", mode: { kind: "bot", bot: "b1" }, created_ms: 0, expires_ms: 1 }],
  });
  expect(botConnections(access, "b1").connections.map((row) => row.id)).toEqual(["c1"]);
  expect(botConnections(access, "b1").invites.map((row) => row.id)).toEqual(["i1"]);
  expect(outsideReaches(access, "b1")).toBe(true);
  expect(outsideReaches(access, "b3")).toBe(false);
  expect(outsideReaches(section({ connections: [link("c3", "all", { kind: "full" })] }), "b3")).toBe(false);
  expect(outsideReaches(null, "b1")).toBe(false);
});
