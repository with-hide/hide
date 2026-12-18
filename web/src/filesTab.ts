// What the bot room's 파일 tab reads of the core's record of Views (mission-168, Doop frames 3 and 22; design.md, 파일
// tab and Settled 5): the files and pages the bot's threads opened (`스레드가 만든 것`), the `#n` of the thread that
// opened a file of a project's tree, who opened the file a view shows and when, and a file's path from its project.
// Paths are compared as the wire spells them, `/` between names on every system; a Windows path's drive letter and
// names in either case, and a backslash read as `/` (docs/ARCHITECTURE.md, The platform layer).

import { startedBy } from "./deskBots";
import { oneRowPerShown } from "./deskThreads";
import type { DeskGlanceFile } from "./snapshot";

/** A file or page one of the bot's threads opened, with the number of that thread. */
export type MadeFile = DeskGlanceFile & { thread: number };

/** Whether `path` is a Windows path: a drive letter, or a share's `//`, in either slash. */
function windowsPath(path: string): boolean {
  return /^[A-Za-z]:[\\/]/u.test(path) || /^[\\/]{2}/u.test(path);
}

/** `path` as two spellings of one file compare: `/` between names, and on Windows in one case. */
export function wireKey(path: string): string {
  if (!windowsPath(path)) return path;
  return path.replaceAll("\\", "/").toLowerCase();
}

/**
 * What bot `bot`'s threads opened, each file once (`oneRowPerShown`), the newest first as the core lists them: a View
 * of a thread of the bot, not of its lasting conversation (`conversation`), whose opens stand in 파일 already.
 */
export function madeFiles(files: readonly DeskGlanceFile[], bot: string, conversation: number | null): MadeFile[] {
  const made = files.filter((file): file is MadeFile => startedBy(file) === bot && file.thread != null && file.thread !== conversation);
  return oneRowPerShown(made);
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
