import { describe, expect, it } from "vitest";
import { standOwnAsks, type OwnAsk } from "./ownAsks";

const ask = (thread: number, since: number, device = "local"): OwnAsk => ({
  kind: "desk",
  group: "needs_you",
  ask: { id: `desk:${thread}:1`, thread, title: `thread ${thread}`, since_unix_ms: since, ask: { kind: "question", line: "?" }, device_id: device },
});
type Row = { name: string; since: number | null; device: string };
const row = (name: string, since: number | null, device = "local"): Row => ({ name, since, device });
const names = (lines: ReturnType<typeof standOwnAsks<Row>>) => lines.map((line) => ("own" in line ? `ask ${line.own.kind === "desk" ? line.own.ask.thread : "?"}` : line.row.name));

// PRD hide-bot-threads D-29 with the operator decisions of 2026-11-08 and
// 2026-11-14: the sidebar, the 태스크 list and the Overview stand an own ask
// among the agents by this one rule, so each reads the same order.
describe("standOwnAsks", () => {
  it("stands each ask before the rows that wait since earlier, newest first, keeping the rows' order", () => {
    const lines = standOwnAsks([row("a", 300), row("b", 100)], [ask(1, 50), ask(2, 200), ask(3, 400)], "local", (r) => r.device, (r) => r.since);
    expect(names(lines)).toEqual(["ask 3", "a", "ask 2", "b", "ask 1"]);
  });

  it("lets every ask stand before a row that waits since no time", () => {
    const lines = standOwnAsks([row("blocked", null), row("a", 300)], [ask(1, 50), ask(2, 200)], "local", (r) => r.device, (r) => r.since);
    expect(names(lines)).toEqual(["ask 2", "ask 1", "blocked", "a"]);
  });

  it("draws device by device, the front device's first", () => {
    const lines = standOwnAsks([row("far", 900, "mini"), row("near", 100)], [ask(1, 500, "mini"), ask(2, 50)], "local", (r) => r.device, (r) => r.since);
    expect(names(lines)).toEqual(["near", "ask 2", "far", "ask 1"]);
  });
});
