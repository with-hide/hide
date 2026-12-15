import { describe, expect, it } from "vitest";
import { AgentDesktopError, type AdNode, type AdSnapshot } from "./agentDesktop";
import { readWindowTree } from "./windowTree";

const at = (width: number, height: number) => ({ x: 0, y: 0, width, height });
let refs = 0;
/** A read of a window whose page holds `words`, each with the ref a new read gives it. */
const page = (words: number, size = at(800, 600)): AdSnapshot => ({ app: "Page", snapshot_id: `s${(refs += 1)}`, complete: true, tree: { role: "window", bounds: at(800, 600), children: [{ role: "document", bounds: size, children: Array.from({ length: words }, (_, n): AdNode => ({ ref_id: `@s${refs}:e${n}`, role: "statictext", name: `말 ${n}`, bounds: at(80, 20) })) }] } });
const shell = () => page(0, at(0, 0));
const native = (): AdSnapshot => ({ app: "Native", snapshot_id: "n", complete: true, tree: { role: "window", bounds: at(300, 200), children: [{ role: "button", name: "확인", bounds: at(80, 20) }] } });

/** Reads as the reader answers: `asIs` one after another with the switch, `settled` without it, each read taking `cost`. */
const reading = async (asIs: AdSnapshot[], settled: (AdSnapshot | string)[], { cost = 150, platform = "win32" as NodeJS.Platform } = {}) => {
  let now = 0;
  const calls: string[] = [];
  const answer = readWindowTree(async (more, ms) => {
    const plain = more.length === 0;
    calls.push(`${plain ? "wait" : "as is"} ${ms}`);
    const next = plain ? settled.shift() : asIs.length > 1 ? asIs.shift() : asIs[0];
    now += typeof next === "string" ? ms : cost;
    if (next === undefined || typeof next === "string") throw new AgentDesktopError("read", next ?? "ACTION_FAILED");
    return next;
  }, 4_000, platform, () => now);
  const result = await answer.catch((error: AgentDesktopError) => error.code);
  return { nodes: typeof result === "string" ? result : (result.tree.children![0]!.children?.length ?? 0), calls, took: now };
};

describe("reading a window's tree on Windows", () => {
  it("reads a large page, and a read cut short, once", async () => {
    expect(await reading([page(60)], [])).toEqual({ nodes: 60, calls: ["as is 4000"], took: 150 });
    const cut = { ...page(5), complete: false };
    expect((await reading([cut], [])).calls).toEqual(["as is 4000"]);
  });

  it("takes a small page once it reads the same twice, in a second and not at the deadline", async () => {
    for (const words of [1, 5, 30]) {
      const small = await reading([page(words), page(words)], ["ACTION_FAILED"]);
      expect(small, String(words)).toEqual({ nodes: words, calls: ["as is 4000", "wait 700", "as is 3150"], took: 1_000 });
    }
  });

  it("never takes a page still being built: an empty one, or one that grew between two reads", async () => {
    expect(await reading([shell(), shell(), page(60)], ["ACTION_FAILED", "ACTION_FAILED"])).toMatchObject({ nodes: 60 });
    expect(await reading([shell()], [page(60)])).toMatchObject({ nodes: 60, calls: ["as is 4000", "wait 700"] });
    expect(await reading([page(3), page(9), page(9)], ["ACTION_FAILED", "TIMEOUT"])).toMatchObject({ nodes: 9 });
    // One that stays empty is the reader's failure at the deadline, as before.
    const empty = await reading([shell()], Array.from({ length: 9 }, () => "ACTION_FAILED"));
    expect(empty.nodes).toBe("ACTION_FAILED");
    expect(empty.took).toBeLessThanOrEqual(4_000);
  });

  it("has the reader tell a small window of another kind, and keeps one that is slow to read", async () => {
    expect(await reading([native()], [native()])).toMatchObject({ calls: ["as is 4000", "wait 3850"], took: 300 });
    expect(await reading([native()], [], { cost: 900 })).toMatchObject({ calls: ["as is 4000"], took: 900 });
  });

  it("lets another failure end the read, and asks for nothing new on macOS", async () => {
    expect(await reading([page(3)], ["WINDOW_NOT_FOUND"])).toMatchObject({ nodes: "WINDOW_NOT_FOUND" });
    expect(await reading([], [page(3)], { platform: "darwin" })).toMatchObject({ nodes: 3, calls: ["wait 4000"] });
  });
});
