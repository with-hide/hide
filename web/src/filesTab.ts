// What the bot room's 파일 tab reads of the core's record of Views (mission-168, Doop frames 3 and 22; design.md, 파일
// tab and Settled 5): the files and pages the bot opened (`볼 것`, its conversation's and its threads'), the `#n` of the thread that
// opened a file of a project's tree, who opened the file a view shows and when, and a file's path from its project.
// Paths are compared as the wire spells them, `/` between names on every system; a Windows path's drive letter and
// names in either case, and a backslash read as `/` (docs/ARCHITECTURE.md, The platform layer).

import { laneCards } from "./desk";
import { startedBy } from "./deskBots";
import type { DeskGlanceFile, DeskJobsSection } from "./snapshot";
import { wireKey } from "./terminalLinks";

/** A file or page one of the bot's threads opened, with the number of that thread. */
export type MadeFile = DeskGlanceFile & { thread: number };

/** The file or page a View shows, as two spellings of it compare: its machine and its path (`wireKey`), else its address. */
const fileKey = (file: DeskGlanceFile) => `${file.device_id}:${file.path === null ? (file.url ?? `${file.checkout}:${file.id}`) : wireKey(file.path)}`;

/**
 * Each file or page bot `bot` and its sessions opened, once with its newest open, unread while any open of it is,
 * newest first, with the thread that opened it: a View the bot's agent opened names its thread, the bot's lasting
 * conversation's included, and one a thread's session opened names none, its session's card naming the thread
 * (`laneCards`).
 */
function botOpened(files: readonly DeskGlanceFile[], bot: string, jobs: DeskJobsSection | null | undefined): MadeFile[] {
  // A session's card, a mission's worker's and a named one's alike, as the core's record finds the session (`glance.rs`).
  const cards = new Map(laneCards(jobs).flatMap((card) => (card.pane_id ? [[card.pane_id, card] as const] : [])));
  const rows = new Map<string, MadeFile>();
  for (const file of files) {
    if (startedBy(file) !== bot) continue;
    const thread = file.thread ?? (file.pane_id === null ? null : (cards.get(file.pane_id)?.thread ?? null));
    if (thread === null) continue;
    const key = fileKey(file);
    const kept = rows.get(key);
    const newer = kept === undefined || (file.opened_at_unix_ms ?? 0) > (kept.opened_at_unix_ms ?? 0);
    const seen = (kept?.seen ?? true) && file.seen;
    rows.set(key, kept === undefined || newer ? { ...file, thread, seen } : { ...kept, seen });
  }
  return [...rows.values()].sort((a, b) => (b.opened_at_unix_ms ?? 0) - (a.opened_at_unix_ms ?? 0));
}

/**
 * What bot `bot`'s threads opened (`botOpened`), the bot's lasting conversation (`conversation`) left out: what a tree's
 * `#n` and a view head's opener name.
 */
export function madeFiles(files: readonly DeskGlanceFile[], bot: string, conversation: number | null, jobs: DeskJobsSection | null | undefined): MadeFile[] {
  return botOpened(files, bot, jobs).filter((file) => file.thread !== conversation);
}

/** A file or page the 파일 tab's `볼 것` lists: a thread's, with its number, or the bot's lasting conversation's (`thread` null). */
export type RoomLook = DeskGlanceFile & { thread: number | null };

/**
 * The 파일 tab's `볼 것` (operator decision 2026-12-20): everything bot `bot`, its threads and their sessions opened for
 * the operator to look at, the lasting conversation's (`conversation`) included, not looked at first, then newest first.
 */
export function roomLooks(files: readonly DeskGlanceFile[], bot: string, conversation: number | null, jobs: DeskJobsSection | null | undefined): RoomLook[] {
  return botOpened(files, bot, jobs)
    .map((file): RoomLook => (file.thread === conversation ? { ...file, thread: null } : file))
    .sort((a, b) => Number(a.seen) - Number(b.seen) || (b.opened_at_unix_ms ?? 0) - (a.opened_at_unix_ms ?? 0));
}

/** Whether the bot's lasting conversation opened something not looked at yet, which marks the 파일 tab while another stands. */
export function conversationUnseen(looks: readonly RoomLook[]): boolean {
  return looks.some((file) => file.thread === null && !file.seen);
}

/** The `#n` a tree of the checkout at `root` on `device` shows beside a file a thread opened, by its path; null for none. */
export function madeMarks(made: readonly MadeFile[], device: string, root: string): (path: string) => string | null {
  const checkout = wireKey(root);
  const marks = new Map<string, string>();
  for (const file of made) {
    if (file.path === null || file.checkout === null || file.device_id !== device || wireKey(file.checkout) !== checkout) continue;
    const key = wireKey(file.path);
    if (!marks.has(key)) marks.set(key, `#${file.thread}`);
  }
  return (path) => marks.get(wireKey(path)) ?? null;
}

/** Who opened the file at `path` on `device`, of the bot's threads, and when: the newest open the record keeps; null for none. */
export function fileOpener(made: readonly MadeFile[], device: string, path: string): { thread: number; at: number | null } | null {
  const key = wireKey(path);
  let found: MadeFile | null = null;
  for (const file of made) {
    if (file.path === null || file.device_id !== device || wireKey(file.path) !== key) continue;
    if (found === null || (file.opened_at_unix_ms ?? 0) > (found.opened_at_unix_ms ?? 0)) found = file;
  }
  return found === null ? null : { thread: found.thread, at: found.opened_at_unix_ms ?? null };
}

/**
 * A file's path as a bot room's view head reads it (frame 3): its project's name, then its folders and name from the
 * project's folder `root`, `›` between them (`video-studio › 기획 › 구성안.md`); a path outside `root` stays whole.
 */
export function projectCrumbs(project: string, root: string, path: string): string {
  const base = wireKey(root).replace(/\/+$/u, "");
  const wire = path.replaceAll("\\", "/");
  if (!wireKey(path).startsWith(`${base}/`)) return path;
  const names = wire.slice(base.length + 1).split("/").filter(Boolean);
  return [project, ...names].join(" › ");
}

/** The longest ending read as a file's extension: a short run of letters and digits, never words or an address. */
const EXTENSION = /^\.[\p{L}\p{N}]{1,8}$/u;

/**
 * A made file's name cut before its last eight characters and its extension, when it has one, so a line can shorten the
 * middle and keep the end that tells names apart (`CleanShot…at 04.12.png`); counted in characters, so a cut never splits
 * one. A title or an address with no extension keeps its last eight characters.
 */
export function nameParts(name: string): { head: string; tail: string } {
  const chars = [...name];
  const dot = chars.lastIndexOf(".");
  const extension = dot > 0 && EXTENSION.test(chars.slice(dot).join(""));
  const cut = Math.max(0, (extension ? dot : chars.length) - 8);
  return { head: chars.slice(0, cut).join(""), tail: chars.slice(cut).join("") };
}
