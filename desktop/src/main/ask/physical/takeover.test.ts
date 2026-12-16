import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import type { FinalOutcome } from "../act/actHost";
import type { ActConfirm, PhysicalAction } from "../act/contract";
import { FinalJournal } from "./journal";
import type { MiniView } from "../../../../../web/src/ask/hostMini";
import type { StepOutcome, StopSignal } from "./step";
import { MINI_DONE_MS } from "../../../../../web/src/ask/hostMini";
import { ASKED_WAIT_MS, CONFIRM_WAIT_MS, MAX_ASKING, MAX_MOUSE_ALLOWED, MAX_OUTCOMES, Takeover } from "./takeover";

const PHYSICAL: PhysicalAction = { kind: "click", app: "KakaoTalk", windowId: "w-1", windowTitle: "Friends", target: { pid: 11, frame: { x: 0, y: 0, width: 9, height: 9 }, parts: [{ role: "button", name: "Search" }], at: [[0]], around: "a", line: "l", beside: "b", complete: true }, label: "Search", point: { x: 1, y: 2, unit: "point" } };
const needsPhysical = (physical: PhysicalAction = PHYSICAL) => ({ status: "needs_physical", changed: false, reason: "no_background_action", message: "m", attempts: [], physical, read: {} });
const ok = { status: "ok", changed: false, via: "read", observed: "", attempts: [], read: {} };

/** A takeover over an act host that answers `answers` in turn, with one queue as the act host has. */
function harness(answers: unknown[], file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "ask-final-")), "ask-final.json")) {
  const shown: MiniView[] = [];
  const runs: { action: PhysicalAction; stop: StopSignal; finish: (outcome: StepOutcome) => void }[] = [];
  const timers: { run: () => void; ms: number }[] = [];
  // Whether the mini draws a request's `using` view, by request; the ids it was asked for, in turn.
  const ready = { mini: true, unshown: new Set<string>() };
  const showing: string[] = [];
  let queue: Promise<unknown> = Promise.resolve();
  let cancels = 0;
  const events: string[] = [];
  const finals: { asked: ActConfirm; conversationId: string; began: boolean; finish: (outcome: FinalOutcome) => void }[] = [];
  const ended: string[] = [];
  // When each process started: a process number another run took again starts later.
  const starts = new Map<number, number>();
  // A read of when a process started that the check holds until it lets it go.
  const held: { gate: Promise<void> | null } = { gate: null };
  const gone: string[] = [];
  const takeover = new Takeover({
    ownPid: 41,
    conversationGone: (conversationId) => gone.push(conversationId),
    instanceOf: async (pid) => {
      await held.gate;
      return `${pid}@${starts.get(pid) ?? 1}`;
    },
    miniShowing: async (id) => {
      showing.push(id);
      return ready.mini && !ready.unshown.has(id);
    },
    act: {
      handle: async () => answers.shift() ?? ok,
      exclusive: <T,>(job: () => Promise<T>) => {
        const turn = queue.then(job);
        queue = turn.catch(() => undefined);
        return turn;
      },
      // As the act host does: the press is written down, then made, and its end comes later.
      confirmed: (asked, conversationId, begin) => new Promise((finish) => finals.push({ asked, conversationId, began: begin(), finish })),
    },
    confirmWords: (confirm) => ({ line: `${confirm.app} ‘${confirm.windowTitle}’에 이 글을 보낼까요?`, text: confirm.texts.map((one) => one.text).join("\n"), note: "", yes: "보내기", language: "ko" }),
    journal: new FinalJournal(file, (code) => events.push(`journal ${code}`)),
    ended: (ids) => ended.push(...ids),
    run: (action, stop) => new Promise((finish) => runs.push({ action, stop, finish })),
    cancel: () => {
      cancels += 1;
    },
    line: (action) => ({ line: `${action.app}: press ${action.label}`, language: "ko" }),
    show: (view) => shown.push(view),
    log: { event: (name) => events.push(name) },
    setTimer: (run, ms) => {
      const timer = { run, ms };
      timers.push(timer);
      return { cancel: () => timers.splice(timers.indexOf(timer), 1) };
    },
  });
  const fire = (ms: number) => timers.find((timer) => timer.ms === ms)!.run();
  return { takeover, shown, finals, ended, file, runs, timers, fire, ready, showing, events, starts, held, gone, cancels: () => cancels, idle: () => queue };
}

const request = (conversationId = "thread:4", threadId: number | null = 4) => ({ conversationId, ...(threadId ? { threadId } : {}), action: { kind: "click", ref: "@r1:5" } });
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const opened = async (h: ReturnType<typeof harness>, conversationId?: string, threadId?: number | null) => ((await h.takeover.handle(request(conversationId, threadId))) as { takeover: { id: string } }).takeover.id;
const answer = (id: string, allow: boolean, how = "choice", thread = 4) => ({ id, thread, answer: { allow, how } });
const done: StepOutcome = { outcome: "unconfirmed", did: 'clicked "Search"', restored: true, refocused: 0 };

describe("screen control asks before anything moves", () => {
  it("opens a request for needs_physical and moves nothing until the thread's question is answered", async () => {
    const h = harness([needsPhysical()]);
    const answered = (await h.takeover.handle(request())) as { takeover: { id: string; line: string } };
    expect(answered.takeover).toMatchObject({ line: "KakaoTalk: press Search", language: "ko" });
    // The agent is told the step; who it was asked about stays in the app, and runs with it.
    const told = (JSON.parse(JSON.stringify(answered)) as { physical: Record<string, unknown> }).physical;
    expect(told).toMatchObject({ kind: "click", windowId: "w-1", label: "Search" });
    expect(told).not.toHaveProperty("target");
    expect(h.shown.at(-1)).toEqual({ kind: "asking", id: answered.takeover.id, threadId: 4, line: "KakaoTalk: press Search", language: "ko", asked: "pending" });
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
    expect(id).toMatch(/^s-41-/);
    expect(h.takeover.note(answer(id, true))).toEqual({ known: true });
    // The same answer delivered again (its first reply was lost) runs nothing more (review S6).
    expect(h.takeover.note(answer(id, true))).toEqual({ known: true });
    await tick();
    expect(h.runs).toHaveLength(1);
    expect(h.runs[0]!.action).toEqual(PHYSICAL);
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id });
    h.runs[0]!.finish(done);
    await h.idle();
    expect(h.shown.at(-1)).toMatchObject({ kind: "done", id, outcome: "unconfirmed", action: "click", label: "Search" });
    h.fire(MINI_DONE_MS);
    expect(h.shown.at(-1)).toEqual({ kind: "idle" });
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toEqual({ id, outcome: "unconfirmed", did: 'clicked "Search"' });
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toBeUndefined();
  });

  it("asks for the real mouse once per conversation and app: a later step there runs with no question, 멈추기 still in the mini", async () => {
    const inSlack = (label: string, pid = 11, mayHaveRun = false): PhysicalAction => ({ ...PHYSICAL, label, target: { ...PHYSICAL.target, pid }, ...(mayHaveRun ? { mayHaveRun: true as const } : {}) });
    const h = harness([needsPhysical(inSlack("first")), needsPhysical(inSlack("second")), needsPhysical(inSlack("other app", 12)), needsPhysical(inSlack("other talk")), needsPhysical(inSlack("maybe ran", 11, true))]);
    const first = await opened(h);
    h.takeover.note(answer(first, true));
    await tick();
    h.runs[0]!.finish(done);
    await h.idle();
    // The same conversation, the same app: allowed already, so it runs, and no question is raised.
    const second = (await h.takeover.handle(request())) as { takeover?: unknown; screen: { id: string; outcome: string } };
    expect(second.takeover).toBeUndefined();
    expect(second.screen).toMatchObject({ outcome: "running" });
    await tick();
    expect(h.runs).toHaveLength(2);
    expect(h.runs[1]!.action.label).toBe("second");
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id: second.screen.id, line: "KakaoTalk: press second" });
    h.takeover.stop();
    expect(h.runs[1]!.stop.stopped).toBe(true);
    h.runs[1]!.finish({ ...done, outcome: "stopped" });
    await h.idle();
    // Another app, another conversation, and a step that may already have run are each asked.
    expect(await opened(h)).toMatch(/^s-41-/);
    expect(await opened(h, "thread:5", 5)).toMatch(/^s-41-/);
    expect(await opened(h)).toMatch(/^s-41-/);
    expect(h.runs).toHaveLength(2);
  });

  it("takes the leave back on 멈추기: what waits on it does not run, and the next step asks again", async () => {
    const h = harness([needsPhysical(), needsPhysical(), needsPhysical(), needsPhysical()]);
    const first = await opened(h);
    h.takeover.note(answer(first, true));
    await tick();
    h.runs[0]!.finish(done);
    await h.idle();
    // A second step runs on the leave; a third waits behind it on the same leave.
    await h.takeover.handle(request());
    await h.takeover.handle(request());
    await tick();
    expect(h.runs).toHaveLength(2);
    h.takeover.stop();
    h.runs[1]!.finish({ ...done, outcome: "stopped" });
    await h.idle();
    expect(h.runs).toHaveLength(2);
    expect(((await h.takeover.handle(request())) as { takeover?: { id: string }; screen?: { id: string; outcome: string } }).takeover?.id).toMatch(/^s-41-/);
  });

  it("asks again for another app, or another run of one, that took the same process number, and keeps at most MAX_MOUSE_ALLOWED leaves", async () => {
    const other: PhysicalAction = { ...PHYSICAL, app: "Other" };
    const h = harness([needsPhysical(), needsPhysical(other), needsPhysical()]);
    const first = await opened(h);
    h.takeover.note(answer(first, true));
    await tick();
    h.runs[0]!.finish(done);
    await h.idle();
    expect(((await h.takeover.handle(request())) as { takeover?: { id: string } }).takeover?.id).toMatch(/^s-41-/);
    // The same name and number, started again later: another run.
    h.starts.set(PHYSICAL.target.pid, 2);
    expect(((await h.takeover.handle(request())) as { takeover?: { id: string } }).takeover?.id).toMatch(/^s-41-/);
    // Past the cap the leave used longest ago goes.
    const many = Array.from({ length: MAX_MOUSE_ALLOWED + 1 }, (_, n) => needsPhysical({ ...PHYSICAL, target: { ...PHYSICAL.target, pid: 100 + n } }));
    const g = harness([...many, needsPhysical({ ...PHYSICAL, target: { ...PHYSICAL.target, pid: 100 } })]);
    for (let n = 0; n <= MAX_MOUSE_ALLOWED; n += 1) {
      const id = await opened(g);
      g.takeover.note(answer(id, true));
      await tick();
      g.runs[n]!.finish(done);
      await g.idle();
    }
    expect(((await g.takeover.handle(request())) as { takeover?: { id: string } }).takeover?.id).toMatch(/^s-41-/);
  });

  it("tells how the step before ended when the next runs on the leave, never losing it under running", async () => {
    const h = harness([needsPhysical(), needsPhysical()]);
    const first = await opened(h);
    h.takeover.note(answer(first, true));
    await tick();
    h.runs[0]!.finish(done);
    await h.idle();
    const next = (await h.takeover.handle(request())) as { screen: { outcome: string; did: string } };
    expect(next.screen.outcome).toBe("running");
    expect(next.screen.did).toContain('the step before ended unconfirmed: clicked "Search"');
  });

  it("gives no leave for the app on the allow of a step that may already have run", async () => {
    const maybe: PhysicalAction = { ...PHYSICAL, mayHaveRun: true } as PhysicalAction;
    const h = harness([needsPhysical(maybe), needsPhysical()]);
    const first = await opened(h);
    h.takeover.note(answer(first, true));
    await tick();
    h.runs[0]!.finish(done);
    await h.idle();
    expect(((await h.takeover.handle(request())) as { takeover?: { id: string } }).takeover?.id).toMatch(/^s-41-/);
  });

  it("tells the act host a conversation was deleted, so its pictures go", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h);
    h.takeover.note(answer(id, false, "gone"));
    expect(h.gone).toEqual(["thread:4"]);
  });

  it("opens no question for an act begun before Ask with a hotkey was turned off", async () => {
    const h = harness([needsPhysical()]);
    let free!: () => void;
    h.held.gate = new Promise((resolve) => (free = resolve));
    const pending = h.takeover.handle(request());
    await tick();
    h.takeover.off();
    free();
    expect(await pending).toMatchObject({ status: "refused", code: "host_unavailable" });
    expect(h.shown.filter((view) => view.kind === "asking")).toEqual([]);
    expect(h.events).not.toContain("ask.screen_asked");
  });

  it("forgets every app the real mouse was let into when Ask with a hotkey is turned off", async () => {
    const h = harness([needsPhysical(), needsPhysical()]);
    const first = await opened(h);
    h.takeover.note(answer(first, true));
    await tick();
    h.runs[0]!.finish(done);
    await h.idle();
    h.takeover.off();
    expect(await opened(h)).toMatch(/^s-41-/);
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

  it("answers a pane's request in the mini alone, once hided said it asked there", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h, "pane:h1:p2", null);
    expect(h.takeover.note({ id, asked: "mini" })).toEqual({ known: true });
    expect(h.shown.at(-1)).toMatchObject({ kind: "asking", threadId: null, asked: "mini" });
    h.takeover.settleFromMini(id, true);
    await tick();
    expect(h.runs).toHaveLength(1);
  });

  // Review round 4: a pane's request hided refused (too many waiting: the agent was told it could not be asked) is
  // never answered in the mini, and ends failed.
  it("runs no pane request hided refused, whatever the mini is pressed", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h, "pane:h1:p2", null);
    expect(h.shown.at(-1)).toMatchObject({ kind: "asking", asked: "pending" });
    h.takeover.settleFromMini(id, true);
    await tick();
    expect(h.runs).toHaveLength(0);
    h.fire(ASKED_WAIT_MS);
    h.takeover.settleFromMini(id, true);
    await tick();
    expect(h.runs).toHaveLength(0);
    expect(((await h.takeover.handle(request("pane:h1:p2", null))) as Record<string, unknown>).screen).toMatchObject({ id, outcome: "failed" });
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
    // Review S8: each step waits for its own 화면 쓰는 중 · 멈추기, the second's drawn only once its turn came.
    expect(h.showing).toEqual([first, second]);
  });

  // Review S8: a request allowed on the phone while another step runs is not dropped for the mini showing the other.
  it("runs a request allowed while another step runs once its own turn and its own mini come", async () => {
    const h = harness([needsPhysical(), needsPhysical()]);
    const first = await opened(h, "thread:4", 4);
    h.takeover.note(answer(first, true));
    await tick();
    const second = await opened(h, "thread:7", 7);
    h.takeover.note(answer(second, true, "choice", 7));
    h.runs[0]!.finish(done);
    await tick();
    await tick();
    expect(h.runs.map((run) => run.action.label)).toHaveLength(2);
    expect(h.showing).toEqual([first, second]);
  });

  it(`keeps at most ${MAX_ASKING} questions waiting: a new one is refused and the agent is told`, async () => {
    const h = harness(Array.from({ length: MAX_ASKING + 1 }, () => needsPhysical()));
    for (let at = 0; at < MAX_ASKING; at += 1) await opened(h, `thread:${at + 1}`, at + 1);
    const refused = (await h.takeover.handle(request("thread:9", 9))) as Record<string, unknown>;
    expect(refused).toMatchObject({ status: "refused", code: "busy" });
    expect(refused.takeover).toBeUndefined();
  });

  // Review S6 (round 3): the answer can reach the host before the note of where its request was asked; that late note
  // reopens nothing and the request ends once.
  it("ends a request once when its answer comes before the note of where it was asked", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h);
    expect(h.takeover.note(answer(id, true))).toEqual({ known: true });
    expect(h.takeover.note({ id, asked: "thread" })).toEqual({ known: false });
    await tick();
    expect(h.runs).toHaveLength(1);
    h.runs[0]!.finish(done);
    await h.idle();
    expect(h.takeover.note(answer(id, true))).toEqual({ known: true });
    await tick();
    expect(h.runs).toHaveLength(1);
  });

  // Review S5: a request hided could not place, or never said where it did, is decided nowhere else: it ends failed.
  it("ends a request hided could not place as failed, which no mini answer runs", async () => {
    for (const unplaced of ["failed", "unheard"] as const) {
      const h = harness([needsPhysical()]);
      const id = await opened(h);
      if (unplaced === "failed") expect(h.takeover.note({ id, asked: "failed" })).toEqual({ known: true });
      else h.fire(ASKED_WAIT_MS);
      h.takeover.settleFromMini(id, true);
      await tick();
      expect(h.runs).toHaveLength(0);
      expect(h.shown.at(-1)).toEqual({ kind: "idle" });
      expect(h.events).toContain("ask.screen_unplaced");
      expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toMatchObject({ id, outcome: "failed" });
    }
  });

  // Operator decision: the real keyboard is not used in this round: no request opens for typing or a key.
  it("leaves typing and a key to the operator: no request, no mini", async () => {
    const typing = [{ ...PHYSICAL, kind: "type", text: "hi" }, { ...PHYSICAL, kind: "fill", text: "one\ntwo" }, { ...PHYSICAL, kind: "press", key: "tab" }];
    for (const physical of typing) {
      const h = harness([needsPhysical(physical as never)]);
      const result = (await h.takeover.handle(request())) as Record<string, unknown>;
      expect(result).toMatchObject({ status: "needs_physical" });
      expect(result.takeover).toBeUndefined();
      expect(h.shown).toEqual([]);
    }
  });

  // Review S8: 멈추기 must be within reach before anything moves.
  it("moves nothing when the mini could not show, and tells the conversation", async () => {
    const h = harness([needsPhysical()]);
    const id = await opened(h);
    h.ready.unshown.add(id);
    h.takeover.note(answer(id, true));
    await tick();
    await tick();
    expect(h.runs).toHaveLength(0);
    expect(((await h.takeover.handle(request())) as Record<string, unknown>).screen).toMatchObject({ id, outcome: "failed" });
  });

  // Review O4: quitting opens nothing new, runs nothing waiting, and stops a running step.
  it("on quit refuses new requests, drops the waiting ones and stops the running step", async () => {
    const h = harness([needsPhysical(), needsPhysical()]);
    const first = await opened(h, "thread:4", 4);
    const second = await opened(h, "thread:7", 7);
    h.takeover.note(answer(first, true));
    await tick();
    let ended = false;
    void h.takeover.quit().then(() => (ended = true));
    expect(h.runs[0]!.stop.stopped).toBe(true);
    expect(h.takeover.note(answer(second, true, "choice", 7))).toEqual({ known: false });
    await tick();
    expect(h.runs).toHaveLength(1);
    expect(await h.takeover.handle(request())).toMatchObject({ status: "refused", code: "host_unavailable" });
    // Quitting waits for the step to put the window and the pointer back.
    expect(ended).toBe(false);
    h.runs[0]!.finish({ ...done, outcome: "stopped" });
    await tick();
    await tick();
    expect(ended).toBe(true);
  });

  it("turned off, lets go what waits, stops the running step and shows nothing more to answer", async () => {
    const h = harness([needsPhysical(), needsPhysical()]);
    const first = await opened(h, "thread:4", 4);
    const second = await opened(h, "thread:7", 7);
    h.takeover.note(answer(first, true));
    await tick();
    // The question still waiting is handed back, to be taken off its thread.
    expect(h.takeover.off()).toEqual([second]);
    expect(h.runs[0]!.stop.stopped).toBe(true);
    expect(h.takeover.note(answer(second, true, "choice", 7))).toEqual({ known: false });
    h.runs[0]!.finish({ ...done, outcome: "stopped" });
    await tick();
    await tick();
    expect(h.runs).toHaveLength(1);
    expect(h.takeover.view().kind).not.toBe("asking");
  });

  it(`keeps the last outcome of at most ${MAX_OUTCOMES} conversations, dropping the oldest with a log line`, async () => {
    const h = harness([]);
    for (let at = 1; at <= MAX_OUTCOMES + 1; at += 1) h.takeover.note(answer(`s-old-${at}`, true, "choice", at));
    expect(h.events.filter((name) => name === "ask.screen_outcome_dropped")).toHaveLength(1);
    expect(((await h.takeover.handle(request("thread:1", 1))) as Record<string, unknown>).screen).toBeUndefined();
    expect(((await h.takeover.handle(request("thread:2", 2))) as Record<string, unknown>).screen).toMatchObject({ id: "s-old-2", outcome: "expired" });
  });
});

const CONFIRM: ActConfirm = {
  kind: "send", press: { kind: "click" }, control: { role: "button", name: "전송" }, label: "전송", texts: [{ name: "메시지", text: "내일 봐요" }], whole: true, missing: false, names: [], near: "", about: "", item: null,
  facts: { window: "w", room: "r", text: "t", control: "c", around: "" }, app: "KakaoTalk", windowId: "w-1", windowTitle: "나와의 채팅", pid: 11, said: false,
};
const needsConfirm = (over: Partial<ActConfirm> = {}) => ({ status: "needs_confirm", changed: false, message: "m", confirm: { ...CONFIRM, ...over }, read: {} });
const sent: FinalOutcome = { outcome: "done", did: "done once, and the words show as a new line" };
type Told = { status: string; confirm: Record<string, unknown>; takeover?: { id: string; line: string; confirm: unknown }; screen?: { id: string; outcome: string; did: string } };

describe("a step that is hard to undo is confirmed once", () => {
  const asks = async (h: ReturnType<typeof harness>, conversationId?: string, threadId?: number | null) => (await h.takeover.handle(request(conversationId, threadId))) as Told;

  it("shows the whole text, presses nothing until the yes, then once, and says it is done only when the screen showed it", async () => {
    const h = harness([needsConfirm()]);
    const told = await asks(h);
    const { id } = told.takeover!;
    expect(told.takeover).toEqual({ id, line: "KakaoTalk ‘나와의 채팅’에 이 글을 보낼까요?", language: "ko", confirm: { text: "내일 봐요", note: "", yes: "보내기" } });
    // The agent is told what is asked; the text and the facts it is held to stay with the card and the request.
    expect(JSON.stringify(told.confirm)).not.toMatch(/내일 봐요|facts/);
    h.takeover.note({ id, asked: "thread" });
    expect(h.shown.at(-1)).toEqual({ kind: "asking", id, threadId: 4, line: "KakaoTalk ‘나와의 채팅’에 이 글을 보낼까요?", asked: "thread", language: "ko", confirm: { text: "내일 봐요", note: "", yes: "보내기" } });
    await tick();
    expect(h.finals).toEqual([]);
    // Two answers at once, from the phone and the desktop, and one of them delivered twice.
    for (const allow of [true, true, false]) expect(h.takeover.note(answer(id, allow))).toEqual({ known: true });
    await tick();
    expect(h.finals).toHaveLength(1);
    expect(h.finals[0]).toMatchObject({ asked: CONFIRM, conversationId: "thread:4", began: true });
    expect(h.shown.at(-1)).toMatchObject({ kind: "using", id, final: "send" });
    h.finals[0]!.finish(sent);
    await h.idle();
    expect(h.shown.at(-1)).toMatchObject({ kind: "done", outcome: "done", action: "send" });
    expect((await asks(h)).screen).toEqual({ id, ...sent });
    expect((await asks(h)).screen).toBeUndefined();
    expect(h.runs).toEqual([]);
    expect(h.showing).toEqual([]);
  });

  it("presses nothing on a no, the operator's own words, another question, a deleted thread, the feature turned off or a quit", async () => {
    for (const how of ["choice", "words", "replaced", "gone"] as const) {
      const h = harness([needsConfirm()]);
      const { id } = (await asks(h)).takeover!;
      h.takeover.note(answer(id, false, how));
      await tick();
      expect([h.finals.length, (await asks(h)).screen?.outcome], how).toEqual([0, "declined"]);
    }
    for (const leave of ["off", "quit"] as const) {
      const h = harness([needsConfirm()]);
      const { id } = (await asks(h)).takeover!;
      if (leave === "off") expect(h.takeover.off()).toEqual([id]);
      else await h.takeover.quit();
      h.takeover.note(answer(id, true));
      await tick();
      expect(h.finals, leave).toEqual([]);
    }
  });

  it("lets the question go everywhere after its wait, and an answer after that presses nothing", async () => {
    const h = harness([needsConfirm()]);
    const { id } = (await asks(h)).takeover!;
    h.takeover.note({ id, asked: "thread" });
    h.fire(CONFIRM_WAIT_MS);
    expect(h.ended).toEqual([id]);
    expect(h.shown.at(-1)).toEqual({ kind: "idle" });
    h.takeover.note(answer(id, true));
    await tick();
    expect(h.finals).toEqual([]);
    expect((await asks(h)).screen).toMatchObject({ id, outcome: "expired" });
  });

  it("asks the same step once however often it is run while it waits, and a changed one as another", async () => {
    const h = harness([needsConfirm(), needsConfirm(), needsConfirm({ facts: { ...CONFIRM.facts, text: "t2" } })]);
    const { id } = (await asks(h)).takeover!;
    const again = await asks(h);
    expect([again.takeover, again.screen]).toEqual([undefined, { id, outcome: "asking", did: "the operator has not answered yet" }]);
    expect((await asks(h)).takeover!.id).not.toBe(id);
  });

  it("asks anew for a step after the app's own question was left to the person", async () => {
    const h = harness([needsConfirm({ kind: "delete" }), needsConfirm({ kind: "delete" })]);
    const { id } = (await asks(h)).takeover!;
    h.takeover.note(answer(id, true));
    await tick();
    h.finals[0]!.finish({ outcome: "unconfirmed", code: "opened", did: "the app asks" });
    await h.idle();
    expect(h.shown.at(-1)).toMatchObject({ kind: "done", outcome: "unconfirmed", why: "opened" });
    expect((await asks(h)).takeover!.id).not.toBe(id);
    await tick();
    expect(h.finals).toHaveLength(1);
  });

  it("after a restart in the middle says it is not known, whatever answer still comes, and makes it no more", async () => {
    const first = harness([needsConfirm()]);
    const { id } = (await asks(first)).takeover!;
    first.takeover.note(answer(id, true));
    await tick();
    expect(first.finals[0]!.began).toBe(true);
    expect(fs.readFileSync(first.file, "utf8")).not.toContain("내일 봐요");
    const second = harness([], first.file);
    expect(second.takeover.note(answer(id, true))).toEqual({ known: true });
    await tick();
    expect(second.finals).toEqual([]);
    expect((await asks(second)).screen).toMatchObject({ id, outcome: "unconfirmed", did: expect.stringContaining("never press it again") });
    // Told once: a third run has nothing left to say.
    expect((await asks(harness([], first.file))).screen).toBeUndefined();
  });

  it("does not let a step start whose start the disk did not take", async () => {
    const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "ask-final-")), "ask-final.json");
    fs.mkdirSync(`${file}.next`);
    const h = harness([needsConfirm()], file);
    h.takeover.note(answer((await asks(h)).takeover!.id, true));
    await tick();
    expect(h.finals[0]!.began).toBe(false);
    expect(h.events).toContain("journal EISDIR");
  });
});
