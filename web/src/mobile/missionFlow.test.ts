import { expect, it } from "vitest";
import { flowOrder, MAX_LANES, missionFlow, type Flow, type FlowStep } from "./missionFlow";

/** Steps written `key: the ones it waits on`, `*` after a key that is done. */
function plan(...lines: string[]): FlowStep[] {
  return lines.map((line) => {
    const [key, after = ""] = line.split(":");
    return { key: key!.replace("*", "").trim(), after: after.split(" ").filter(Boolean), done: key!.includes("*") };
  });
}

/** The flow as a person follows it: from every dot, each line down to the dots it ends in, as `a>b`. A shared lane ends in more than one. */
function followed({ rows }: Flow): string[] {
  const found = new Set<string>();
  rows.forEach((row, start) => {
    for (const { lane } of row.out) {
      for (let at = start + 1; at < rows.length; at += 1) {
        if (rows[at]!.into.some((line) => line.lane === lane)) found.add(`${row.key}>${rows[at]!.key}`);
        if (!rows[at]!.through.some((line) => line.lane === lane)) break;
      }
    }
  });
  return [...found].sort();
}

const flowOf = (steps: FlowStep[]) => missionFlow(flowOrder(steps));
const dots = (flow: Flow) => flow.rows.map((row) => row.lane);

it("draws a chain as one line down one lane, and a wait a longer one already says not at all", () => {
  const flow = flowOf(plan("a", "b: a", "c: a b", "d: c", "e: d", "f: a e"));
  expect(followed(flow)).toEqual(["a>b", "b>c", "c>d", "d>e", "e>f"]);
  expect([flow.lanes, dots(flow)]).toEqual([1, [0, 0, 0, 0, 0, 0]]);
  expect([flow.rows[0]!.into, flow.rows[5]!.out]).toEqual([[], []]);
});

it("splits for steps side by side and joins where one waits on several (mission-184's own plan)", () => {
  const flow = flowOf(plan("parts*", "start*", "work*: parts", "talk: parts", "home: parts", "pages: parts", "inputs: start talk", "verify: work home pages inputs"));
  expect(followed(flow)).toEqual(["home>verify", "inputs>verify", "pages>verify", "parts>home", "parts>pages", "parts>talk", "parts>work", "start>inputs", "talk>inputs", "work>verify"].sort());
  expect(flow.lanes).toBeLessThanOrEqual(MAX_LANES);
});

it("brings eight steps into one line for the step that waits on them all", () => {
  const keys = ["a", "b", "c", "d", "e", "f", "g", "h"];
  const flow = flowOf(plan(...keys, `end: ${keys.join(" ")}`));
  expect(followed(flow)).toEqual(keys.map((key) => `${key}>end`));
  // One line to the end, and one lane for the dots that join it.
  expect([flow.lanes, dots(flow)]).toEqual([2, [0, 1, 1, 1, 1, 1, 1, 1, 0]]);
});

it("keeps the plan's order, moving a step down only past the ones it waits on", () => {
  // `late` was added at the plan's end, in front of the finished `b`.
  expect(flowOrder(plan("a*", "b*: late", "c: b", "d", "late*: a")).map((step) => step.key)).toEqual(["a", "d", "late", "b", "c"]);
  expect(flowOrder(plan("a: b", "b: a", "c")).map((step) => step.key)).toEqual(["c", "a", "b"]);
});

it("gives a step nothing joins a dot and no line, beside the ones that pass it", () => {
  const flow = flowOf(plan("a", "alone", "b: a gone"));
  expect(followed(flow)).toEqual(["a>b"]);
  expect(flow.rows[1]).toEqual({ key: "alone", lane: 1, through: [{ lane: 0, from: 0 }], into: [], out: [] });
  const apart = flowOf(plan("a", "b", "c"));
  expect([apart.lanes, dots(apart), followed(apart)]).toEqual([1, [0, 0, 0], []]);
});

it("colours a line by the step it still waits on, once the others that join it are done", () => {
  const flow = flowOf(plan("a*", "b", "c*", "end: a b c"));
  // From a alone it is a's; b joins it at work, and c, done, leaves it b's.
  expect(flow.rows.map((row) => [...row.into, ...row.out].map((line) => line.from))).toEqual([[0], [1], [1], [1]]);
});

it("splits a step into fewer lines before it draws a wait the plan does not have", () => {
  const steps = plan("s", "a: s", "b: s", "c: s", "d: s", "e: s", "f: s", "end: a b c d e f");
  const flow = flowOf(steps);
  expect(followed(flow)).toEqual(steps.flatMap((step) => step.after.map((before) => `${before}>${step.key}`)).sort());
  expect(flow.lanes).toBeLessThanOrEqual(MAX_LANES);
});

it("never runs more than four lines beside each other, the rest sharing the outermost, and leaves no wait out", () => {
  const wide = plan("s", "a: s", "b: s", "c: s", "d: s", "e: s", "f: s", "a2: a", "b2: b", "c2: c", "d2: d", "e2: e", "f2: f");
  const flow = flowOf(wide);
  expect(flow.lanes).toBe(MAX_LANES);
  for (const step of wide) for (const before of step.after) expect(followed(flow)).toContain(`${before}>${step.key}`);
});

it("draws exactly the waits of twenty steps that cross", () => {
  const steps = plan(
    "n1*", "n2*: n1", "n3*: n1", "n4*: n2", "n5*: n2 n3", "n6*: n4", "n7: n5", "n8: n6 n7", "n9: n7", "n10: n8", "n11: n9", "n12: n10 n11", "n13: n12", "n14: n12", "n15: n13", "n16: n13 n14", "n17: n15", "n18: n16", "n19: n17 n18", "n20: n19",
  );
  const flow = flowOf(steps);
  expect(followed(flow)).toEqual(steps.flatMap((step) => step.after.map((before) => `${before}>${step.key}`)).sort());
  expect(flow.lanes).toBeLessThanOrEqual(MAX_LANES);
});
