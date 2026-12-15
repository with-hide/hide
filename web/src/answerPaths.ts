// File paths in an answer's words (feedback 2 frame M [2]): which spellings
// in Desk's answers and a session's text are paths, and what each names.
//
// One rule decides it. A path is read the way a terminal link reads one
// (`parseToken` in `terminalLinks.ts`): from a word of prose, or from inline
// code that holds the path alone; a fenced code block stays code. A relative
// path is read under the session's own folder. What it names decides the
// chip: a file that exists inside a registered project of the session's
// machine is a project chip, opened on Desk's desk; a file or folder of
// this computer outside every project is an outside chip, revealed in the
// system's file manager and never opened; anything else (nothing there, a
// folder inside a project, an outside path of a connected device, which this
// computer's file manager cannot show) stays words.
//
// Bounds: at most `MAX_PATHS` paths are looked up per answer; a file inside a
// project is checked by reading its first byte over the file channel, which a
// device answers itself, and an outside path through the desktop host's
// check (`probePaths`, cached as the terminal's links are); both answers are
// kept `CHECK_TTL_MS`, at most `CHECKS_KEPT` of them, the oldest let go first.
// Every answer on screen shares one line of project file checks: at most
// `CHECKING` read at once, one read per file however many answers name it,
// and a read that gets no answer in `CHECK_WAIT_MS` counts as no file (with a
// diagnostic), so a device gone quiet keeps no answer's chips from showing.

import { requestFileBytesWithTotal } from "./fileBytes";
import { hostBridge } from "./host";
import { windowDeviceId } from "./screenMachine";
import type { DeskOutput } from "./desk";
import { projectPlace } from "./projects";
import { catalogWorkspaces, checkoutAtRoot, localDeviceId, type CheckoutPlace, type SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { pathLookups, probePaths, terminalPathOwner } from "./terminalLinkProvider";
import { absolutePathRoot, longestRoot, normalize, parseToken, pathBelow, underFolder } from "./terminalLinks";

/** Paths one answer looks up; the rest stay words. */
export const MAX_PATHS = 32;
/** How long a project file's check is trusted, so a file made after a miss becomes a chip soon after. */
export const CHECK_TTL_MS = 10_000;
/** Project file checks kept; the oldest goes first. */
export const CHECKS_KEPT = 512;
/** Project file checks read at once, across every answer on screen; the rest wait their turn. */
export const CHECKING = 4;
/** How long one check waits for its read before it counts as no file. */
export const CHECK_WAIT_MS = 10_000;

/** A path as an answer wrote it: where it stands (`from` to `to`, a code span's backticks included) and its spelling. */
export type WrittenPath = { from: number; to: number; written: string };

/** What a written path names: a project's file, read and opened under its checkout; or a file or folder (`folder`) of this computer outside every project, by its physical path. */
export type FoundAnswerPath =
  | { kind: "project"; path: string; device: string; root: string }
  | { kind: "outside"; path: string; folder: boolean };

/** A project a Hide Bot thread worked in, by the catalog's id and its name (`DeskThreadRow.projects`). */
export type ThreadProject = { id: string; label: string };

/** A project's folder on its machine, under which a relative path of a Hide Bot thread's own words is read. */
export type AnswerFolder = { device: string; cwd: string };

/**
 * Where a session's words were written: its machine and its own folder (null for Desk, whose folder is no project).
 * `folders`, a Hide Bot thread's projects at their home checkouts (`DeskThreadRow.projects`, operator 2026-12-04): a
 * relative path is read under each after `cwd`, in their order, the first that holds the file winning; an absolute or
 * `~/` path is read on `device` alone, as before.
 */
export type AnswerPlace = { device: string; cwd: string | null; folders?: readonly AnswerFolder[] };

const FENCE = /^ {0,3}(`{3,}|~{3,})/;

/**
 * The paths `text` writes, in order, outside fenced code blocks: each word of
 * prose a path reads from, and each inline code span that holds a path alone.
 */
export function writtenPaths(text: string): WrittenPath[] {
  const found: WrittenPath[] = [];
  let fence: string | null = null;
  let offset = 0;
  for (const line of text.split("\n")) {
    const start = offset;
    offset += line.length + 1;
    const marker = FENCE.exec(line)?.[1] ?? null;
    if (fence !== null) {
      if (marker !== null && marker[0] === fence[0] && marker.length >= fence.length && line.trim() === marker) fence = null;
      continue;
    }
    if (marker !== null) {
      fence = marker;
      continue;
    }
    readLine(line, start, found);
  }
  return found;
}

/** A line's paths: inline code spans first, as whole spans, then the words between them. */
function readLine(line: string, start: number, found: WrittenPath[]): void {
  const code = /(`+)([^`]+?)\1(?!`)/g;
  let prose = 0;
  for (let match = code.exec(line); match; match = code.exec(line)) {
    readWords(line.slice(prose, match.index), start + prose, found);
    const inner = match[2]!.trim();
    // Code with words in it (a command) stays code; only a path alone becomes a chip.
    const read = /\s/.test(inner) ? null : parseToken(inner);
    if (read && read.target.kind === "path" && read.lead === 0 && read.trail === 0) found.push({ from: start + match.index, to: start + match.index + match[0].length, written: read.target.path });
    prose = match.index + match[0].length;
  }
  readWords(line.slice(prose), start + prose, found);
}

function readWords(words: string, start: number, found: WrittenPath[]): void {
  for (const word of words.matchAll(/\S+/g)) {
    // A Markdown link keeps its own syntax; its address is not a chip.
    if (word[0].includes("](")) continue;
    const read = parseToken(word[0]);
    if (!read || read.target.kind !== "path") continue;
    const from = start + word.index! + read.lead;
    found.push({ from, to: from + read.text.length, written: read.target.path });
  }
}

/** The session's machine and its own folder, from the pane the core lists; null when no checkout holds the pane. */
export function answerPlace(rest: SnapshotRest | null, paneId: string): AnswerPlace | null {
  for (const workspace of catalogWorkspaces(rest)) {
    for (const checkout of workspace.checkouts) {
      const pane = checkout.tabs.flatMap((tab) => tab.panes).find((row) => row.id === paneId);
      if (pane) return { device: workspace.device_id, cwd: pane.cwd || checkout.path };
    }
  }
  return null;
}

/** The registered checkout of `device` that holds `path`, by the longest root as the terminal's links choose (`longestRoot`). */
function lexicalOwner(rest: SnapshotRest | null, device: string, path: string): string | null {
  const roots = catalogWorkspaces(rest)
    .filter((workspace) => workspace.device_id === device)
    .flatMap((workspace) => workspace.checkouts.map((checkout) => ({ root: checkout.path, owner: checkout.path })));
  return longestRoot(path, roots)?.owner ?? null;
}

/** Folders a Hide Bot thread's own words read a relative path under; past it the rest are not read. */
export const MAX_THREAD_FOLDERS = 8;

/**
 * The registered checkout a file a thread opened lies in, null for a web address, a relative path, or a file outside
 * every listed checkout. A View's `checkout` is the key of the list that holds it, a checkout's folder or, for one on
 * Hide Bot's desk, the desk's key (`hide:desk`, `DESK_CALLER`), which names no folder: the file's own checkout is then
 * read from its path.
 */
export function fileCheckout(rest: SnapshotRest | null, file: Pick<DeskOutput, "path" | "device_id" | "checkout">): CheckoutPlace | null {
  if (file.path === null || !absolutePathRoot(file.path)) return null;
  const device = file.device_id ?? localDeviceId(rest);
  const listedRoot = file.checkout ? checkoutAtRoot(rest, device, file.checkout) : null;
  if (listedRoot) return listedRoot;
  const owner = lexicalOwner(rest, device, normalize(file.path));
  return owner ? checkoutAtRoot(rest, device, owner) : null;
}

/**
 * The folders a Hide Bot thread's own words read a relative path under (operator 2026-12-04): first each file the bot
 * itself opened in the thread (`opened`, the thread's own Views), its own folder and each above it up to the checkout
 * that holds it, nearest first, since the bot's relative path is relative to where it worked; then the projects the
 * thread worked in (`DeskThreadRow.projects`, the core's record, which holds those files' projects too), at their home
 * checkouts. Every checkout root is kept before any folder between a file and its root (`MAX_THREAD_FOLDERS` counts
 * both), so a file opened deep inside a checkout never pushes a root out; a file no listed checkout holds, or one not
 * written as an absolute path, adds nothing, and a project Hide no longer lists has no home to read under.
 */
export function threadFolders(rest: SnapshotRest | null, projects: readonly ThreadProject[], opened: readonly DeskOutput[]): AnswerFolder[] {
  const chains: { device: string; between: string[]; root: string }[] = [];
  for (const file of opened) {
    const place = fileCheckout(rest, file);
    if (!place || file.path === null) continue;
    const device = place.device;
    const path = normalize(file.path);
    const top = place.checkout.path.replace(/\/+$/u, "");
    // The folders between the file and its root, by the rule that found the root (`pathBelow`), so a Windows path
    // written in another case than its checkout still gives them; each is spelled from the root as registered.
    const below = pathBelow(path, top);
    if (below === null) continue;
    const steps = below.split("/").slice(0, -1);
    const between = steps.map((_, at) => `${top}/${steps.slice(0, steps.length - at).join("/")}`);
    chains.push({ device, between, root: top });
  }
  const homes = projects.flatMap((project) => {
    const place = projectPlace(rest, project.id);
    return place ? [{ device: place.device, cwd: place.checkout.path }] : [];
  });
  const same = (a: AnswerFolder, b: AnswerFolder) => a.device === b.device && a.cwd === b.cwd;
  const roots: AnswerFolder[] = [];
  for (const root of [...chains.map((chain) => ({ device: chain.device, cwd: chain.root })), ...homes]) if (!roots.some((one) => same(one, root))) roots.push(root);
  let room = Math.max(0, MAX_THREAD_FOLDERS - roots.length);
  const folders: AnswerFolder[] = [];
  const add = (folder: AnswerFolder) => {
    if (!folders.some((one) => same(one, folder))) folders.push(folder);
  };
  for (const chain of chains) {
    for (const cwd of chain.between) {
      if (room === 0) break;
      if (folders.some((one) => same(one, { device: chain.device, cwd }))) continue;
      add({ device: chain.device, cwd });
      room -= 1;
    }
    add({ device: chain.device, cwd: chain.root });
  }
  for (const home of homes) add(home);
  return folders.slice(0, Math.max(MAX_THREAD_FOLDERS, 0));
}

/** The folders' content as one string, so a caller keeps one value while a new snapshot leaves them as they were. */
export function threadFoldersKey(folders: readonly AnswerFolder[]): string {
  return folders.map((folder) => `${folder.device}\t${folder.cwd}`).join("\n");
}

type Check = { exists: boolean; at: number };
const checks = new Map<string, Check>();
/** Checks being read now, so a second answer naming the same file waits on the same read. */
const reading = new Map<string, Promise<boolean>>();
/** Checks waiting for one of the `CHECKING` turns. */
const turns: (() => void)[] = [];
let checking = 0;

/** Whether a project's file exists, read as its first byte under its checkout on its machine; a folder or a refused read is no file. */
function projectFileExists(path: string, device: string, root: string, here: string, now: number): Promise<boolean> {
  const key = `${device}\n${path}`;
  const hit = checks.get(key);
  if (hit && now - hit.at < CHECK_TTL_MS) return Promise.resolve(hit.exists);
  const pending = reading.get(key);
  if (pending) return pending;
  const read = (async () => {
    if (checking >= CHECKING) await new Promise<void>((turn) => turns.push(turn));
    checking += 1;
    let exists: boolean;
    try {
      exists = await withinCheck(requestFileBytesWithTotal(path, { length: 1 }, device === here ? null : { device, root }), device, path);
    } finally {
      checking -= 1;
      turns.shift()?.();
    }
    reading.delete(key);
    checks.delete(key);
    checks.set(key, { exists, at: now });
    while (checks.size > CHECKS_KEPT) checks.delete(checks.keys().next().value!);
    return exists;
  })();
  reading.set(key, read);
  return read;
}

/** Whether `read` answered with the file: a refusal is no file, and so is no answer within `CHECK_WAIT_MS`. */
function withinCheck(read: Promise<unknown>, device: string, path: string): Promise<boolean> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      useShellStore.getState().noteDiagnostic(`answer path: no answer within ${CHECK_WAIT_MS} ms device=${device} path=${path}`);
      resolve(false);
    }, CHECK_WAIT_MS);
    read.then(() => true, () => false).then((exists) => {
      clearTimeout(timer);
      resolve(exists);
    });
  });
}

/** Forgets every check (tests). */
export function clearAnswerPathChecks(): void {
  checks.clear();
  reading.clear();
}

/**
 * What each written path names, by its spelling; a path that names nothing a
 * chip can stand for is left out. `here` is the core's own machine, whose
 * files are read without naming a device.
 */
export async function findAnswerPaths(written: readonly string[], place: AnswerPlace, rest: SnapshotRest | null, here: string, now = Date.now()): Promise<Map<string, FoundAnswerPath>> {
  const found = new Map<string, FoundAnswerPath>();
  const spellings = [...new Set(written)].slice(0, MAX_PATHS);
  const window = windowDeviceId(rest?.navigator?.devices);
  const bridge = place.device === window ? hostBridge() : null;
  const outside: { written: string; lookups: string[] }[] = [];
  await Promise.all(spellings.map(async (spelling) => {
    // A `~/` path names the home of the machine that reads it; only this computer's host can say which file that is.
    const lookups = spelling.startsWith("~/") ? [spelling] : pathLookups(spelling, place.cwd, null);
    const relative = !spelling.startsWith("~/") && !absolutePathRoot(spelling);
    const tries = [
      ...lookups.map((path) => ({ device: place.device, path })),
      ...(relative ? (place.folders ?? []).map((folder) => ({ device: folder.device, path: underFolder(folder.cwd, spelling) })) : []),
    ];
    for (const { device, path } of tries) {
      if (!absolutePathRoot(path)) continue;
      const root = lexicalOwner(rest, device, normalize(path));
      if (root && await projectFileExists(path, device, root, here, now)) {
        found.set(spelling, { kind: "project", path, device, root });
        return;
      }
    }
    if (bridge) outside.push({ written: spelling, lookups });
  }));
  if (!bridge || outside.length === 0) return found;
  const answers = await probePaths(outside.flatMap((one) => one.lookups), (paths) => bridge.probePaths(paths));
  for (const one of outside) {
    const hit = one.lookups.map((path) => answers.get(path)).find((answer) => answer);
    if (!hit) continue;
    // The host reads the physical path: one a symlink leads into a project is that project's file.
    const owner = await terminalPathOwner(hit);
    if (owner === undefined) continue;
    if (owner === null) found.set(one.written, { kind: "outside", path: hit.real, folder: hit.kind === "directory" });
    else if (hit.kind === "file") found.set(one.written, { kind: "project", path: owner.path, device: owner.deviceId, root: owner.checkout.path });
  }
  return found;
}
