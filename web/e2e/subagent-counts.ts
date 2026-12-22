// What the snapshot frames a page receives say about a pane's in-process subagents, for the specs that move
// a pane's counts through an agent's hook (Pi's and omp's extension). The hook reports them
// to the core, so the snapshot is where they are observed; the engine holds none of them.

import type { Page } from "@playwright/test";
import { onRest } from "./rest-frames";

type Counts = { working?: number | null; done?: number | null };

/** The counts object anywhere in `node` that is `pane`'s row with its children, as the snapshot frames carry it. */
function paneCounts(node: unknown, pane: string): Counts | undefined {
  if (Array.isArray(node)) {
    for (const item of node) {
      const found = paneCounts(item, pane);
      if (found !== undefined) return found;
    }
    return undefined;
  }
  if (!node || typeof node !== "object") return undefined;
  const row = node as { id?: unknown; children?: { subagents?: Counts } | null };
  if (row.id === pane && row.children?.subagents) return row.children.subagents;
  for (const value of Object.values(node)) {
    const found = paneCounts(value, pane);
    if (found !== undefined) return found;
  }
  return undefined;
}

/** `pane`'s subagent counts, as the last snapshot frame the page received that names it says. */
export function snapshotCounts(page: Page, pane: string): () => { working: number | null; done: number | null } | undefined {
  let last: { working: number | null; done: number | null } | undefined;
  onRest(page, (rest) => {
    const found = paneCounts(rest, pane);
    if (found !== undefined) last = { working: found.working ?? null, done: found.done ?? null };
  });
  return () => last;
}
