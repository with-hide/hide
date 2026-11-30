/**
 * Keys typed while the page's socket is not open are not queued: the daemon may be another run when it
 * opens again, and a key replayed into a pane after a gap is worse than one asked for again. The first
 * key or paste dropped raises the input-lost notice, once until the socket opens again, so the operator
 * learns their typing went nowhere (with-hide/hide#2710); the rest are noted to the page's log.
 */
export function offlineKeys(tell: () => void) {
  let told = false;
  return {
    /** A frame of `kind` that did not leave. */
    dropped(kind: string) {
      if (kind !== "key" || told) return;
      told = true;
      tell();
    },
    /** The socket opened: the next dropped key is told again. */
    opened() {
      told = false;
    },
  };
}
