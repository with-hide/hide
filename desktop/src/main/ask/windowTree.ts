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
// and a small page by reading the same twice with a size of its own. A
// window whose page was read once is built, and is not waited for again.

import { ASK_LIMITS } from "../../../../web/src/hostAsk";
import { PAGE_ROLES } from "./act/find";
import { AgentDesktopError, type AdNode, type AdSnapshot } from "./agentDesktop";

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

/** Nodes of `tree`, all of them where it has no more than a page not built yet, else the outermost. */
function few(tree: AdNode): AdNode[] {
  const nodes = [tree];
  for (let at = 0; at < nodes.length && nodes.length <= SHELL_NODES; at += 1) nodes.push(...(nodes[at]!.children ?? []));
  return nodes;
}

const small = (read: AdSnapshot): boolean => few(read.tree).length <= SHELL_NODES;

const pages = (read: AdSnapshot): AdNode[] => few(read.tree).filter((node) => PAGE_ROLES.has(node.role));

/** Whether a page of it is built: one that is not has no size yet (measured on Windows 11, from a window's first moment on). */
const shows = (read: AdSnapshot): boolean => read.complete && pages(read).some((page) => page.bounds !== undefined && page.bounds.width > 1 && page.bounds.height > 1);

/** Whether two reads say the same, but for their refs, which are new in every read. */
const same = (a: AdSnapshot, b: AdSnapshot): boolean => {
  const words = (read: AdSnapshot) => JSON.stringify(read.tree, (key, value: unknown) => (key === "ref_id" ? undefined : value));
  return words(a) === words(b);
};

/** The windows kept as built, the newest; one that goes is only waited for once more. */
const BUILT_MAX = 64;

/** The windows of one reader whose page was read (`readWindowTree`). */
export class BuiltPages {
  private readonly ids = new Set<string>();

  has(windowId: string): boolean {
    return this.ids.has(windowId);
  }

  add(windowId: string): void {
    this.ids.delete(windowId);
    this.ids.add(windowId);
    if (this.ids.size > BUILT_MAX) this.ids.delete(this.ids.values().next().value!);
  }
}

/** `windowId`'s tree by `read`, within `ms` as a whole. A large one costs one read, as before, and so does a small page already read once (`built`). */
export async function readWindowTree(windowId: string, read: ReadTree, ms: number, built: BuiltPages, platform: NodeJS.Platform = process.platform, now: () => number = Date.now): Promise<AdSnapshot> {
  if (platform !== "win32") return read([], ms);
  const tree = await readUntilBuilt(read, ms, built.has(windowId), now);
  if (shows(tree)) built.add(windowId);
  return tree;
}

async function readUntilBuilt(read: ReadTree, ms: number, known: boolean, now: () => number): Promise<AdSnapshot> {
  const start = now();
  const left = (): number => start + ms - now();
  let last = await read([AS_IT_IS], ms);
  // One its time cut is the caller's to take as it is, as before.
  if (!last.complete || !small(last) || (known && shows(last))) return last;
  // A page not built yet is read in a moment: a window that took this long and has no page is a small one of another kind.
  if (pages(last).length === 0 && now() - start > SETTLE_MS) return last;
  for (;;) {
    const page = pages(last).length > 0;
    const room = Math.max(left(), MIN_READ_MS);
    let failed: unknown = new AgentDesktopError("read", "ACTION_FAILED");
    try {
      const told = await read([], page ? Math.min(SETTLE_MS, room) : room);
      // Cut short and small, of a window with a page: what it had of one being built.
      if (told.complete || !page || !small(told)) return told;
    } catch (error) {
      if (!STILL_SMALL.has(String((error as { code?: unknown } | null)?.code))) throw error;
      failed = error;
    }
    if (left() < MIN_READ_MS) throw failed;
    const next = await read([AS_IT_IS], left());
    if (!small(next) || (shows(next) && same(last, next))) return next;
    // Cut short now, or out of time: nothing says this is a page and not one being built.
    if (!next.complete || left() < MIN_READ_MS) throw failed;
    last = next;
  }
}
