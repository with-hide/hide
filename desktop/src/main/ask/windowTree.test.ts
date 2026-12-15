import { describe, expect, it } from "vitest";
import { AgentDesktopError, type AdNode, type AdSnapshot } from "./agentDesktop";
import { BuiltPages, readWindowTree } from "./windowTree";

const at = (width: number, height: number) => ({ x: 0, y: 0, width, height });
let refs = 0;
/** A read of a window whose page holds `words`, each with the ref a new read gives it. */
const page = (words: number, size = at(800, 600)): AdSnapshot => ({ app: "Page", snapshot_id: `s${(refs += 1)}`, complete: true, tree: { role: "window", bounds: at(800, 600), children: [{ role: "document", bounds: size, children: Array.from({ length: words }, (_, n): AdNode => ({ ref_id: `@s${refs}:e${n}`, role: "statictext", name: `말 ${n}`, bounds: at(80, 20) })) }] } });
const shell = () => page(0, at(0, 0));
const native = (): AdSnapshot => ({ app: "Native", snapshot_id: "n", complete: true, tree: { role: "window", bounds: at(300, 200), children: [{ role: "button", name: "확인", bounds: at(80, 20) }] } });

/** Reads as the reader answers: `asIs` one after another with the switch, `settled` without it, each read taking `cost`. */
const reading = async (asIs: (AdSnapshot | string)[], settled: (AdSnapshot | string)[], { cost = 150, platform = "win32" as NodeJS.Platform, built = new BuiltPages() } = {}) => {
  let now = 0;
  const calls: string[] = [];
  const answer = readWindowTree("w-1", async (more, ms) => {
    const plain = more.length === 0;
    calls.push(`${plain ? "wait" : "as is"} ${ms}`);
    const next = plain ? settled.shift() : asIs.length > 1 ? asIs.shift() : asIs[0];
    now += typeof next === "string" ? ms : cost;
    if (next === undefined || typeof next === "string") throw new AgentDesktopError("read", next ?? "ACTION_FAILED");
    return next;
  }, 4_000, built, platform, () => now);
  const result = await answer.catch((error: AgentDesktopError) => error.code);
  return { complete: typeof result === "string" ? undefined : result.complete, nodes: typeof result === "string" ? result : (result.tree.children![0]!.children?.length ?? 0), calls, took: now };
};

describe("reading a window's tree on Windows", () => {
  it("reads a large page, and a read cut short, once", async () => {
    expect(await reading([page(60)], [])).toEqual({ complete: true, nodes: 60, calls: ["as is 4000"], took: 150 });
    const cut = { ...page(5), complete: false };
    expect((await reading([cut], [])).calls).toEqual(["as is 4000"]);
  });

  it("waits for the focused page when the browser frame alone is large", async () => {
    const frame = page(60);
    const placeholder: AdNode = { role: "document", bounds: at(0, 0) };
    frame.tree.children!.push(placeholder);
    // An inactive hidden document in the same frame costs no second read.
    expect((await reading([frame], [])).calls).toHaveLength(1);
    placeholder.states = ["focused"];
    const loaded = page(64);
    expect((await reading([frame], [loaded])).nodes).toBe(64);
    expect((await reading([frame, loaded], [frame])).nodes).toBe(64);
    expect(await reading([frame, "TIMEOUT"], [frame])).toMatchObject({ nodes: 60, complete: false });
    const stalled = await reading([frame], Array.from({ length: 15 }, () => frame));
    expect(stalled).toMatchObject({ nodes: 60, complete: false });
    expect(stalled.took).toBeLessThanOrEqual(4_000);
    expect(await reading([frame], [], { cost: 3_900 })).toMatchObject({ complete: false, calls: ["as is 4000"] });
  });

  it("takes a small page once it reads the same twice, in a second and not at the deadline", async () => {
    for (const words of [0, 1, 5, 30]) {
      const small = await reading([page(words), page(words)], ["ACTION_FAILED"]);
      expect(small, String(words)).toEqual({ complete: true, nodes: words, calls: ["as is 4000", "wait 700", "as is 3150"], took: 1_000 });
    }
  });

  it("reads a small page once it was read, and waits again for one that is empty now", async () => {
    const built = new BuiltPages();
    await reading([page(5), page(5)], ["ACTION_FAILED"], { built });
    expect(await reading([page(7)], [], { built })).toMatchObject({ nodes: 7, took: 150 });
    expect(await reading([shell(), page(4), page(4)], ["ACTION_FAILED", "ACTION_FAILED"], { built })).toMatchObject({ nodes: 4 });
    // A page never shown is not kept as built.
    const never = new BuiltPages();
    await reading([shell()], Array.from({ length: 9 }, () => "ACTION_FAILED"), { built: never });
    expect(never.has("w-1")).toBe(false);
  });

  it("never takes a page still being built: an empty one, or one that grew between two reads", async () => {
    expect(await reading([shell(), shell(), page(60)], ["ACTION_FAILED", "ACTION_FAILED"])).toMatchObject({ nodes: 60 });
    expect(await reading([shell()], [page(60)])).toMatchObject({ nodes: 60, calls: ["as is 4000", "wait 700"] });
    expect(await reading([page(3), page(9), page(9)], ["ACTION_FAILED", "TIMEOUT"])).toMatchObject({ nodes: 9 });
    // The last read, cut short by what was left, is no page either.
    expect((await reading([shell(), { ...shell(), complete: false }], ["ACTION_FAILED"])).nodes).toBe("ACTION_FAILED");
    expect((await reading([page(5), { ...page(2), complete: false }], ["ACTION_FAILED"])).nodes).toBe("ACTION_FAILED");
    // Nor is one the reader's own wait cut short.
    const short = { ...native(), complete: false };
    expect((await reading([shell()], Array.from({ length: 9 }, () => short))).nodes).toBe("ACTION_FAILED");
    expect((await reading([native(), page(60)], [short])).nodes).toBe(60);
    // One that stays empty is the reader's failure at the deadline, as before.
    const empty = await reading([shell()], Array.from({ length: 9 }, () => "ACTION_FAILED"));
    expect(empty.nodes).toBe("ACTION_FAILED");
    expect(empty.took).toBeLessThanOrEqual(4_000);
  });

  it("waits for the page even when reading the browser frame alone took longer than the settle time", async () => {
    expect((await reading([native()], [page(9)], { cost: 800 })).nodes).toBe(9);
    expect((await reading([native(), page(9), page(9)], ["ACTION_FAILED", "TIMEOUT"], { cost: 800 })).nodes).toBe(9);
  });

  it("has the plain read tell a small window of another kind even after a slow first read", async () => {
    expect(await reading([native()], [native()])).toMatchObject({ calls: ["as is 4000", "wait 700"], took: 300 });
    expect((await reading([native()], [native()], { cost: 900 })).calls).toHaveLength(2);
  });

  it("lets another failure end the read, and asks for nothing new on macOS", async () => {
    expect(await reading([page(3)], ["WINDOW_NOT_FOUND"])).toMatchObject({ nodes: "WINDOW_NOT_FOUND" });
    expect(await reading([], [page(3)], { platform: "darwin" })).toMatchObject({ nodes: 3, calls: ["wait 4000"] });
  });
});
