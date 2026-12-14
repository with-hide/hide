// Screen control, asked before anything moves (mission-156 takeover, T1-T2).
//
// Wraps the act host's `POST /app-act`: when a step comes back
// `needs_physical`, a screen request opens with an id and one line of what
// the step will do, the mini shows "화면 잠깐 써도 될까요?", and the result
// carries `takeover: {id, line}`, which `hided` raises as the thread's own
// question so Needs You and the phone ask too. Nothing moves until the
// operator answers; either answer settles both (the mini binds to the
// thread's card and reports the answer here, `settle`).
//
// Allowed, the step runs in the act host's one queue (`ActHost.exclusive`),
// so one screen user at a time for the whole app and no background step
// beside it; the mini shows "화면 쓰는 중 · 멈추기" while it runs, then the
// step's line for 3 s. How it ended rides once on that conversation's next
// act result (`screen`), which is how an agent that waits on the answer
// learns what Hide did.
//
//   asking -> running   allowed (mini, card, phone)
//   asking -> gone      "직접 할게요", or pushed out past MAX_ASKING (expired)
//   running -> gone     done, stopped (멈추기) or failed; the outcome is kept for the conversation

import type { LogFields } from "../../log";
import type { ActResult, ActScreenOutcome, PhysicalAction } from "../act/contract";
import { MINI_DONE_MS, type MiniView } from "../../../../../web/src/ask/hostMini";
import type { StepOutcome, StopSignal } from "./step";

type Log = { event(name: string, fields: LogFields): void };

/** Screen requests waiting for an answer at once; past it the oldest expires (principle 15). */
export const MAX_ASKING = 4;
/** Conversations whose last screen outcome waits for their next act result. */
export const MAX_OUTCOMES = 32;

export type TakeoverDeps = {
  act: { handle(raw: unknown): Promise<unknown>; exclusive<T>(job: () => Promise<T>): Promise<T> };
  /** Runs one allowed step with the real mouse and keyboard (`step.ts` over `headed.ts`). */
  run(action: PhysicalAction, stop: StopSignal): Promise<StepOutcome>;
  /** Ends the headed command in flight (멈추기). */
  cancel(): void;
  /** What the step will do, in the operator's language, for the mini and the thread's question. */
  line(action: PhysicalAction): string;
  /** Shows the mini's view, or hides it for `idle`. */
  show(view: MiniView): void;
  log: Log;
  setTimer?: (run: () => void, ms: number) => { cancel(): void };
};

type Request = { id: string; conversationId: string; threadId: number | null; action: PhysicalAction; line: string; openedAt: number };

const defaultTimer = (run: () => void, ms: number) => {
  const timer = setTimeout(run, ms);
  timer.unref?.();
  return { cancel: () => clearTimeout(timer) };
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export class Takeover {
  private seq = 0;
  /** Waiting for an answer, oldest first. */
  private readonly asking: Request[] = [];
  private running: { request: Request; stop: { stopped: boolean } } | null = null;
  private done: { view: MiniView; timer: { cancel(): void } } | null = null;
  private readonly outcomes = new Map<string, ActScreenOutcome>();
  private readonly setTimer: NonNullable<TakeoverDeps["setTimer"]>;
  private shown = "";

  constructor(private readonly deps: TakeoverDeps) {
    this.setTimer = deps.setTimer ?? defaultTimer;
  }

  /** `POST /app-act`: the act host's answer, with a screen request opened for `needs_physical` and the conversation's last screen outcome. */
  async handle(raw: unknown): Promise<unknown> {
    const result = (await this.deps.act.handle(raw)) as ActResult;
    const conversationId = isRecord(raw) && typeof raw.conversationId === "string" ? raw.conversationId : null;
    if (!conversationId || !isRecord(result)) return result;
    const threadId = isRecord(raw) && typeof raw.threadId === "number" ? raw.threadId : null;
    const earlier = this.outcomes.get(conversationId);
    let answer: Record<string, unknown> = result;
    if (earlier) {
      this.outcomes.delete(conversationId);
      answer = { ...answer, screen: earlier };
    }
    if (result.status === "needs_physical") {
      const request = this.open(conversationId, threadId, result.physical);
      answer = { ...answer, takeover: { id: request.id, line: request.line } };
    }
    return answer;
  }

  /** The operator's answer to request `id`, from the mini, the thread's card or the phone; a second answer does nothing. */
  settle(id: string, allow: boolean): void {
    const at = this.asking.findIndex((request) => request.id === id);
    if (at < 0) return;
    const [request] = this.asking.splice(at, 1);
    this.deps.log.event("ask.screen_answered", { request: id, allow, thread_id: request!.threadId ?? undefined, waited_ms: Date.now() - request!.openedAt });
    if (!allow) {
      this.keep(request!, { id, outcome: "declined", did: "the operator chose to do this step themselves" });
      this.refresh();
      return;
    }
    void this.deps.act.exclusive(() => this.runStep(request!));
  }

  /** 멈추기: the running step ends at once. */
  stop(): void {
    if (!this.running) return;
    this.running.stop.stopped = true;
    this.deps.cancel();
  }

  /** What the mini shows now: a running step, else the oldest question, else a finished step's line. */
  view(): MiniView {
    if (this.running) return { kind: "using", id: this.running.request.id, threadId: this.running.request.threadId, line: this.running.request.line };
    const first = this.asking[0];
    if (first) return { kind: "asking", id: first.id, threadId: first.threadId, line: first.line };
    return this.done?.view ?? { kind: "idle" };
  }

  private open(conversationId: string, threadId: number | null, action: PhysicalAction): Request {
    this.seq += 1;
    const request: Request = { id: `s-${Date.now().toString(36)}-${this.seq}`, conversationId, threadId, action, line: this.deps.line(action).slice(0, 200), openedAt: Date.now() };
    this.asking.push(request);
    while (this.asking.length > MAX_ASKING) {
      const old = this.asking.shift()!;
      this.keep(old, { id: old.id, outcome: "expired", did: "a newer screen request took its place before the operator answered" });
      this.deps.log.event("ask.screen_expired", { request: old.id });
    }
    this.deps.log.event("ask.screen_asked", { request: request.id, kind: action.kind, thread_id: threadId ?? undefined });
    this.refresh();
    return request;
  }

  private async runStep(request: Request): Promise<void> {
    const stop = { stopped: false };
    this.running = { request, stop };
    this.clearDone();
    this.refresh();
    const started = Date.now();
    let outcome: StepOutcome;
    try {
      outcome = await this.deps.run(request.action, stop);
    } catch (error) {
      outcome = { outcome: stop.stopped ? "stopped" : "failed", did: `failed (${error instanceof Error ? error.message : "unknown"})`, typed: 0, restored: false, refocused: 0, code: error instanceof Error ? error.message : "unknown" };
    }
    this.running = null;
    this.deps.log.event("ask.screen_ran", { request: request.id, outcome: outcome.outcome, restored: outcome.restored, refocused: outcome.refocused, typed: outcome.typed, elapsed_ms: Date.now() - started, ...(outcome.code ? { code: outcome.code } : {}) });
    this.keep(request, { id: request.id, outcome: outcome.outcome, did: outcome.restored ? outcome.did : `${outcome.did}; the window in front or the pointer could not be put back` });
    const action = request.action;
    const view: MiniView = {
      kind: "done",
      id: request.id,
      threadId: request.threadId,
      line: request.line,
      outcome: outcome.outcome,
      action: action.kind,
      label: action.label,
      key: action.kind === "press" ? action.key : action.kind === "submit" ? (action.key ?? null) : null,
      typed: outcome.typed,
    };
    this.done = { view, timer: this.setTimer(() => this.clearDone(true), MINI_DONE_MS) };
    this.refresh();
  }

  private keep(request: Request, outcome: ActScreenOutcome): void {
    this.outcomes.delete(request.conversationId);
    this.outcomes.set(request.conversationId, outcome);
    while (this.outcomes.size > MAX_OUTCOMES) this.outcomes.delete(this.outcomes.keys().next().value!);
  }

  private clearDone(refresh = false): void {
    this.done?.timer.cancel();
    this.done = null;
    if (refresh) this.refresh();
  }

  private refresh(): void {
    const view = this.view();
    const key = JSON.stringify(view);
    if (key === this.shown) return;
    this.shown = key;
    this.deps.show(view);
  }
}
