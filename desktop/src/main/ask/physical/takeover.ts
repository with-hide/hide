// Screen control, asked before anything moves (mission-156 takeover, T1-T2).
//
// Wraps the act host's `POST /app-act`: when a step comes back
// `needs_physical`, a screen request opens with an id and one line of what
// the step will do, the mini shows "화면 잠깐 써도 될까요?", and the result
// carries `takeover: {id, line}`. `hided` raises it as the caller's thread
// question, so Needs You and the phone ask too, and tells this host where it
// was asked (`note`, `asked`). Nothing moves until the operator answers.
//
// The request lives here alone; its answer has one authority. A thread's
// request is answered on its card (the mini, Needs You and the phone all
// answer the card), and the core hands the answer back through `hided`
// (`note`, `answer`); a request with no thread (a pane's agent, or a thread
// that refused the question) is answered in the mini (`settleFromMini`).
// `hided` takes a thread's question down when this host quits or starts
// again, so no question outlives the request it asks about; an answer for
// a request this host no longer holds reaches its conversation as expired.
//
// Allowed, the step runs in the act host's one queue (`ActHost.exclusive`),
// so one screen user at a time for the whole app and no background step
// beside it; the mini shows "화면 쓰는 중 · 멈추기" while it runs, then the
// step's line for 3 s. The conversation's act results carry where its step
// stands (`screen`: asking, running) and, once, how it ended.
//
//   asking -> running   allowed
//   asking -> gone      declined (직접 할게요, the operator's own words, the agent asking something else)
//   running -> gone     done, stopped (멈추기) or failed; the outcome is kept for the conversation

import type { LogFields } from "../../log";
import type { ActResult, ActScreenOutcome, PhysicalAction } from "../act/contract";
import { MINI_DONE_MS, SCREEN_ID_MAX, SCREEN_LINE_MAX, type MiniAsked, type MiniView } from "../../../../../web/src/ask/hostMini";
import { typesReturn, type StepOutcome, type StopSignal } from "./step";

type Log = { event(name: string, fields: LogFields): void };

/** Screen requests waiting for an answer at once; past it a new one is refused, since a waiting one is a question standing on the operator's screens (principle 15). */
export const MAX_ASKING = 4;
/** Conversations whose last screen outcome waits for their next act result; past it the oldest is dropped, logged. */
export const MAX_OUTCOMES = 32;
/** Requests whose answer this host already took, so an answer delivered again changes nothing (review S6). */
const MAX_SETTLED = 64;
/** How long a request waits for `hided` to say where it was asked before the page decides from the thread's card (review S6). */
export const ASKED_WAIT_MS = 10_000;

/** The host call `hided` makes with a request's news (`hided/src/app_cli.rs`, `SCREEN_PATH`). */
export const SCREEN_PATH = "/app-screen";

export type TakeoverDeps = {
  /** This app's process id, which every request id carries, so `hided` takes down only a gone host's questions (review S7). */
  ownPid: number;
  act: { handle(raw: unknown): Promise<unknown>; exclusive<T>(job: () => Promise<T>): Promise<T> };
  /** Whether the mini drew request `id` with 멈추기 within reach; a step runs only then (review S8). */
  miniReady(id: string): boolean;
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

type Request = { id: string; conversationId: string; threadId: number | null; action: PhysicalAction; line: string; openedAt: number; asked: MiniAsked };

/** A step's stop: 멈추기 sets `stopped`; the step sets `restoring` while it puts the front window and the pointer back, which a stop no longer cuts. */
type Stop = { stopped: boolean; restoring: boolean };

const defaultTimer = (run: () => void, ms: number) => {
  const timer = setTimeout(run, ms);
  timer.unref?.();
  return { cancel: () => clearTimeout(timer) };
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

/** The act host's refusal shape, for what this layer refuses before asking anything. */
const refusal = (code: "invalid_request" | "busy" | "host_unavailable", message: string, nextAction: string): ActResult => ({ status: "refused", changed: false, code, message, nextAction });

export class Takeover {
  private seq = 0;
  /** Waiting for an answer, oldest first. */
  private readonly asking: Request[] = [];
  private running: { request: Request; stop: Stop } | null = null;
  /** Allowed, waiting in the act host's queue behind another step. */
  private readonly allowed: Request[] = [];
  private done: { view: MiniView; timer: { cancel(): void } } | null = null;
  private readonly outcomes = new Map<string, ActScreenOutcome>();
  private readonly settled: string[] = [];
  private readonly askedTimers = new Map<string, { cancel(): void }>();
  private quitting = false;
  private readonly setTimer: NonNullable<TakeoverDeps["setTimer"]>;
  private shown = "";

  constructor(private readonly deps: TakeoverDeps) {
    this.setTimer = deps.setTimer ?? defaultTimer;
  }

  /** `POST /app-act`: the act host's answer, with a screen request opened for `needs_physical` and where the conversation's step stands. */
  async handle(raw: unknown): Promise<unknown> {
    if (this.quitting) return refusal("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    const result = (await this.deps.act.handle(raw)) as ActResult;
    const conversationId = isRecord(raw) && typeof raw.conversationId === "string" ? raw.conversationId : null;
    if (!conversationId || !isRecord(result)) return result;
    const threadId = isRecord(raw) && typeof raw.threadId === "number" ? raw.threadId : null;
    if (result.status === "needs_physical") {
      if (typesReturn(result.physical)) {
        this.deps.log.event("ask.screen_refused", { reason: "line_break", kind: result.physical.kind });
        return refusal("invalid_request", "The text has a line break, which the real keyboard would type as Return and could send it", "Fill one line at a time, or ask the operator how to go on");
      }
      if (this.asking.length >= MAX_ASKING) {
        this.deps.log.event("ask.screen_refused", { reason: "busy", waiting: this.asking.length });
        return refusal("busy", `Hide already waits for the operator's answer to ${this.asking.length} screen requests`, "Tell the operator what you need and try again once they answered");
      }
    }
    let answer: Record<string, unknown> = result;
    const stands = this.standing(conversationId);
    if (stands) answer = { ...answer, screen: stands };
    if (result.status === "needs_physical") {
      const request = this.open(conversationId, threadId, result.physical);
      answer = { ...answer, takeover: { id: request.id, line: request.line } };
    }
    return answer;
  }

  /**
   * `POST /app-screen` from `hided`: where request `id` was asked (`asked`), or how its thread's question settled
   * (`answer`). Answers whether this host holds the request; an answer for one it no longer holds reaches its
   * conversation as expired.
   */
  note(raw: unknown): { known: boolean } {
    if (!isRecord(raw) || typeof raw.id !== "string" || raw.id === "" || raw.id.length > SCREEN_ID_MAX) return { known: false };
    const id = raw.id;
    const request = this.asking.find((one) => one.id === id);
    if (raw.asked === "thread" || raw.asked === "mini" || raw.asked === "uncertain") {
      if (!request) return { known: false };
      request.asked = raw.asked;
      this.refresh();
      return { known: true };
    }
    const answer = isRecord(raw.answer) ? raw.answer : null;
    if (!answer || typeof answer.allow !== "boolean") return { known: false };
    // The same answer delivered again (its first reply was lost on the way) runs nothing and changes no outcome.
    if (this.settled.includes(id)) return { known: true };
    if (!request) {
      const thread = typeof raw.thread === "number" && Number.isInteger(raw.thread) && raw.thread > 0 ? raw.thread : null;
      this.deps.log.event("ask.screen_answer_unknown", { request: id, thread_id: thread ?? undefined });
      if (thread !== null) this.keepFor(`thread:${thread}`, { id, outcome: "expired", did: "the answer came after Hide let the request go (the app quit or started again); nothing was done" });
      return { known: false };
    }
    this.settle(request, answer.allow, answer.how === "words" || answer.how === "replaced" || answer.how === "gone" ? answer.how : "choice");
    return { known: true };
  }

  /** The mini's own answer, taken only for a request the mini alone asks (or an uncertain one with no card); a thread's request is answered on its card. */
  settleFromMini(id: string, allow: boolean): void {
    const request = this.asking.find((one) => one.id === id);
    if (!request || (request.asked !== "mini" && request.asked !== "uncertain")) return;
    this.settle(request, allow, "choice");
  }

  /** The mini drew `id`; nothing to do here but show what it now draws. */
  miniShown(): void {
    this.refresh();
  }

  /** 멈추기: the running step ends at once; once it is putting the window and the pointer back, that finishes. */
  stop(): void {
    if (!this.running || this.running.stop.restoring) return;
    this.running.stop.stopped = true;
    this.deps.cancel();
  }

  /**
   * On quit (review O4): no new request opens and nothing waiting runs; a running step is stopped and puts the window
   * and the pointer back if its child still can (logged), the finished line's timer goes and the mini is left alone.
   */
  quit(): void {
    this.quitting = true;
    this.asking.splice(0);
    this.allowed.splice(0);
    this.clearDone();
    for (const timer of this.askedTimers.values()) timer.cancel();
    this.askedTimers.clear();
    if (this.running) {
      this.deps.log.event("ask.screen_quit_mid_step", { request: this.running.request.id, restoring: this.running.stop.restoring });
      this.stop();
    }
  }

  /** What the mini shows now: a running step, else the oldest question it can take an answer for, else a finished step's line. */
  view(): MiniView {
    if (this.running) return { kind: "using", id: this.running.request.id, threadId: this.running.request.threadId, line: this.running.request.line };
    const first = this.asking.find((request) => request.asked !== "pending") ?? this.asking[0];
    if (first) return { kind: "asking", id: first.id, threadId: first.threadId, line: first.line, asked: first.asked };
    return this.done?.view ?? { kind: "idle" };
  }

  /** Where the conversation's step stands for its next result: still asked or running, else how it ended (once). */
  private standing(conversationId: string): ActScreenOutcome | null {
    if (this.running?.request.conversationId === conversationId) return { id: this.running.request.id, outcome: "running", did: "Hide is doing the step now" };
    const next = this.allowed.find((request) => request.conversationId === conversationId);
    if (next) return { id: next.id, outcome: "running", did: "allowed; Hide does it once the screen step before it ends" };
    const asked = this.asking.find((request) => request.conversationId === conversationId);
    if (asked) return { id: asked.id, outcome: "asking", did: "the operator has not answered yet" };
    const ended = this.outcomes.get(conversationId);
    if (ended) this.outcomes.delete(conversationId);
    return ended ?? null;
  }

  private settle(request: Request, allow: boolean, how: "choice" | "words" | "replaced" | "gone"): void {
    const at = this.asking.indexOf(request);
    if (at < 0) return;
    this.asking.splice(at, 1);
    this.askedTimers.get(request.id)?.cancel();
    this.askedTimers.delete(request.id);
    this.settled.push(request.id);
    if (this.settled.length > MAX_SETTLED) this.settled.shift();
    this.deps.log.event("ask.screen_answered", { request: request.id, allow, how, thread_id: request.threadId ?? undefined, waited_ms: Date.now() - request.openedAt });
    if (!allow) {
      const did =
        how === "words"
          ? "the operator answered in their own words; the step did not run"
          : how === "replaced"
            ? "you asked the operator something else first; the step did not run"
            : how === "gone"
              ? "the conversation was deleted; the step did not run"
              : "the operator chose to do this step themselves";
      this.keepFor(request.conversationId, { id: request.id, outcome: "declined", did });
      this.refresh();
      return;
    }
    // 멈추기 must be within reach before anything moves; a mini that is not there declines the step (review S8).
    if (!this.deps.miniReady(request.id)) {
      this.deps.log.event("ask.screen_refused", { reason: "mini_unavailable", request: request.id });
      this.keepFor(request.conversationId, { id: request.id, outcome: "failed", did: "failed (mini_unavailable): the screen mini that stops the step could not show; nothing was done" });
      this.refresh();
      return;
    }
    this.allowed.push(request);
    void this.deps.act.exclusive(() => this.runStep(request));
  }

  private open(conversationId: string, threadId: number | null, action: PhysicalAction): Request {
    this.seq += 1;
    const request: Request = {
      id: `s-${this.deps.ownPid}-${Date.now().toString(36)}${this.seq}`.slice(0, SCREEN_ID_MAX),
      conversationId,
      threadId,
      action,
      line: this.deps.line(action).slice(0, SCREEN_LINE_MAX),
      openedAt: Date.now(),
      // A pane's request has no thread to ask, so only the mini asks it.
      asked: threadId === null ? "mini" : "pending",
    };
    this.asking.push(request);
    // `hided` says where it asked once it has; past the wait the page decides from the thread's card (review S6).
    if (request.asked === "pending") {
      this.askedTimers.set(
        request.id,
        this.setTimer(() => {
          this.askedTimers.delete(request.id);
          if (request.asked !== "pending") return;
          request.asked = "uncertain";
          this.deps.log.event("ask.screen_asked_unknown", { request: request.id });
          this.refresh();
        }, ASKED_WAIT_MS),
      );
    }
    this.deps.log.event("ask.screen_asked", { request: request.id, kind: action.kind, thread_id: threadId ?? undefined });
    this.refresh();
    return request;
  }

  private async runStep(request: Request): Promise<void> {
    const stop: Stop = { stopped: false, restoring: false };
    this.allowed.splice(this.allowed.indexOf(request), 1);
    this.running = { request, stop };
    this.clearDone();
    this.refresh();
    const started = Date.now();
    let outcome: StepOutcome;
    try {
      outcome = await this.deps.run(request.action, stop);
    } catch (error) {
      const code = error instanceof Error ? error.message : "unknown";
      outcome = { outcome: stop.stopped ? "stopped" : "failed", did: `failed (${code})`, typed: 0, restored: false, refocused: 0, code };
    }
    this.running = null;
    if (this.quitting) return;
    this.deps.log.event("ask.screen_ran", { request: request.id, outcome: outcome.outcome, restored: outcome.restored, refocused: outcome.refocused, typed: outcome.typed, elapsed_ms: Date.now() - started, ...(outcome.code ? { code: outcome.code } : {}) });
    this.keepFor(request.conversationId, { id: request.id, outcome: outcome.outcome, did: outcome.restored ? outcome.did : `${outcome.did}; the window in front or the pointer could not be put back` });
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

  private keepFor(conversationId: string, outcome: ActScreenOutcome): void {
    this.outcomes.delete(conversationId);
    this.outcomes.set(conversationId, outcome);
    while (this.outcomes.size > MAX_OUTCOMES) {
      const oldest = this.outcomes.keys().next().value!;
      this.deps.log.event("ask.screen_outcome_dropped", { request: this.outcomes.get(oldest)!.id });
      this.outcomes.delete(oldest);
    }
  }

  private clearDone(refresh = false): void {
    this.done?.timer.cancel();
    this.done = null;
    if (refresh) this.refresh();
  }

  private refresh(): void {
    if (this.quitting) return;
    const view = this.view();
    const key = JSON.stringify(view);
    if (key === this.shown) return;
    this.shown = key;
    this.deps.show(view);
  }
}
