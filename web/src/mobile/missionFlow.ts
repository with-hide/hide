// Where each step of a mission stands on the phone's page and which lines run beside it (mission-184 F2,
// docs/ui-behavior/phone-app/missions-and-prs.md): the steps are one list, and at its left a line goes from a step to the step that
// starts only once it is done. Numbers alone, no size and no colour, so the rule is read and tested without a screen.

import { transitiveReduction } from "../projectBoard";

/** The most lines that run beside each other; what is over shares the outermost. */
export const MAX_LANES = 4;

/** A step as the lines read it: the steps it waits on, and whether it is behind the ones that wait on it. */
export type FlowStep = { key: string; after: readonly string[]; done: boolean };

/** A line in a lane, coloured by the step at `from`, an index into the rows: the first it comes from that is not done, else the first. */
export type FlowLine = { lane: number; from: number };

/**
 * A step's row: the lane its dot is in, the lines that pass it from its top to its foot, those that come into its dot from the top and
 * those that leave it for the foot. A line that leaves into a lane that already passes joins it there.
 */
export type FlowRow = { key: string; lane: number; through: FlowLine[]; into: FlowLine[]; out: FlowLine[] };

export type Flow = { rows: FlowRow[]; lanes: number };

/** The steps in the plan's order, a step moved down only where the plan has it over one it waits on. A loop, which a plan refuses, is cut at its first step. */
export function flowOrder<S extends Pick<FlowStep, "key" | "after">>(steps: readonly S[]): S[] {
  const left = [...steps];
  const ordered: S[] = [];
  while (left.length > 0) {
    const free = left.findIndex((step) => !left.some((other) => other !== step && step.after.includes(other.key)));
    ordered.push(...left.splice(Math.max(free, 0), 1));
  }
  return ordered;
}

/**
 * The lines beside `steps`, which stand in their order (`flowOrder`). Steps one step waits on join in one line to it, and a step others
 * wait on side by side splits into a line for each. A wait that others already say is not drawn again: with b after a and c after b, no
 * line goes from a to c past b. Where that takes more than `MAX_LANES`, a step splits into fewer lines, the last of which goes on past
 * each step it comes to; only when that is still too many do lines of different steps share the outermost lane.
 */
export function missionFlow(steps: readonly FlowStep[]): Flow {
  const at = new Map(steps.map((step, index) => [step.key, index]));
  const edges = steps.flatMap((step, index) => step.after.flatMap((key) => ((at.get(key) ?? index) < index ? [{ from: key, to: step.key }] : [])));
  const next = steps.map((): number[] => []);
  for (const edge of transitiveReduction(edges)) next[at.get(edge.from)!]!.push(at.get(edge.to)!);
  for (const waits of next) waits.sort((a, b) => a - b);
  for (let split = MAX_LANES; split > 1; split -= 1) {
    const drawn = draw(steps, next, split);
    if (drawn.exact) return drawn.flow;
  }
  return draw(steps, next, 1).flow;
}

/** A line in its lane: the steps it goes to and the one that colours it. */
type Held = { to: Set<number>; from: number };

/** Draws the lines with at most `split` new ones from one step; `exact` while no line reads as a wait the plan does not have. */
function draw(steps: readonly FlowStep[], next: readonly (readonly number[])[], split: number): { flow: Flow; exact: boolean } {
  const held: (Held | null)[] = Array.from({ length: MAX_LANES }, () => null);
  const outermost = MAX_LANES - 1;
  const lines = (which: (line: Held) => boolean) => held.flatMap((line, lane) => (line && which(line) ? [{ lane, from: line.from }] : []));
  const free = () => {
    const lane = held.indexOf(null);
    return lane < 0 ? null : lane;
  };
  let lanes = 0;
  let exact = true;
  const rows = steps.map((step, index): FlowRow => {
    const into = lines((line) => line.to.has(index));
    for (const { lane } of into) {
      held[lane]!.to.delete(index);
      if (held[lane]!.to.size === 0) held[lane] = null;
    }
    // The dot ends the line that comes to it; it stands on one that goes on past it only where no lane is free.
    const lane = into.find((line) => !held[line.lane])?.lane ?? free() ?? into[0]?.lane ?? outermost;
    if (held[lane]) exact = false;
    const through = lines(() => true);
    const out = new Set<number>();
    const opened: number[] = [];
    for (const to of next[index]!) {
      const joined = held.findIndex((line) => line?.to.size === 1 && line.to.has(to));
      if (joined >= 0) {
        const line = held[joined]!;
        if (steps[line.from]!.done) line.from = index;
        out.add(joined);
        continue;
      }
      const empty = opened.length < split ? (held[lane] ? free() : lane) : null;
      if (empty !== null) {
        held[empty] = { to: new Set([to]), from: index };
        opened.push(empty);
        out.add(empty);
        continue;
      }
      if (opened.length === 0) exact = false;
      const shared = opened.at(-1) ?? outermost;
      const line = held[shared]!;
      line.to.add(to);
      if (steps[line.from]!.done) line.from = index;
      out.add(shared);
    }
    const left = [...out].map((each) => ({ lane: each, from: held[each]!.from }));
    lanes = Math.max(lanes, lane + 1, ...[...through, ...left].map((line) => line.lane + 1));
    return { key: step.key, lane, through, into, out: left };
  });
  return { flow: { rows, lanes }, exact };
}
