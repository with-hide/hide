import { describe, expect, it } from "vitest";
import type { ServerFrame } from "./protocol";
import { applyFrame, resetForHost, usePhone } from "./store";

// A Hide ahead of this bundle under the same phone protocol may send what the
// bundle predates (docs/ARCHITECTURE.md, the phone app): the bundle passes
// over it and keeps drawing what it knows.
describe("a bundle against a newer Hide of its phone protocol", () => {
  it("passes over a frame type it predates and leaves its screens as they were", () => {
    applyFrame({ type: "meta", push_mode: "always", other_phones: 1 });
    const before = usePhone.getState();
    expect(() => applyFrame({ type: "later_screen", items: [{ id: "x" }] } as unknown as ServerFrame)).not.toThrow();
    expect(usePhone.getState()).toBe(before);
  });

  it("reads a frame it knows that carries a field it predates", () => {
    // Older computers may still send off; receiving is this phone's choice.
    applyFrame({ type: "meta", push_mode: "off", other_phones: 0 });
    applyFrame({ type: "meta", push_mode: "always", other_phones: 2, machines: [{ machine: "mini-node", name: "Mac mini" }], later_field: { on: true } } as unknown as ServerFrame);
    expect(usePhone.getState()).toMatchObject({ otherMachines: [{ machine: "mini-node" }] });
  });
});

// mission-164: an agent a definition file adds comes under a key of its own (`added_agents`), since the page of 1.4.3 stops at a kind
// it was not built with in `agents`; this page lists it after the catalog's, and reads a computer of 1.4.3, which sends none.
it("lists the agents a definition file adds after the catalog's, and reads a computer that sends none", () => {
  const agent = (id: string, label: string) => ({ id, label, state: "ready" as const, detail: null, signed_in: null, login_command: "", models: [], efforts: [] });
  const listed = () => usePhone.getState().bots?.agents?.map((one) => one.id);
  applyFrame({ type: "bots", bots: [], rows: [], agents: [agent("claude", "Claude Code")], added_agents: [agent("hermes", "Hermes Agent")] });
  expect(listed()).toEqual(["claude", "hermes"]);
  applyFrame({ type: "bots", bots: [], rows: [], agents: [agent("claude", "Claude Code")] });
  expect(listed()).toEqual(["claude"]);
  // A computer that takes no pick from the phone sends no agents, which is not a list of none.
  applyFrame({ type: "bots", bots: [], rows: [] });
  expect(listed()).toBeUndefined();
  resetForHost("one");
});
