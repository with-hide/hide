import { describe, expect, it } from "vitest";
import type { PhysicalAction } from "../act/contract";
import type { MiniView } from "../../../../../web/src/ask/hostMini";
import type { StepOutcome, StopSignal } from "./step";
import { MAX_ASKING, Takeover } from "./takeover";

const PHYSICAL: PhysicalAction = { kind: "click", app: "KakaoTalk", windowId: "w-1", windowTitle: "Friends", label: "Search", point: { x: 1, y: 2, unit: "point" } };
const needsPhysical = (physical: PhysicalAction = PHYSICAL) => ({ status: "needs_physical", changed: false, reason: "no_background_action", message: "m", attempts: [], physical, read: {} });
const ok = { status: "ok", changed: false, via: "read", observed: "", attempts: [], read: {} };

/** A takeover over an act host that answers `answers` in turn, with one queue as the act host has. */
function harness(answers: unknown[]) {
  const shown: MiniView[] = [];
  const runs: { action: PhysicalAction; stop: StopSignal; finish: (outcome: StepOutcome) => void }[] = [];
  const timers: (() => void)[] = [];
  let queue: Promise<unknown> = Promise.resolve();
  let cancels = 0;
  const events: string[] = [];
  const takeover = new Takeover({
    act: {
      handle: async () => answers.shift() ?? ok,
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
    log: { event: (name) => events.push(name) },
    setTimer: (run) => {
      timers.push(run);
      return { cancel: () => undefined };
    },
  });
  return { takeover, shown, runs, timers, events, cancels: () => cancels, idle: () => queue };
}

const request = (conversationId = "thread:4", threadId: number | null = 4) => ({ conversationId, ...(threadId ? { threadId } : {}), action: { kind: "click", ref: "@r1:5" } });
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const opened = async (h: ReturnType<typeof harness>, conversationId?: string, threadId?: number | null) => ((await h.takeover.handle(request(conversationId, threadId))) as { takeover: { id: string } }).takeover.id;
const answer = (id: string, allow: boolean, how = "choice", thread = 4) => ({ id, thread, answer: { allow, how } });
const done: StepOutcome = { outcome: "done", did: 'clicked "Search"', typed: 0, restored: true, refocused: 0 };

describe("screen control asks before anything moves", () => {
  it("opens a request for needs_physical and moves nothing until the thread's question is answered", async () => {
    const h = harness([needsPhysical()]);
    const answered = (await h.takeover.handle(request())) as { takeover: { id: string; line: string } };
    expect(answered.takeover.line).toBe("KakaoTalk: press Search");
    expect(h.shown.at(-1)).toEqual({ kind: "asking", id: answered.takeover.id, threadId: 4, line: "KakaoTalk: press Search", asked: "pending" });
    expect(h.takeover.note({ id: answered.takeover.id, asked: "thread" })).toEqual({ known: true });
    expect(h.shown.at(-1)).toMatchObject({ kind: "asking", asked: "thread" });
    // A thread's request is answered on its card: the mini's own answer is not taken.
    h.takeover.settleFromMini(answered.takeover.id, true);
    await tick();
    expect(h.runs).toHaveLength(0);
  });

  it("runs once on the core's allow, says so on the conversation's results, then how it ended, once", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h);
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toEqual({ id, outcome: "asking", did: "the operator has not answered yet" });
    expect(h.takeover.note(answer(id, true))).toEqual({ known: true });
    expect(h.takeover.note(answer(id, true))).toEqual({ known: false });
    await tick();
    expect(h.runs).toHaveLength(1);
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id });
    h.runs[0]!.finish(done);
    await h.idle();
    expect(h.shown.at(-1)).toMatchObject({ kind: "done", id, outcome: "done", action: "click", label: "Search" });
    h.timers[0]!();
    expect(h.shown.at(-1)).toEqual({ kind: "idle" });
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toEqual({ id, outcome: "done", did: 'clicked "Search"' });
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toBeUndefined();
  });

  it("drops the request on 직접 할게요, the operator's own words or the agent asking something else, and tells the conversation", async () => {
    for (const [how, allow, says] of [
      ["choice", false, "the operator chose to do this step themselves"],
      ["words", false, "the operator answered in their own words; the step did not run"],
      ["replaced", false, "you asked the operator something else first; the step did not run"],
    ] as const) {
      const h = harness([needsPhysical()]);
      const id = await opened(h);
      h.takeover.note(answer(id, allow, how));
      await tick();
      expect(h.runs).toHaveLength(0);
      expect(h.shown.at(-1)).toEqual({ kind: "idle" });
      expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toEqual({ id, outcome: "declined", did: says });
    }
  });

  it("answers a pane's request in the mini alone", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h, "pane:h1:p2", null);
    expect(h.shown.at(-1)).toMatchObject({ kind: "asking", threadId: null, asked: "mini" });
    h.takeover.settleFromMini(id, true);
    await tick();
    expect(h.runs).toHaveLength(1);
  });

  // Review conditions on O3: an answer for a request this host no longer holds reaches its conversation as expired.
  it("tells the conversation an answer came for a request it no longer holds", async () => {
    const h = harness([]);
    expect(h.takeover.note(answer("s-old", true, "choice", 9))).toEqual({ known: false });
    expect(h.events).toContain("ask.screen_answer_unknown");
    expect(((await h.takeover.handle(request("thread:9", 9))) as Record<string, unknown>).screen).toMatchObject({ id: "s-old", outcome: "expired" });
  });

  it("stops the running step at once on 멈추기, but not while it puts the window back", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h);
    h.takeover.note(answer(id, true));
    await tick();
    h.runs[0]!.stop.restoring = true;
    h.takeover.stop();
    expect(h.runs[0]!.stop.stopped).toBe(false);
    h.runs[0]!.stop.restoring = false;
    h.takeover.stop();
    expect(h.runs[0]!.stop.stopped).toBe(true);
    expect(h.cancels()).toBe(1);
  });

  it("lets one screen user at a time: a second allowed step waits for the first", async () => {
    const h = harness([needsPhysical(), needsPhysical()]);
    const first = await opened(h, "thread:4", 4);
    const second = await opened(h, "thread:7", 7);
    h.takeover.note(answer(first, true));
    h.takeover.note(answer(second, true, "choice", 7));
    await tick();
    expect(h.runs).toHaveLength(1);
    expect(((await h.takeover.handle(request("thread:7", 7))) as Record<string, unknown>).screen).toMatchObject({ id: second, outcome: "running" });
    h.runs[0]!.finish(done);
    await tick();
    await tick();
    expect(h.runs).toHaveLength(2);
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id: second });
  });

  it(`keeps at most ${MAX_ASKING} questions waiting: a new one is refused and the agent is told`, async () => {
    const h = harness(Array.from({ length: MAX_ASKING + 1 }, () => needsPhysical()));
    for (let at = 0; at < MAX_ASKING; at += 1) await opened(h, `thread:${at + 1}`, at + 1);
    const refused = (await h.takeover.handle(request("thread:9", 9))) as Record<string, unknown>;
    expect(refused).toMatchObject({ status: "refused", code: "busy" });
    expect(refused.takeover).toBeUndefined();
  });

  // Review S1: a physical fill or type with a line break is never asked for: Return could send it.
  it("refuses a line break for the real keyboard before asking anything", async () => {
    for (const kind of ["fill", "type"] as const) {
      const h = harness([needsPhysical({ ...PHYSICAL, kind, text: "one\ntwo" })]);
      const refused = (await h.takeover.handle(request())) as Record<string, unknown>;
      expect(refused).toMatchObject({ status: "refused", code: "invalid_request" });
      expect(h.shown).toEqual([]);
    }
  });
});
