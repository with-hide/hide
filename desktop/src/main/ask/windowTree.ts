// One window's tree, read the same way wherever it is read: at a pick
// (`agentDesktop.ts`, `snapshot`), for an act (`actSnapshot`) and for a
// screen step (`physical/headed.ts`).
//
// On Windows agent-desktop 1.4.1 takes a Chromium window of 32 nodes or fewer
// for one whose page is not built yet, waits for it until its deadline and
// then fails, so a page that is small, such as a sign-in form, could never be
// read. There every read asks for the tree as it is
// (`--force-electron-a11y`, which changes nothing in the app), and a small
// tree or an empty focused page is looked at again. The reader itself
// identifies a native window at once, a page still being built by its short wait,
// and a small page by reading the same twice with a size of its own. A
// window whose page was read once is built, and is not waited for again.

import { ASK_LIMITS } from "../../../../web/src/hostAsk";
import { isFocused, PAGE_ROLES } from "./act/find";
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
const stillSmall = (error: unknown): boolean => STILL_SMALL.has(String((error as { code?: unknown } | null)?.code));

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

/** A browser frame can be large on its own. Only its focused page counts here: hidden tabs can stay empty. */
function waitingForPage(node: AdNode): boolean {
  if (PAGE_ROLES.has(node.role) && isFocused(node) && node.bounds?.width === 0 && node.bounds.height === 0 && !node.children?.length) return true;
  return node.children?.some(waitingForPage) ?? false;
}

/** A complete frame is not a complete page. Only small trees need additional evidence from the reader. */
function ready(read: AdSnapshot, acceptSmall: () => boolean): boolean {
  return !waitingForPage(read.tree) && (!small(read) || acceptSmall());
}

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

/** `windowId`'s tree by `read`, within `ms` as a whole. A large one with its page ready costs one read, as before, and so does a small page already read once (`built`). */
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
  if (!last.complete || ready(last, () => known && shows(last))) return last;
  let failed: unknown = new AgentDesktopError("read", "ACTION_FAILED");
  for (;;) {
    const room = left();
    if (room < MIN_READ_MS) break;
    try {
      const told = await read([], Math.min(SETTLE_MS, room));
      // Only the reader can tell a native window from a browser frame still waiting for its page.
      if (ready(told, () => told.complete)) return told;
      if (waitingForPage(told.tree)) last = told;
    } catch (error) {
      if (!stillSmall(error)) throw error;
      failed = error;
    }
    const remaining = left();
    if (remaining < MIN_READ_MS) break;
    let next: AdSnapshot;
    try {
      next = await read([AS_IT_IS], remaining);
    } catch (error) {
      if (!waitingForPage(last.tree) || !stillSmall(error)) throw error;
      break;
    }
    if (ready(next, () => shows(next) && same(last, next))) return next;
    last = next;
    if (!last.complete) break;
  }
  // The browser frame is still useful, but it says nothing about the missing page.
  if (waitingForPage(last.tree)) return { ...last, complete: false };
  throw failed;
}
