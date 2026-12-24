// The kept picture of a node's page (`LinkedView.still`): read by its name
// over the shell's socket, held while a part draws it, and the names whose
// picture could not be read. A View whose picture cannot be read is drawn as
// its name row, so a failed read leaves no broken box (design principle 9),
// the same in the node panel and on the map's hover.

import { createContext, useContext, useEffect, useState } from "react";
import { create } from "zustand";
import { BytesUnsent, requestStillBytes } from "./fileBytes";
import { useShellStore } from "./store";

/**
 * Reads a kept picture by its name. It rejects with `BytesUnsent` when no
 * socket carried the read (not connected, the socket closed), which a later
 * connection reads again; any other rejection is a refusal of the name (not
 * kept, malformed), which marks it failed.
 */
export type StillReader = (still: string) => Promise<Blob>;

/** The shell's own reader: the `file_bytes` read with `still` on the shell's socket (`requestStillBytes`), a JPEG. */
export const shellStills: StillReader = (still) => requestStillBytes(still).then((bytes) => new Blob([bytes as BlobPart], { type: "image/jpeg" }));

/**
 * How the parts below read a picture: `read` reads one by its name, and
 * `useLive` (a hook) says whether the link that carries the read is up, so a
 * read waits for it and a read it never carried is read again once it is.
 * The phone hands in its own reader and its link's liveness.
 */
export type StillSource = { read: StillReader; useLive: () => boolean };

/** Whether the shell's socket is live. */
function useShellLive(): boolean {
  return useShellStore((state) => state.connection === "live");
}

/** The shell's own source: its socket's reader and liveness. */
export const shellStillSource: StillSource = { read: shellStills, useLive: useShellLive };

export const StillReaderContext = createContext<StillSource>(shellStillSource);

/** The most failed names kept: a name is a picture's content, so a newer picture comes under a new name and the oldest failures drop first. */
export const FAILED_STILLS_CAP = 256;

type FailedStills = { failed: ReadonlySet<string> };

export const useFailedStills = create<FailedStills>(() => ({ failed: new Set() }));

/** A picture could not be read: every part drawing it falls back to its View's name row. */
export function markStillFailed(still: string): void {
  useFailedStills.setState((current) => {
    if (current.failed.has(still)) return current;
    const failed = new Set(current.failed);
    failed.add(still);
    for (const oldest of failed) {
      if (failed.size <= FAILED_STILLS_CAP) break;
      failed.delete(oldest);
    }
    return { failed };
  });
}

/** Whether a View's picture can still be drawn: it names one and that one has not failed. */
export function useStillDrawable(): (still: string | undefined) => boolean {
  const failed = useFailedStills((state) => state.failed);
  return (still) => still !== undefined && !failed.has(still);
}

/** One picture while any part draws it: read once, handed to each, let go when the last one goes. */
type Held = { users: number; src: string | null; listeners: Set<(src: string | null) => void>; gone: boolean };
const held = new Map<string, Held>();

function hold(still: string, read: StillReader): Held {
  const known = held.get(still);
  if (known) return known;
  const entry: Held = { users: 0, src: null, listeners: new Set(), gone: false };
  held.set(still, entry);
  read(still).then(
    (blob) => {
      const src = URL.createObjectURL(blob);
      if (entry.gone) return URL.revokeObjectURL(src);
      entry.src = src;
      for (const listener of entry.listeners) listener(src);
    },
    (error: unknown) => {
      // Unsent: the next live connection holds it again and reads it again.
      if (error instanceof BytesUnsent) {
        if (held.get(still) === entry) held.delete(still);
        return;
      }
      markStillFailed(still);
    },
  );
  return entry;
}

/**
 * A kept picture's address while the part that draws it is shown, read once
 * by its name and shared by every part that draws it at the same time; null
 * while it is read and while its link is not live, when nothing can be read.
 * A read the link never carried is read again once it is live; one whose
 * name is refused is marked failed.
 */
export function useStillPicture(still: string): string | null {
  const { read, useLive } = useContext(StillReaderContext);
  const live = useLive();
  const [src, setSrc] = useState<string | null>(() => held.get(still)?.src ?? null);
  useEffect(() => {
    if (!live) {
      setSrc(null);
      return;
    }
    const entry = hold(still, read);
    entry.users += 1;
    entry.listeners.add(setSrc);
    setSrc(entry.src);
    return () => {
      entry.listeners.delete(setSrc);
      entry.users -= 1;
      if (entry.users > 0) return;
      entry.gone = true;
      if (held.get(still) === entry) held.delete(still);
      if (entry.src) URL.revokeObjectURL(entry.src);
    };
  }, [still, read, live]);
  return live ? src : null;
}
