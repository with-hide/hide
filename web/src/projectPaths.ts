// What a path names in a registered project, on whichever machine holds the
// project. A window reads its own computer's paths through its desktop host;
// a connected device's, another computer's shown here, and any path in a page
// with no desktop host are asked of the machine that holds them, over the file
// channel the viewers read with: a read of a file's first byte, which that
// machine confines to the project's folder. A path outside every project is
// never asked for. A session's answers (`answerPaths.ts`) and a terminal's
// links (`terminalLinkProvider.ts`) share these checks.
//
// Bounds: answers are kept `CHECK_TTL_MS`, at most `CHECKS_KEPT` of them, the
// oldest let go first; at most `CHECKING` reads run at once, one per path
// however many ask, and a read that gets no answer in `CHECK_WAIT_MS` is
// unknown (with a diagnostic), so a device gone quiet holds nothing back.

import { requestFileBytesWithTotal } from "./fileBytes";
import { catalogWorkspaces, type SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { longestRoot } from "./terminalLinks";

/** How long a check is trusted, so a file made after a miss is found soon after. */
export const CHECK_TTL_MS = 10_000;
/** Checks kept; the oldest goes first. */
export const CHECKS_KEPT = 512;
/** Checks read at once, across every answer and terminal on screen; the rest wait their turn. */
export const CHECKING = 4;
/** How long one check waits for its read. */
export const CHECK_WAIT_MS = 10_000;

/** `none` is nothing there, or a path that leaves the project; `unknown` is a read that failed or never answered. */
export type ProjectPathKind = "file" | "directory" | "none" | "unknown";

/** The registered checkout of `device` that holds `path`, by the longest root as the terminal's links choose (`longestRoot`). */
export function projectRoot(rest: SnapshotRest | null, device: string, path: string): string | null {
  const roots = catalogWorkspaces(rest)
    .filter((workspace) => workspace.device_id === device)
    .flatMap((workspace) => workspace.checkouts.map((checkout) => ({ root: checkout.path, owner: checkout.path })));
  return longestRoot(path, roots)?.owner ?? null;
}

type Check = { kind: ProjectPathKind; at: number };
const checks = new Map<string, Check>();
/** Checks being read now, so a second asker of the same path waits on the same read. */
const reading = new Map<string, Promise<ProjectPathKind>>();
/** Checks waiting for one of the `CHECKING` turns. */
const turns: (() => void)[] = [];
let checking = 0;

/** What `path` under the checkout at `root` names on `device`; `here` is the core's own machine, whose files are read without naming a device. */
export function projectPathKind(path: string, device: string, root: string, here: string, now = Date.now()): Promise<ProjectPathKind> {
  const key = `${device}\n${path}`;
  const hit = checks.get(key);
  if (hit && now - hit.at < CHECK_TTL_MS) return Promise.resolve(hit.kind);
  const pending = reading.get(key);
  if (pending) return pending;
  const read = (async () => {
    if (checking >= CHECKING) await new Promise<void>((turn) => turns.push(turn));
    checking += 1;
    let kind: ProjectPathKind;
    try {
      kind = await withinCheck(requestFileBytesWithTotal(path, { length: 1 }, device === here ? null : { device, root }), device);
    } finally {
      checking -= 1;
      turns.shift()?.();
    }
    reading.delete(key);
    checks.delete(key);
    checks.set(key, { kind, at: now });
    while (checks.size > CHECKS_KEPT) checks.delete(checks.keys().next().value!);
    return kind;
  })();
  reading.set(key, read);
  return read;
}

/** What a refused read says of its path (`Refusal::code` in `hided/src/boundary.rs`). */
function refusedKind(error: unknown): ProjectPathKind {
  switch (error instanceof Error ? error.message : "") {
    case "not_a_file":
      return "directory";
    case "not_found":
    case "outside_checkout":
    case "invalid_path":
      return "none";
    default:
      return "unknown";
  }
}

function withinCheck(read: Promise<unknown>, device: string): Promise<ProjectPathKind> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      useShellStore.getState().noteDiagnostic(`project path: no answer within ${CHECK_WAIT_MS} ms device=${device}`);
      resolve("unknown");
    }, CHECK_WAIT_MS);
    read.then(() => "file" as const, refusedKind).then((kind) => {
      clearTimeout(timer);
      resolve(kind);
    });
  });
}

/** Forgets every check (tests). */
export function clearProjectPathChecks(): void {
  checks.clear();
  reading.clear();
}
