// One window's tree, read the same way wherever it is read: at a pick
// (`agentDesktop.ts`, `snapshot`), for an act (`actSnapshot`) and for a
// screen step (`physical/headed.ts`).
//
// On Windows agent-desktop 1.4.1 takes a Chromium window of 32 nodes or fewer
// for one whose page is not built yet, waits for it until its deadline and
// then fails, so a page that is small, such as a sign-in form, could never be
// read. There every read asks for the tree as it is
// (`--force-electron-a11y`, which changes nothing in the app), and only a
// small one is looked at again: a window of another kind is told at once by
// the reader itself, a page still being built by the reader's own short wait,
// and a small page by reading the same twice with something shown in it.

import { ASK_LIMITS } from "../../../../web/src/hostAsk";
import { PAGE_ROLES } from "./act/find";
import type { AdNode, AdSnapshot } from "./agentDesktop";

const AS_IT_IS = "--force-electron-a11y";
/** The most nodes the reader takes for a page not built yet (`SHELL_NODE_CEILING` in its Windows tree). */
const SHELL_NODES = 32;
/** How long the reader waits at a time for a page to be built, before the tree is looked at again. */
const SETTLE_MS = 700;
/** Too little time for one more read. */
const MIN_READ_MS = 250;
/** What the reader answers when its wait ended with the tree still small, or ran out. */
const STILL_SMALL: ReadonlySet<string> = new Set(["ACTION_FAILED", "TIMEOUT", "timed_out"]);

/** The reader's arguments for `windowId`'s whole tree, as deep as a bundle reads. */
export const treeArgs = (windowId: string): string[] => ["snapshot", "--window-id", windowId, "--include-bounds", "--max-depth", String(ASK_LIMITS.depth)];

/** One read of the window with `more` after `treeArgs`, within `ms`. */
export type ReadTree = (more: readonly string[], ms: number) => Promise<AdSnapshot>;

/** Every node of `tree`, at most one more than a page not built yet has. */
function few(tree: AdNode): AdNode[] {
  const nodes = [tree];
  for (let at = 0; at < nodes.length && nodes.length <= SHELL_NODES; at += 1) nodes.push(...(nodes[at]!.children ?? []));
  return nodes;
}

const small = (read: AdSnapshot): boolean => read.complete && few(read.tree).length <= SHELL_NODES;

const pages = (read: AdSnapshot): AdNode[] => few(read.tree).filter((node) => PAGE_ROLES.has(node.role));

/** Whether a page of it shows something: one not built yet has no size, or nothing in it. */
const shows = (read: AdSnapshot): boolean => pages(read).some((page) => page.bounds !== undefined && page.bounds.width > 1 && page.bounds.height > 1 && (page.children?.length ?? 0) > 0);

/** Whether two reads say the same, but for their refs, which are new in every read. */
const same = (a: AdSnapshot, b: AdSnapshot): boolean => {
  const words = (read: AdSnapshot) => JSON.stringify(read.tree, (key, value: unknown) => (key === "ref_id" ? undefined : value));
  return words(a) === words(b);
};

/** The window's tree by `read`, within `ms` as a whole. A large one costs one read, as before. */
export async function readWindowTree(read: ReadTree, ms: number, platform: NodeJS.Platform = process.platform, now: () => number = Date.now): Promise<AdSnapshot> {
  if (platform !== "win32") return read([], ms);
  const start = now();
  const left = (): number => start + ms - now();
  let last = await read([AS_IT_IS], ms);
  if (!small(last)) return last;
  // A page not built yet is read in a moment: a window that took this long and has no page is a small one of another kind.
  if (pages(last).length === 0 && now() - start > SETTLE_MS) return last;
  for (;;) {
    const room = Math.max(left(), MIN_READ_MS);
    try {
      return await read([], pages(last).length > 0 ? Math.min(SETTLE_MS, room) : room);
    } catch (error) {
      if (!STILL_SMALL.has(String((error as { code?: unknown } | null)?.code)) || left() < MIN_READ_MS) throw error;
    }
    const next = await read([AS_IT_IS], left());
    if (!small(next) || (shows(next) && same(last, next))) return next;
    last = next;
  }
}
