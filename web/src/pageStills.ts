// The kept picture of a node's page (`LinkedView.still`): read by its name
// over the shell's socket, held while a part draws it, and the names whose
// picture could not be read. A View whose picture cannot be read is drawn as
// its name row, so a failed read leaves no broken box (design principle 9),
// the same in the node panel and on the map's hover.

import { createContext, useContext, useEffect, useState } from "react";
import { create } from "zustand";
import { requestStillBytes } from "./fileBytes";
import { useShellStore } from "./store";

/** Reads a kept picture by its name; refuses when it is not kept or cannot be read. */
export type StillReader = (still: string) => Promise<Blob>;

/** The shell's own reader: the JPEG this machine's daemon keeps under the name, over the shell's socket and its token. */
export const shellStills: StillReader = (still) => requestStillBytes(still).then((bytes) => new Blob([bytes as BlobPart], { type: "image/jpeg" }));

/** The reader the parts below read with; the gallery hands its drawn pictures in through it. */
export const StillReaderContext = createContext<StillReader>(shellStills);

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

/** A read the socket could not carry: the picture may still be kept, so it is read again once the shell is connected. */
const UNSENT = new Set(["not_connected", "socket_closed"]);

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
      if (error instanceof Error && UNSENT.has(error.message)) {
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
 * while it is read or the shell is not connected, and read again once it is.
 * One the daemon refuses, or one that cannot be read, is marked failed.
 */
export function useStillPicture(still: string): string | null {
  const read = useContext(StillReaderContext);
  const live = useShellStore((state) => state.connection === "live");
  const [src, setSrc] = useState<string | null>(() => held.get(still)?.src ?? null);
  useEffect(() => {
    if (!live) return;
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
  // Off the socket the picture is let go, so none is drawn from an address already revoked.
  return live ? src : null;
}
