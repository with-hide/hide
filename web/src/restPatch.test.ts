import { describe, expect, it } from "vitest";
import fixture from "../../contracts/fixtures/rest-patch.json";
import type { RestPatchStep } from "./generated/hided-ws";
import { patchedRest, RestPatchMismatch } from "./restPatch";
import type { SnapshotRest } from "./snapshot";

const restOf = (scope: unknown) => ({ navigator: { agent_scope: scope } }) as unknown as SnapshotRest;
const lay = (rest: SnapshotRest, step: RestPatchStep, base = 7) => patchedRest(rest, 7, { base, navigator: { agent_scope: step } });
const scopeOf = (rest: SnapshotRest) => rest.navigator!.agent_scope as unknown as Record<string, never>;

describe("a rest patch", () => {
  it("leaves the state a whole snapshot would, over the core's own chain of random edits", () => {
    let rest = restOf(fixture.states[0]);
    (fixture.steps as unknown as RestPatchStep[]).forEach((step, at) => {
      rest = lay(rest, step);
      expect(scopeOf(rest), `after step ${at}`).toEqual(fixture.states[at + 1]);
    });
  });

  it("keeps every row it does not name the same object, through a reorder, an added row and a removed one", () => {
    const rest = restOf({ rows: [{ pane_id: "a", n: 1 }, { pane_id: "b", n: 1, tags: { x: 1 } }, { pane_id: "c", n: 1 }], other: { n: 1 } });
    const [a, b] = scopeOf(rest).rows as unknown as { tags: unknown }[];
    const next = lay(rest, { in: { rows: { key: "pane_id", rows: { b: { in: { n: { to: 2 } } }, d: { to: { pane_id: "d", n: 1 } } }, order: ["b", "d", "a"] } } });
    const rows = scopeOf(next).rows as unknown as { pane_id: string; n: number; tags: unknown }[];
    expect(rows.map((row) => [row.pane_id, row.n])).toEqual([["b", 2], ["d", 1], ["a", 1]]);
    expect(rows[2]).toBe(a);
    expect(rows[0]).not.toBe(b);
    expect(rows[0]!.tags).toBe(b!.tags);
    expect(scopeOf(next).other).toBe(scopeOf(rest).other);
    expect(scopeOf(rest).rows).toHaveLength(3);
  });

  it("is refused where it does not follow the state held, a missed or a repeated one alike", () => {
    const rest = restOf({ rows: [{ pane_id: "a" }] });
    expect(() => lay(rest, { in: {} }, 6)).toThrow(RestPatchMismatch);
    expect(() => lay(rest, { in: {} }, 8)).toThrow(RestPatchMismatch);
    expect(() => lay(rest, { in: { rows: { key: "pane_id", rows: { gone: { in: {} } } } } })).toThrow(RestPatchMismatch);
    expect(() => lay(rest, { in: { rows: { key: "pane_id", order: ["a", "gone"] } } })).toThrow(RestPatchMismatch);
    expect(() => patchedRest({} as SnapshotRest, 7, { base: 7, status: {} })).toThrow(RestPatchMismatch);
  });
});
