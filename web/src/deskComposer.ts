// What Desk's composer does with the words the operator writes (PRD Desk 1차
// B7, B18, B48, B49): where an `@` word is, which sessions the `@` menu shows
// and how they fold, what picking writes, how a chip moves and goes, and what
// a send carries. The screen draws; these decide.
//
// The draft's text holds a picked mention as its own token,
// `@session(<pane> <name>)` or `@project(<path> <name>)`, which the box draws
// as one chip (D-85); the send carries the text as it is.

import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { MAX_BATCH_BYTES, MAX_FILE_BYTES, MAX_FILES, safeName, type AttachmentInput } from "./attachments";
import { markedMention, type AcpContentBlock, type DeskMention } from "./desk";
import type { DeskCommand, DeskMentions } from "./snapshot";
import { boxStart, isStartBox, type DeskDraft, type DraftMention } from "./deskBoxes";

export type MentionSession = DeskMentions["sessions"][number];
export type MentionProject = DeskMentions["projects"][number];
export type MentionThread = NonNullable<DeskMentions["threads"]>[number];
/** A file of the session's project the `@` menu of a session's box lists: its path in the checkout. */
export type MentionFile = { relative_path: string };

/** The `@` word the caret ends: where its `@` is and what follows it; none unless the caret is right after one that starts a word. */
export function mentionAt(text: string, caret: number): { start: number; query: string } | null {
  const match = /(^|\s)@([^\s@]*)$/.exec(text.slice(0, caret));
  if (!match) return null;
  const query = match[2]!;
  return { start: caret - query.length - 1, query };
}

/** The `/` word the draft starts with while the caret is in it: what follows `/`; none once the caret leaves that first word, or when the draft does not start with `/`. */
export function commandAt(text: string, caret: number): { query: string } | null {
  const match = /^\/(\S*)$/.exec(text.slice(0, caret));
  return match ? { query: match[1]! } : null;
}

/**
 * The `/` menu's rows for what follows `/`: the agent's commands whose name
 * holds it, case aside, those that start with it first, each group in the
 * agent's order. A name is matched without the `/` it is typed with.
 */
export function commandRows(commands: readonly DeskCommand[], query: string): DeskCommand[] {
  const needle = query.toLocaleLowerCase();
  const bare = (command: DeskCommand) => command.name.replace(/^\//, "").toLocaleLowerCase();
  const hits = commands.filter((command) => bare(command).includes(needle));
  return [...hits.filter((command) => bare(command).startsWith(needle)), ...hits.filter((command) => !bare(command).startsWith(needle))];
}

/** The draft once a command is picked for its `/` word: the word becomes the command as typed and one space, and the caret goes after the space. */
export function pickCommand(draft: DeskDraft, at: { query: string }, command: DeskCommand): { draft: DeskDraft; caret: number } {
  const after = draft.text.slice(1 + at.query.length);
  const word = `${command.name}${/^\s/.test(after) ? "" : " "}`;
  return { draft: { ...draft, text: word + after }, caret: command.name.length + 1 };
}

/**
 * One session row of the `@` menu (D-84): how deep it is drawn, how many
 * children fold under it and whether they show, and, in the `하위 세션`
 * group a search makes, the parent it belongs to.
 */
export type MentionRow = { session: MentionSession; depth: number; children: number; open: boolean; crumb: string | null };

/** The `@` menu for what follows `@`: the session rows, the `하위 세션` group a search makes, Hide Bot's threads and the projects. */
export type MentionTree = { rows: MentionRow[]; found: MentionRow[]; threads: MentionThread[]; projects: MentionProject[] };

/**
 * The `@` menu's sessions as a tree (D-84, B48): parents only, each child
 * folded under its parent until opened, a parent opened from the start while
 * a session under it asks the operator (`folds` holds the operator's own
 * openings and closings, by pane). What follows `@` filters by name, case
 * aside: the parents that hold it first, then a `하위 세션` group of the
 * children that hold it, each with its parent's name, leaving out one an
 * opened parent already shows.
 */
export function mentionTree(section: DeskMentions, query: string, folds: Readonly<Record<string, boolean>>): MentionTree {
  const byId = new Map(section.sessions.map((session) => [session.id, session]));
  const kids = new Map<string, MentionSession[]>();
  for (const session of section.sessions) {
    if (session.parent === null) continue;
    const list = kids.get(session.parent) ?? [];
    list.push(session);
    kids.set(session.parent, list);
  }
  const asking = new Map<string, boolean>();
  const asks = (id: string): boolean => {
    const known = asking.get(id);
    if (known !== undefined) return known;
    asking.set(id, false);
    const answer = (kids.get(id) ?? []).some((child) => child.mark === "turn" || asks(child.id));
    asking.set(id, answer);
    return answer;
  };
  const rows: MentionRow[] = [];
  const walk = (session: MentionSession, depth: number) => {
    const children = kids.get(session.id) ?? [];
    const open = children.length > 0 && (folds[session.id] ?? asks(session.id));
    rows.push({ session, depth, children: children.length, open, crumb: null });
    if (open) for (const child of children) walk(child, depth + 1);
  };
  const needle = query.toLocaleLowerCase();
  const hit = (name: string) => name.toLocaleLowerCase().includes(needle);
  const roots = section.sessions.filter((session) => session.parent === null);
  for (const root of needle ? roots.filter((one) => hit(one.name)) : roots) walk(root, 0);
  const shown = new Set(rows.map((row) => row.session.id));
  const found = needle
    ? section.sessions
      .filter((session) => session.parent !== null && !shown.has(session.id) && hit(session.name))
      .map((session) => ({ session, depth: 0, children: 0, open: false, crumb: byId.get(session.parent!)?.name ?? null }))
    : [];
  // A thread is found by its title, its first post or its number, `12` and `#12` alike (PRD hide-bot-threads D-14, B19;
  // bot-thread-analysis B4: a word only the post has still finds a thread Hide AI named).
  const number = needle.replace(/^#/u, "");
  const threads = (section.threads ?? []).filter((thread) => hit(thread.title) || hit(thread.text ?? "") || (number !== "" && String(thread.number).startsWith(number)));
  return { rows, found, threads, projects: section.projects.filter((project) => hit(project.name)) };
}

/** How many rows each group of an `@` list shows while nothing follows `@`, so every group stands in one look (operator 2026-12-21). */
export const MENTION_GROUP_CAP = 3;

/** What an `@` group's title says at its right: how many it holds behind `n개 모두 보기`, `접기` once it is open, nothing when it shows whole. */
export type MentionMore = number | "open";

/**
 * The rows an `@` group shows: its first three until `모두 보기` opened it, every one while a search is on (`whole`).
 * Only what `counts` is counted and cut, so a session's opened children come along with it.
 */
export function mentionGroup<T>(rows: readonly T[], { whole, open, counts = () => true }: { whole: boolean; open: boolean; counts?: (row: T) => boolean }): { rows: readonly T[]; more: MentionMore } {
  const counted = rows.flatMap((row, at) => (counts(row) ? [at] : []));
  if (whole || counted.length <= MENTION_GROUP_CAP) return { rows, more: 0 };
  return open ? { rows, more: "open" } : { rows: rows.slice(0, counted[MENTION_GROUP_CAP]), more: counted.length };
}

/** A title as a chip carries it in `@thread(<n> <title>)`: no brackets and no line breaks, so the token stays whole (D-14, B20). */
export function chipTitle(title: string): string {
  return title.replace(/[()[\]{}]/gu, "").replace(/\s+/gu, " ").trim();
}

/** A mention picked into the box, where its token stands in the text. */
export type DraftChip = { start: number; end: number; mention: DraftMention };

/** The picks the core reads in the words: every one but a bot's, whose `@<name>` is plain words to it. */
export function wireMentions(mentions: readonly DraftMention[]): DeskMention[] {
  return mentions.filter((mention): mention is DeskMention => mention.kind !== "bot");
}

/** How a box's words hold a pick: a bot as `@<name>` (PRD bot-to-bot-talk 3), anything else as its token (`markedMention`). */
export function draftToken(mention: DraftMention): string {
  return mention.kind === "bot" ? `@${mention.name}` : markedMention(mention);
}

/** Where each picked mention stands in the draft as its token, the longest token first so a name inside a longer one is not taken for it. */
export function draftChips(draft: DeskDraft): DraftChip[] {
  const tokens = draft.mentions.map((mention) => ({ mention, token: draftToken(mention) })).sort((a, b) => b.token.length - a.token.length);
  const chips: DraftChip[] = [];
  for (let at = draft.text.indexOf("@"); at >= 0; at = draft.text.indexOf("@", at + 1)) {
    const hit = tokens.find((one) => draft.text.startsWith(one.token, at));
    if (!hit) continue;
    chips.push({ start: at, end: at + hit.token.length, mention: hit.mention });
    at += hit.token.length - 1;
  }
  return chips;
}

/** The draft once a mention is picked for the `@` word: the word becomes the mention's token and one space, the caret goes after the space, and the mention is kept once. */
export function pickMention(draft: DeskDraft, at: { start: number; query: string }, mention: DraftMention): { draft: DeskDraft; caret: number } {
  const after = draft.text.slice(at.start + 1 + at.query.length);
  const token = draftToken(mention);
  const word = `${token}${/^\s/.test(after) ? "" : " "}`;
  const text = draft.text.slice(0, at.start) + word + after;
  const known = draft.mentions.some((one) => one.kind === mention.kind && one.id === mention.id);
  return { draft: { text, mentions: known ? draft.mentions : [...draft.mentions, mention] }, caret: at.start + token.length + 1 };
}

/**
 * A session's box holds plain words, as its agent reads them in its terminal
 * (mission-106): a picked `@` word becomes `words` and one space, and the
 * caret goes after the space. A file is written `@<path>`, as every agent
 * Hide starts reads a file named in a prompt; a session as its reference
 * (`agentReference.ts`), which the agent hands to `hide pane read`.
 */
export function pickWords(text: string, at: { start: number; query: string }, words: string): { text: string; caret: number } {
  const after = text.slice(at.start + 1 + at.query.length);
  const word = `${words}${/^\s/.test(after) ? "" : " "}`;
  return { text: text.slice(0, at.start) + word + after, caret: at.start + words.length + 1 };
}

/** How a session's box writes a picked file: `@` and its path in the checkout, quoted when it holds a space. */
export function fileWords(file: MentionFile): string {
  return /\s/.test(file.relative_path) ? `@"${file.relative_path}"` : `@${file.relative_path}`;
}

/** The draft with `start`..`end` replaced by `words`, and the caret after them. */
export function replaceRange(draft: DeskDraft, start: number, end: number, words: string): { draft: DeskDraft; caret: number } {
  return { draft: { ...draft, text: draft.text.slice(0, start) + words + draft.text.slice(end) }, caret: start + words.length };
}

/** ⌫ right after a chip, or ⌦ right before one, takes the whole chip out (B49), and ⌫ one space past a chip takes the space the pick put after it too, so one press removes what one pick added; none when the caret is beside no chip on that side. */
export function chipDelete(draft: DeskDraft, caret: number, forward: boolean): { draft: DeskDraft; caret: number } | null {
  const chips = draftChips(draft);
  const chip = chips.find((one) => (forward ? one.start === caret : one.end === caret || (one.end + 1 === caret && draft.text[one.end] === " ")));
  return chip ? replaceRange(draft, chip.start, !forward && chip.end < caret ? chip.end + 1 : chip.end, "") : null;
}

/** ← right after a chip, or → right before one, steps over it whole (D-85); none when the caret is beside no chip on that side. */
export function chipStep(draft: DeskDraft, caret: number, forward: boolean): number | null {
  const chip = draftChips(draft).find((one) => (forward ? one.start === caret : one.end === caret));
  return chip ? (forward ? chip.end : chip.start) : null;
}

/**
 * What a send carries (B49): the words as written, each chip as its token, and the mentions whose chips are still there,
 * in the order they stand; one the operator deleted is not sent. A bot's chip goes as its id in `to` (PRD
 * bot-to-bot-talk 3), its `@<name>` staying in the words only to be read.
 */
export function outgoing(draft: DeskDraft): { text: string; mentions: DeskMention[]; to: string[] } {
  const text = draft.text.trim();
  const mentions: DeskMention[] = [];
  const to: string[] = [];
  for (const chip of draftChips({ ...draft, text })) {
    const mention = chip.mention;
    if (mention.kind === "bot") {
      if (!to.includes(mention.id)) to.push(mention.id);
    } else if (!mentions.some((one) => one.kind === mention.kind && one.id === mention.id)) mentions.push(mention);
  }
  return { text, mentions, to };
}

// Attachments (PRD desk-2-ui D-27, B41, B42): what a composer's tray holds,
// for Desk's composer and a session's alike. A dropped, pasted or picked file
// joins the tray at once; one past the per-file cap stays in it red and is
// never read, and the rest are read in with their progress, then sent with
// the words. The tray is the screen's own until a send carries it.

/** A file in a composer's tray. */
export type TrayFile = {
  id: string;
  name: string;
  size: number;
  /** An image's thumbnail (an object URL the tray owns), else null. */
  preview: string | null;
  /**
   * `reading` while its bytes come in; `too_large` past a file's cap and `over_batch` past a message's (count or bytes), neither ever read;
   * `kept_full` past what the boxes kept together may hold while nothing kept can be let go (`TRAY_BYTES_KEPT`); `unreadable` when the
   * system would not give its bytes. None of the last four is sent.
   */
  state: "reading" | "ready" | "too_large" | "over_batch" | "kept_full" | "unreadable";
  /** Bytes read in so far. */
  read: number;
};

/**
 * Files as the tray first takes them, after the ones it holds: each one's
 * state from sizes alone, before a byte is read (B42). A file past 20 MB is
 * `too_large`; one that would take the message past `MAX_FILES` files or
 * `MAX_BATCH_BYTES` is `over_batch`, so a drop of fifty photos reads none
 * of the ones a send could not carry.
 */
export function trayEntries(held: readonly TrayFile[], picked: readonly { id: string; name: string; size: number }[]): TrayFile[] {
  const sent = held.filter((file) => file.state === "reading" || file.state === "ready");
  let files = sent.length;
  let bytes = sent.reduce((total, file) => total + file.size, 0);
  return picked.map(({ id, name, size }) => {
    const state = size > MAX_FILE_BYTES ? "too_large" : files + 1 > MAX_FILES || bytes + size > MAX_BATCH_BYTES ? "over_batch" : "reading";
    if (state === "reading") {
      files += 1;
      bytes += size;
    }
    return { id, name, size, preview: null, state, read: 0 };
  });
}

/**
 * The files a send carries, in tray order, or null while the tray holds the
 * send: a file still being read, or one past the cap or unreadable, which is
 * never sent and holds the rest until the operator takes it out (B42).
 */
export function traySendable(files: readonly TrayFile[]): TrayFile[] | null {
  return files.every((file) => file.state === "ready") ? [...files] : null;
}

/** Whether a drag carries files from the system, not text or one of Hide's own rows. */
export function dragHasFiles(types: readonly string[]): boolean {
  return types.includes("Files");
}

export type ComposerTray = {
  files: readonly TrayFile[];
  add: (files: readonly File[]) => void;
  remove: (id: string) => void;
  /** The files' names and bytes, each picture also as an image the sent bubble can draw, or null while the tray holds the send (`traySendable`). */
  outgoing: () => (AttachmentInput & { id: string; type: string; image: Blob | null })[] | null;
  clear: () => void;
};

type TrayBytes = Map<string, { bytes: Uint8Array; type: string }>;
/** A kept tray's files and read bytes, by its key, with the device its pane is on (null for this machine's, or not known yet). */
type KeptTray = { files: TrayFile[]; bytes: TrayBytes; device: string | null };

/**
 * The trays of the boxes that outlive their panel, by key: each Hide Bot box (`deskBoxes.ts`) and each session's box
 * beside Desk (`sessionTrayKey`). A file attached in one stays there while the operator looks at another tab, thread or
 * session, or goes to a terminal, and comes back. They hold at most `TRAY_BYTES_KEPT` of files together, the one left
 * longest ago let go first with its files' thumbnails; a box on screen and a new thread whose dashed line stands under
 * its message are never let go.
 */
const TRAY_BYTES_KEPT = 8 * MAX_BATCH_BYTES;
const keptTrays = new Map<string, KeptTray>();
/** Mounted boxes, told when any kept tray changes (their own edit, a send's answer, a pane that left). */
const keptWatchers = new Set<() => void>();
const subscribeKept = (watch: () => void) => {
  keptWatchers.add(watch);
  return () => void keptWatchers.delete(watch);
};
const keptChanged = () => keptWatchers.forEach((watch) => watch());
const NO_FILES: TrayFile[] = [];

/**
 * The tray key of a session's box beside Desk: its pane, which is unique across devices as the pane's words are
 * (`sessionDrafts.ts`); the device is the tray's own note, so a pane whose device is not resolved for a moment (it
 * reconnects) keeps one tray.
 */
export const sessionTrayKey = (pane: string) => `${SESSION_TRAYS}${pane}`;
const SESSION_TRAYS = "session:";

/** The pane a session tray's key names, none for any other tray. */
export const sessionTrayPane = (key: string) => (key.startsWith(SESSION_TRAYS) ? key.slice(SESSION_TRAYS.length) : null);

/** Keys of the boxes standing now, by how many: what a box shows is never let go for the cap. */
const shown = new Map<string, number>();

function releaseFile(bytes: TrayBytes | undefined, file: TrayFile) {
  bytes?.delete(file.id);
  if (file.preview) URL.revokeObjectURL(file.preview);
}

/** What a tray's files weigh, those past a cap apart, which are never read in. */
const trayBytes = (tray: KeptTray) => tray.files.reduce((total, file) => total + (file.state === "reading" || file.state === "ready" ? file.size : 0), 0);

function keepTray(key: string, tray: KeptTray) {
  keptTrays.delete(key);
  keptTrays.set(key, tray);
  let held = [...keptTrays.values()].reduce((total, one) => total + trayBytes(one), 0);
  for (const [oldest, gone] of keptTrays) {
    if (held <= TRAY_BYTES_KEPT) break;
    if (shown.has(oldest) || isStartBox(oldest)) continue;
    held -= trayBytes(gone);
    keptTrays.delete(oldest);
    gone.files.forEach((file) => releaseFile(gone.bytes, file));
  }
}

/**
 * How many bytes tray `key` may still take: what the kept trays hold together may reach, less what none of them can let go
 * (a box shown, a new thread whose dashed line stands, and this one); infinite for a tray that is not kept.
 */
function keptRoom(key: string | null): number {
  if (key === null) return Infinity;
  let held = 0;
  for (const [one, tray] of keptTrays) if (one === key || shown.has(one) || isStartBox(one)) held += trayBytes(tray);
  return TRAY_BYTES_KEPT - held;
}

/** A send reads the live tray after its answer, even if its composer has since unmounted. */
export function trayFiles(key: string): readonly TrayFile[] {
  return keptTrays.get(key)?.files ?? NO_FILES;
}

/** A send was taken: its files leave the tray `key`, a box that shows it included. */
export function dropTrayFiles(key: string, ids: readonly string[]): void {
  const tray = keptTrays.get(key);
  const gone = tray?.files.filter((file) => ids.includes(file.id));
  if (!tray || !gone?.length) return;
  gone.forEach((file) => releaseFile(tray.bytes, file));
  const files = tray.files.filter((file) => !ids.includes(file.id));
  if (files.length > 0) keptTrays.set(key, { ...tray, files });
  else keptTrays.delete(key);
  keptChanged();
}

/**
 * The messages of conversation `conversation` whose new thread's box holds files, as one string of their items, so a
 * file picked or taken out redraws a conversation only when a dashed line comes or goes.
 */
export function useTrayStarts(conversation: number | null): string {
  return useSyncExternalStore(subscribeKept, () => [...keptTrays.keys()].flatMap((key) => {
    const start = boxStart(key);
    return start !== null && start.conversation === conversation ? [start.item] : [];
  }).sort((a, b) => a - b).join(" "));
}

/** The names of the files box `key` holds, for its folded line and a new thread's dashed one. */
export function useTrayNames(key: string): string {
  return useSyncExternalStore(subscribeKept, () => (keptTrays.get(key)?.files ?? NO_FILES).map((file) => file.name).join("\n"));
}

/** The files of box `from` become box `to`'s: a new thread's, once its first send made the thread, whatever was picked since. */
export function moveTray(from: string, to: string): void {
  const tray = keptTrays.get(from);
  if (!tray) return;
  keptTrays.delete(from);
  const there = keptTrays.get(to);
  keptTrays.set(to, there ? { ...there, files: [...there.files, ...tray.files], bytes: new Map([...there.bytes, ...tray.bytes]) } : tray);
  keptChanged();
}

/** The trays `gone` names let go, with their files' thumbnails; it is given each tray's key and device. */
export function letGoTrays(gone: (key: string, device: string | null) => boolean): void {
  let any = false;
  for (const [key, tray] of keptTrays) {
    if (!gone(key, tray.device)) continue;
    keptTrays.delete(key);
    tray.files.forEach((file) => releaseFile(tray.bytes, file));
    any = true;
  }
  if (any) keptChanged();
}

/**
 * A composer's tray. Each image gets a thumbnail URL the tray owns and lets
 * go when the file leaves; each file under the cap is read in once, in
 * chunks, so its tile shows the progress; a file removed while it reads is
 * read no further. With `keep`, the tray outlives the box that shows it,
 * under that key (`keptTrays`), and a file still reading when the box goes
 * finishes into it.
 */
export function useComposerTray(keep: string | null = null, device: string | null = null): ComposerTray {
  // A kept tray is read from `keptTrays`, so what leaves it without this box (a send's answer, a pane that left) leaves the box too.
  const stored = useSyncExternalStore(subscribeKept, () => (keep === null ? NO_FILES : (keptTrays.get(keep)?.files ?? NO_FILES)));
  const [own, setOwn] = useState<TrayFile[]>(NO_FILES);
  const files = keep === null ? own : stored;
  // An unkept tray's files and bytes are this box's; a kept one's are `keptTrays`', which every change goes through.
  const ownBytes = useRef<TrayBytes>(new Map());
  const ownNow = useRef(own);
  ownNow.current = own;
  const bytesOf = () => (keep === null ? ownBytes.current : keptTrays.get(keep)?.bytes);
  // The files now, which a drop before the next render and a read that outlives the box both ask.
  const current = () => (keep === null ? ownNow.current : (keptTrays.get(keep)?.files ?? NO_FILES));
  const setFiles = (change: (current: TrayFile[]) => TrayFile[]) => {
    const next = change(current());
    if (keep === null) {
      ownNow.current = next;
      setOwn(next);
      return;
    }
    // An emptied tray is let go, so it never pushes out one that still holds files.
    const tray = keptTrays.get(keep);
    if (next.length > 0) keepTray(keep, { files: next, bytes: tray?.bytes ?? new Map(), device: device ?? tray?.device ?? null });
    else keptTrays.delete(keep);
    keptChanged();
  };
  const release = (file: TrayFile) => releaseFile(bytesOf(), file);
  useEffect(() => {
    if (keep === null) return;
    shown.set(keep, (shown.get(keep) ?? 0) + 1);
    return () => void (shown.get(keep) === 1 ? shown.delete(keep) : shown.set(keep, shown.get(keep)! - 1));
  }, [keep]);
  // A device the pane's machine is resolved to later replaces the note, never a known one with none.
  useEffect(() => {
    const tray = keep === null ? undefined : keptTrays.get(keep);
    if (tray && device !== null && tray.device !== device) tray.device = device;
  }, [keep, device]);
  useEffect(() => () => {
    // An unkept tray goes with its box, and a read of it stops.
    if (keep === null) {
      ownNow.current.forEach((file) => releaseFile(ownBytes.current, file));
      ownNow.current = NO_FILES;
    }
  }, []);
  const read = async (id: string, file: File) => {
    // A new thread can take its tray, even one still reading, into a reply box with files of its own.
    let owner = keep;
    const present = () => {
      if (owner === null) return current().some((one) => one.id === id);
      if (trayFiles(owner).some((one) => one.id === id)) return true;
      if (!isStartBox(owner)) return false;
      for (const [key, tray] of keptTrays) {
        if (tray.files.some((one) => one.id === id)) {
          owner = key;
          return true;
        }
      }
      return false;
    };
    const update = (change: Partial<TrayFile>) => {
      const changed = (list: TrayFile[]) => list.map((one) => one.id === id ? { ...one, ...change } : one);
      if (owner === null) return setFiles(changed);
      const tray = keptTrays.get(owner)!;
      tray.files = changed(tray.files);
      keptChanged();
    };
    const parts: Uint8Array[] = [];
    let total = 0;
    try {
      const reader = file.stream().getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        if (!present()) {
          await reader.cancel();
          return;
        }
        parts.push(value);
        total += value.byteLength;
        update({ read: total });
      }
    } catch {
      // It stays, red, holding the send until the operator takes it out, so no file goes missing from a message unseen.
      if (present()) update({ state: "unreadable" });
      return;
    }
    if (!present()) return;
    const whole = new Uint8Array(total);
    let at = 0;
    for (const part of parts) {
      whole.set(part, at);
      at += part.byteLength;
    }
    (owner === null ? ownBytes.current : keptTrays.get(owner)!.bytes).set(id, { bytes: whole, type: file.type });
    update({ state: "ready", read: total });
  };
  return {
    files,
    add: (picked) => {
      // Past what the kept boxes may hold with nothing left to let go, a file is refused with its reason, never kept unbounded.
      let room = keptRoom(keep);
      const decided = trayEntries(current(), picked.map((file) => ({ id: crypto.randomUUID(), name: file.name, size: file.size }))).map((entry): TrayFile => {
        if (entry.state !== "reading") return entry;
        if (entry.size > room) return { ...entry, state: "kept_full" };
        room -= entry.size;
        return entry;
      });
      const entries = decided.map((entry, index) => {
        const file = picked[index]!;
        return { file, entry: entry.state === "reading" && file.type.startsWith("image/") ? { ...entry, preview: URL.createObjectURL(file) } : entry };
      });
      // A second drop before the next render counts the first: `setFiles` moves `live` at once.
      setFiles((current) => [...current, ...entries.map(({ entry }) => entry)]);
      for (const { file, entry } of entries) if (entry.state === "reading") void read(entry.id, file);
    },
    remove: (id) => setFiles((current) => current.filter((file) => file.id !== id || (release(file), false))),
    outgoing: () => {
      const ready = traySendable(current());
      if (!ready) return null;
      return ready.map((file) => {
        const read = bytesOf()!.get(file.id)!;
        return { id: file.id, name: safeName(file.name), bytes: read.bytes, type: read.type, image: file.preview ? new Blob([read.bytes as BlobPart], { type: read.type }) : null };
      });
    },
    clear: () => {
      current().forEach(release);
      setFiles(() => []);
    },
  };
}

/**
 * The files this window sent, by the stage each was sent under: the name the
 * operator's file had and, for a picture, a thumbnail, so a sent bubble draws
 * them while the page lives (B41). A file a device staged under a name Hide
 * made (`hide-<request>-<index>.<ext>`, `hide-host`'s staging) is found by the
 * same stage. A bubble whose stage is not here, after a reload or for a file
 * sent from another window, draws the name its path has, and a picture read
 * back by the name Hide gave it (`useSentPictures`). Each URL is the
 * registry's own, and the oldest go past `SENT_KEPT`.
 */
const SENT_KEPT = 32;
const sentFiles = new Map<string, { name: string; preview: string | null }>();

export function keepSent(stage: string, name: string, image: Blob | string | null): void {
  // A picture already at an address (a scene's own) is kept as it is; letting it go later revokes nothing.
  sentFiles.set(stage, { name, preview: typeof image === "string" ? image : image ? URL.createObjectURL(image) : null });
  while (sentFiles.size > SENT_KEPT) {
    const [oldest, kept] = sentFiles.entries().next().value!;
    if (kept.preview) URL.revokeObjectURL(kept.preview);
    sentFiles.delete(oldest);
  }
}

/**
 * A sent file named by its staged path or its stage: the name the operator's file had, this window's thumbnail of it
 * when it kept one, and the name Hide gave the file when its path has one, by which a picture is read back
 * (`useSentPictures`).
 */
export type SentAttachment = { name: string; size: number | null; preview: string | null; stored: string | null; /** What a picture only the session's record holds, such as one pasted into the agent's own input, is read back by (`recordPicture`); a phone's alone, which is sent no bytes with the message. */ record?: string };

const UUID = "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";
/** The staged file name hided makes: `<stage>-<name>`, the stage a UUID and, from a composer, the file's place in its send. */
const STAGED = new RegExp(`^(${UUID}(?:-\\d+)?)-(.+)$`);
/** The name a device's staging makes: `hide-<request>-<index>` and the original's extension. */
const DEVICE_STAGED = new RegExp(`^hide-(${UUID}-\\d+)(?:\\.[^.]*)?$`);

/** A sent file from the last part of its path, with the name and thumbnail this window kept for its stage. */
export function sentAttachment(path: string, size: number | null = null): SentAttachment {
  const base = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
  const staged = STAGED.exec(base);
  const stage = staged?.[1] ?? DEVICE_STAGED.exec(base)?.[1];
  const kept = stage ? sentFiles.get(stage) : undefined;
  return { name: kept?.name ?? staged?.[2] ?? base, size, preview: kept?.preview ?? null, stored: stage ? base : null };
}

/**
 * One path in quotes at the front of `text`, as `typed_path` (`hide-shell/src/quote.rs`) writes it: a Windows path as it is in
 * double quotes, or in single quotes with each quote PowerShell reads doubled; any other with its escapes. A record from before
 * with-hide/hide issue 4376 holds a Windows path with each `\` doubled, which its first ones tell.
 */
const TYPED_PATH = /^(?:"((?:[^"\\]|\\.)*)"|'((?:[A-Za-z]:|\/\/|\\\\)(?:[^'\u2018-\u201B]|(['\u2018-\u201B])\3)*)')(?: |$)/;

function typedPath(double: string | undefined, single: string | undefined): string {
  if (double === undefined) return single!.replace(/(['\u2018-\u201B])\1/g, "$1");
  return /^(?:[A-Za-z]:\\|\\\\)(?!\\)/.test(double) ? double : double.replace(/\\(.)/g, "$1");
}

/**
 * The files an operator's message attached, read from the front of its words: each a path in quotes, as the computer types an
 * attached file, then the words, with each file's path as written. A message that does not start with one is all words.
 */
export function attachedOf(text: string): { paths: string[]; words: string } {
  const paths: string[] = [];
  let rest = text;
  for (;;) {
    const match = TYPED_PATH.exec(rest);
    if (!match) break;
    const path = typedPath(match[1], match[2]);
    if (!/^(?:\/|\\\\|[A-Za-z]:[\\/])/.test(path)) break;
    paths.push(path);
    rest = rest.slice(match[0].length);
  }
  return { paths, words: paths.length > 0 ? rest : text };
}

/** An operator's words in a session's record and the files a composer put before them as quoted paths (`attachedOf`). */
export function sentWords(text: string): { files: SentAttachment[]; words: string } {
  const { paths, words } = attachedOf(text);
  return { files: paths.map((path) => sentAttachment(path)), words };
}

/**
 * The files an operator's line sent: the quoted paths a composer typed before its words, then each file the record names by its
 * path with no picture in it (what a phone is sent of a picture its agent recorded beside the words, as Codex does); where it
 * names none, one `photo` for each picture the record holds that this page was not sent the bytes of (a phone is sent a
 * picture's type and, from a computer that reads it back, its name in the record), a picture the record left out for its size
 * drawing nothing.
 */
export function lineFiles(line: { text: string; images: readonly AcpContentBlock[] }, photo: string): { files: SentAttachment[]; words: string } {
  const typed = sentWords(line.text);
  const named = line.images.flatMap((block) => (block.type === "image" && !block.data && block.uri ? [sentAttachment(block.uri)] : []));
  const files = [...typed.files, ...named];
  // A picture the record left out for its size is no one's to draw, here or anywhere (`_meta.hide.truncated`).
  const unsent = files.length > 0 ? [] : line.images.flatMap((block) => (block.type === "image" && !block.data && !block.uri && !block._meta?.hide?.truncated ? [{ name: photo, size: null, preview: null, stored: null, ...(block._meta?.hide?.picture ? { record: block._meta.hide.picture } : {}) }] : []));
  return { files: [...files, ...unsent], words: typed.words };
}
