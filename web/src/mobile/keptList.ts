// The last list a computer sent, kept on this phone so the app opens on it (mission-177, docs/ui-behavior/phone-app.md): the frames
// themselves, sealed as a kept View is (`keptStore.ts`), and drawn again by the one reader of frames (`applyFrame`). A frame says the same
// whether it came now or was kept, so a later bundle reads a kept one as it reads an older computer's.

import { keepList, readList, type KeptBy } from "./keptStore";
import type { ServerFrame } from "./protocol";

/** What the first screen draws of a computer: its list, with the marks, own lines, counts and rings on it. In the order a computer sends them. */
const TYPES = ["agents", "missions", "prs", "automations", "bots", "notices", "usage"] as const;
export type KeptFrameType = (typeof TYPES)[number];
export type KeptFrame = Extract<ServerFrame, { type: KeptFrameType }>;

/** A busy computer sends its list anew at every change; the phone writes the newest of each kind at most once in this long. */
const WRITE_MS = 1_000;
/** How long opening a computer waits for its kept list. Storage that does not answer costs this much and no more. */
export const READ_MS = 1_000;

const isKept = (frame: ServerFrame): frame is KeptFrame => (TYPES as readonly string[]).includes(frame.type);

/** The newest frame of each kind not written yet, by computer: at most one of each for each computer this phone keeps. */
const waiting = new Map<string, { by: KeptBy; frames: Map<KeptFrameType, KeptFrame> }>();
let timer: ReturnType<typeof setTimeout> | null = null;

/** A frame came from `by`'s computer: one the first screen draws is kept, soon. */
export function keepFrame(by: KeptBy, frame: ServerFrame): void {
  if (!isKept(frame)) return;
  const held = waiting.get(by.room);
  // A computer paired anew has a credential of its own; what waited under the one before goes with it.
  const one = held?.by.credential === by.credential ? held : { by, frames: new Map<KeptFrameType, KeptFrame>() };
  one.frames.set(frame.type, frame);
  waiting.set(by.room, one);
  timer ??= setTimeout(writeKept, WRITE_MS);
}

/** Writes what waits now: the page is being left, or the wait is over. */
export function writeKept(): void {
  if (timer !== null) clearTimeout(timer);
  timer = null;
  for (const { by, frames } of waiting.values()) void keepList(by, [...frames.values()].map((frame) => ({ type: frame.type, text: JSON.stringify(frame) })));
  waiting.clear();
}

/** The kept list of `by`'s computer, in the order it is drawn; empty with none, or when storage did not answer in time. */
export async function keptFrames(by: KeptBy): Promise<KeptFrame[]> {
  let late: ReturnType<typeof setTimeout> | undefined;
  const texts = await Promise.race([readList(by), new Promise<string[]>((resolve) => { late = setTimeout(() => resolve([]), READ_MS); })]);
  clearTimeout(late);
  const frames = texts.map((text) => JSON.parse(text) as KeptFrame);
  return TYPES.flatMap((type) => frames.find((frame) => frame.type === type) ?? []);
}
