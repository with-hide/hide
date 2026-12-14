import { describe, expect, it } from "vitest";
import type { PhysicalAction } from "../act/contract";
import type { MiniView } from "../../../../../web/src/ask/hostMini";
import type { StepOutcome, StopSignal } from "./step";
import { MAX_ASKING, Takeover } from "./takeover";

const PHYSICAL: PhysicalAction = { kind: "click", app: "KakaoTalk", windowId: "w-1", windowTitle: "Friends", label: "Search", point: { x: 1, y: 2, unit: "point" } };
const needsPhysical = { status: "needs_physical", changed: false, reason: "no_background_action", message: "m", attempts: [], physical: PHYSICAL, read: {} };
const ok = { status: "ok", changed: false, via: "read", observed: "", attempts: [], read: {} };

/** A takeover over an act host that answers `answers` in turn, with one queue as the act host has. */
function harness(answers: unknown[]) {
  const shown: MiniView[] = [];
  const runs: { action: PhysicalAction; stop: StopSignal; finish: (outcome: StepOutcome) => void }[] = [];
  const timers: (() => void)[] = [];
  let queue: Promise<unknown> = Promise.resolve();
  let cancels = 0;
  const takeover = new Takeover({
    act: {
      handle: async () => answers.shift(),
      exclusive: <T,>(job: () => Promise<T>) => {
        const turn = queue.then(job);
        queue = turn.catch(() => undefined);
        return turn;
      },
    },
    run: (action, stop) => new Promise((finish) => runs.push({ action, stop, finish })),
    cancel: () => {
      cancels += 1;
    },
    line: (action) => `${action.app}: press ${action.label}`,
    show: (view) => shown.push(view),
    log: { event: () => undefined },
    setTimer: (run) => {
      timers.push(run);
      return { cancel: () => undefined };
    },
  });
  return { takeover, shown, runs, timers, cancels: () => cancels, idle: () => queue };
}

const request = (conversationId = "thread:4", threadId: number | null = 4) => ({ conversationId, ...(threadId ? { threadId } : {}), action: { kind: "click", ref: "@r1:5" } });
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("screen control asks before anything moves", () => {
  it("opens a request for needs_physical, shows the question, and moves nothing until it is answered", async () => {
    const h = harness([needsPhysical]);
    const answer = (await h.takeover.handle(request())) as Record<string, unknown>;
    const takeover = answer.takeover as { id: string; line: string };
    expect(takeover.line).toBe("KakaoTalk: press Search");
    expect(h.shown.at(-1)).toEqual({ kind: "asking", id: takeover.id, threadId: 4, line: "KakaoTalk: press Search" });
    await tick();
    expect(h.runs).toHaveLength(0);
  });

  it("runs once on allow, shows 화면 쓰는 중, then the finished line, and the outcome rides on the conversation's next result", async () => {
    const h = harness([needsPhysical, ok, ok]);
    const { id } = ((await h.takeover.handle(request())) as { takeover: { id: string } }).takeover;
    h.takeover.settle(id, true);
    h.takeover.settle(id, true);
    await tick();
    expect(h.runs).toHaveLength(1);
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id });
    h.runs[0]!.finish({ outcome: "done", did: 'clicked "Search"', typed: 0, restored: true, refocused: 0 });
    await h.idle();
    expect(h.shown.at(-1)).toMatchObject({ kind: "done", id, outcome: "done", action: "click", label: "Search" });
    // The line goes after 3 s.
    h.timers[0]!();
    expect(h.shown.at(-1)).toEqual({ kind: "idle" });
    const next = (await h.takeover.handle(request())) as Record<string, unknown>;
    expect(next.screen).toEqual({ id, outcome: "done", did: 'clicked "Search"' });
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toBeUndefined();
  });

  it("drops the request on 직접 할게요 and tells the conversation", async () => {
    const h = harness([needsPhysical, ok]);
    const { id } = ((await h.takeover.handle(request("pane:h1:p2", null))) as { takeover: { id: string } }).takeover;
    expect(h.shown.at(-1)).toMatchObject({ kind: "asking", threadId: null });
    h.takeover.settle(id, false);
    await tick();
    expect(h.runs).toHaveLength(0);
    expect(h.shown.at(-1)).toEqual({ kind: "idle" });
    expect(((await h.takeover.handle(request("pane:h1:p2", null))) as Record<string, unknown>).screen).toMatchObject({ outcome: "declined" });
  });

  it("stops the running step at once on 멈추기", async () => {
    const h = harness([needsPhysical]);
    const { id } = ((await h.takeover.handle(request())) as { takeover: { id: string } }).takeover;
    h.takeover.settle(id, true);
    await tick();
    h.takeover.stop();
    expect(h.runs[0]!.stop.stopped).toBe(true);
    expect(h.cancels()).toBe(1);
  });

  it("lets one screen user at a time: a second allowed step waits for the first", async () => {
    const h = harness([needsPhysical, needsPhysical]);
    const first = ((await h.takeover.handle(request("thread:4", 4))) as { takeover: { id: string } }).takeover.id;
    const second = ((await h.takeover.handle(request("thread:7", 7))) as { takeover: { id: string } }).takeover.id;
    h.takeover.settle(first, true);
    h.takeover.settle(second, true);
    await tick();
    expect(h.runs).toHaveLength(1);
    h.runs[0]!.finish({ outcome: "done", did: "x", typed: 0, restored: true, refocused: 0 });
    await tick();
    await tick();
    expect(h.runs).toHaveLength(2);
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id: second });
  });

  it(`keeps at most ${MAX_ASKING} questions: an older one expires and its conversation is told`, async () => {
    const h = harness(Array.from({ length: MAX_ASKING + 1 }, () => needsPhysical));
    const ids: string[] = [];
    for (let at = 0; at <= MAX_ASKING; at += 1) ids.push(((await h.takeover.handle(request(`thread:${at + 1}`, at + 1))) as { takeover: { id: string } }).takeover.id);
    expect(h.shown.at(-1)).toMatchObject({ kind: "asking", id: ids[1] });
    h.takeover.settle(ids[0]!, true);
    await tick();
    expect(h.runs).toHaveLength(0);
  });
});
