// The changed rows of the lists that carry a row per pane, project or device (ADR 0009, Changed rows). The rows a
// patch does not name stay the objects they were, whatever moved around them, so nothing drawn from one draws again.

import type { RestPatch, RestPatchStep } from "./generated/hided-ws";
import type { SnapshotRest } from "./snapshot";
import { share } from "./share";

/** A patch that does not follow the state held: only a whole snapshot can say what the core has now. */
export class RestPatchMismatch extends Error {
  constructor(why: string) {
    super(`rest patch does not follow the state held: ${why}`);
    this.name = "RestPatchMismatch";
  }
}

type Fields = Record<string, unknown>;

/** `rest`, the state at `revision`, with `patch` laid on it. */
export function patchedRest(rest: SnapshotRest, revision: number, patch: RestPatch): SnapshotRest {
  if (patch.base !== revision) throw new RestPatchMismatch(`it follows revision ${patch.base}, held ${revision}`);
  const next = { ...rest } as Fields;
  for (const group of ["navigator", "status"] as const) {
    const fields = patch[group];
    if (fields) next[group] = object(next[group], fields, [], group);
  }
  return next as SnapshotRest;
}

function taken(before: unknown, step: RestPatchStep, at: string): unknown {
  if ("to" in step) return share(before, step.to);
  return "key" in step ? list(before, step, at) : object(before, step.in ?? {}, step.drop ?? [], at);
}

function object(before: unknown, changed: Record<string, RestPatchStep>, dropped: string[], at: string): Fields {
  if (typeof before !== "object" || before === null || Array.isArray(before)) throw new RestPatchMismatch(`${at} is no object`);
  const next = { ...before } as Fields;
  for (const [name, step] of Object.entries(changed)) next[name] = taken(next[name], step, `${at}.${name}`);
  for (const name of dropped) delete next[name];
  return next;
}

function list(before: unknown, step: Extract<RestPatchStep, { key: string }>, at: string): unknown[] {
  if (!Array.isArray(before)) throw new RestPatchMismatch(`${at} is no list`);
  const rows = new Map<string, unknown>(before.map((row: Fields) => [row[step.key] as string, row]));
  for (const [id, change] of Object.entries(step.rows ?? {})) {
    if (!rows.has(id) && !("to" in change)) throw new RestPatchMismatch(`${at} has no row ${id}`);
    rows.set(id, taken(rows.get(id), change, at));
  }
  // Without an order the rows are the ones held, in their places.
  if (!step.order) return [...rows.values()];
  return step.order.map((id) => {
    if (!rows.has(id)) throw new RestPatchMismatch(`${at} has no row ${id}`);
    return rows.get(id);
  });
}
