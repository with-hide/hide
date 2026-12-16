// Screen control, asked before anything moves.
//
// Wraps the act host's `POST /app-act`: when a step comes back
// `needs_physical`, a screen request opens with an id and one line of what
// the step will do, the mini shows "화면 잠깐 써도 될까요?", and the result
// carries `takeover: {id, line, language}`. `hided` raises it as the caller's thread
// question, so Needs You and the phone ask too, and tells this host where it
// was asked (`note`, `asked`). Nothing moves until the operator answers.
//
// The request lives here alone; its answer has one authority. A thread's
// request is answered on its card (the mini, Needs You and the phone all
// answer the card), and the core hands the answer back through `hided`
// (`note`, `answer`); a request with no thread (a pane's agent, or a thread
// with no Hide Bot seat) is answered in the mini (`settleFromMini`). A
// request `hided` could not place (it said `failed`, or said nothing within
// `ASKED_WAIT_MS`) ends failed: no screen decides in the thread's place.
// `hided` takes a thread's question down when this host quits or starts
// again, so no question outlives the request it asks about; an answer for
// a request this host no longer holds reaches its conversation as expired.
//
// A step that is hard to undo (`needs_confirm`) is asked the same way, its
// card carrying what is sent, where, and the word of the button: the same
// request, card and answer path, its yes pressing once in the background
// (`ActHost.confirmed`) with no mouse, after `journal` wrote down that it
// starts. It waits at most `CONFIRM_WAIT_MS`.
//
// The real mouse is asked for once per conversation and app: once the
// operator allowed a screen step in an app's window, the conversation's later
// screen steps in that app (its process) run without a question, the mini
// still showing what runs with 멈추기. A step that may already have run is
// asked about each time, since the operator looks first, and a step that is
// hard to undo is never let through this way.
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
import type { FinalOutcome } from "../act/actHost";
import type { ActConfirm, ActResult, ActScreenOutcome, ActTakeover, ConfirmWords } from "../act/contract";
import { changedFact } from "../act/final";
import { MINI_DONE_MS, SCREEN_ID_MAX, SCREEN_LINE_MAX, type MiniAsked, type MiniView } from "../../../../../web/src/ask/hostMini";
import type { FinalJournal } from "./journal";
import { screenStep, type ScreenAction, type StepOutcome, type StopSignal } from "./step";

type Log = { event(name: string, fields: LogFields): void };

/** Screen requests waiting for an answer at once; past it a new one is refused, since a waiting one is a question standing on the operator's screens (principle 15). */
export const MAX_ASKING = 4;
/** Conversations whose last screen outcome waits for their next act result; past it the oldest is dropped, logged. */
export const MAX_OUTCOMES = 32;
/** Apps a conversation let the real mouse into, each pair counted, the one used last kept longest; past it the oldest asks again. */
export const MAX_MOUSE_ALLOWED = 32;
/** Requests whose answer this host already took, so an answer delivered again changes nothing. */
const MAX_SETTLED = 64;
/**
 * How long a request waits for `hided` to say where it was asked, which `hided` tries again until this host answers;
 * past it `hided` is taken as gone, and the request ends failed, nothing moved. A note that comes after is answered as
 * unknown, and `hided` takes the request's question down.
 */
export const ASKED_WAIT_MS = 60_000;
/** How long a hard-to-undo step waits for its answer: by then what it was asked about is seldom still the screen, so the question goes and nothing is pressed. */
export const CONFIRM_WAIT_MS = 10 * 60_000;
/** How long a line the person has to act on ("보냈는지 확인해 주세요") stays in the mini. */
const CHECK_MS = 8_000;
/** How long a step waits for the mini to draw its `화면 쓰는 중 · 멈추기` before it gives up, nothing moved. */
export const SHOWING_WAIT_MS = 2_000;
/** How long quitting waits for a running step to put the window and the pointer back. */
export const QUIT_WAIT_MS = 3_000;

/** The host call `hided` makes with a request's news (`hided/src/app_cli.rs`, `SCREEN_PATH`). */
export const SCREEN_PATH = "/app-screen";

export type TakeoverDeps = {
  /** This app's process id, which every request id carries, so `hided` takes down only a gone host's questions. */
  ownPid: number;
  act: { handle(raw: unknown): Promise<unknown>; exclusive<T>(job: () => Promise<T>): Promise<T>; confirmed(asked: ActConfirm, conversationId: string, begin: () => boolean, halted: () => boolean): Promise<FinalOutcome> };
  /** Whether the mini draws request `id`'s `using` view, 멈추기 in it, waiting up to `ms`; a step runs only then. */
  miniShowing(id: string, ms: number): Promise<boolean>;
  /** Runs one allowed click or scroll with the real mouse (`step.ts` over `headed.ts`). */
  run(action: ScreenAction, stop: StopSignal): Promise<StepOutcome>;
  /** Which run of an app a process is (`instance.ts`): a leave for the real mouse is for that run alone; null asks every time. */
  instanceOf?: (pid: number) => Promise<string | null>;
  /** Ends the headed command in flight (멈추기). */
  cancel(): void;
  /** What the step will do, in the operator's language, for the mini and the thread's question. */
  line(action: ScreenAction): ScreenLine;
  /** What a hard-to-undo step will do and what goes with it, in the operator's language, for every screen that asks. */
  confirmWords(confirm: ActConfirm): ScreenLine & ConfirmWords;
  journal: FinalJournal;
  /** A conversation was deleted (its request answered `gone`): what is kept for it elsewhere goes too (`ActHost.ended`). */
  conversationGone?: (conversationId: string) => void;
  /** Requests this host let go by itself, whose questions `hided` takes down. */
  ended(ids: readonly string[]): void;
  /** Shows the mini's view, or hides it for `idle`. */
  show(view: HostMiniView): void;
  log: Log;
  setTimer?: (run: () => void, ms: number) => { cancel(): void };
};

/** What a request asks for: the real mouse for one step, or the person's yes to one that is hard to undo. */
type Wanted = { kind: "screen"; action: ScreenAction } | { kind: "final"; confirm: ActConfirm };

type ScreenLine = Pick<ActTakeover, "line" | "language">;

/** The host chooses the mini URL before handing the view to the page. */
export type HostMiniView = Exclude<MiniView, { kind: "asking" }> | (Extract<MiniView, { kind: "asking" }> & ScreenLine);

/** `byLeave`: it runs on the leave the operator gave earlier in the conversation for its app, not on an answer of its own. */
/** `leave`: the conversation and the run of the app the real mouse would be let into on its allow (`mouseKey`); none when the run could not be told. */
type Request = ActTakeover & { conversationId: string; threadId: number | null; wanted: Wanted; openedAt: number; asked: MiniAsked; byLeave?: true; leave?: string };

/** A conversation and one run of an app (its process, when it started, and its name), as the real mouse is let into it: a process number another app took again is another app. */
const mouseKey = (conversationId: string, instance: string, action: ScreenAction): string => JSON.stringify([conversationId, instance, action.app]);

/** A step's stop: 멈추기 sets `stopped`; the step sets `restoring` while it puts the front window and the pointer back, which a stop no longer cuts. */
type Stop = { stopped: boolean; restoring: boolean };

const defaultTimer = (run: () => void, ms: number) => {
  const timer = setTimeout(run, ms);
  timer.unref?.();
  return { cancel: () => clearTimeout(timer) };
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

/** Ask with a hotkey was turned off while an act ran: nothing is asked or run for it. */
const turnedOff = (): ActResult => refusal("host_unavailable", "Ask with a hotkey was turned off on this computer, and app actions are part of it", "Tell the operator it is turned on in Settings › Labs; do not retry until then");

/** The act host's refusal shape, for what this layer refuses before asking anything. */
const refusal = (code: "invalid_request" | "busy" | "host_unavailable", message: string, nextAction: string): ActResult => ({ status: "refused", changed: false, code, message, nextAction });

export class Takeover {
  private seq = 0;
  /** Waiting for an answer, oldest first. */
  private readonly asking: Request[] = [];
  private running: { request: Request; stop: Stop } | null = null;
  /** Allowed, waiting in the act host's queue behind another step. */
  private readonly allowed: Request[] = [];
  private done: { view: Extract<MiniView, { kind: "done" }>; timer: { cancel(): void } } | null = null;
  private readonly outcomes = new Map<string, ActScreenOutcome>();
  private readonly settled: string[] = [];
  private readonly askedTimers = new Map<string, { cancel(): void }>();
  /** The conversation and app (its process and name, so a number another app took again asks anew) pairs the operator let the real mouse into, the one used last at the end. */
  private readonly mouseAllowed = new Set<string>();
  /** Bumped when Ask with a hotkey is turned off, or the app quits: an act begun before it opens and runs nothing (`handle`). */
  private era = 0;
  private quitting = false;
  /** The step in the act host's queue that runs or waits last, which quitting waits for. */
  private current: Promise<void> | null = null;
  private readonly setTimer: NonNullable<TakeoverDeps["setTimer"]>;
  private shown = "";

  constructor(private readonly deps: TakeoverDeps) {
    this.setTimer = deps.setTimer ?? defaultTimer;
    // What the last run left: a step it started and never ended is told as not known.
    for (const { conversationId, outcome } of deps.journal.untold()) this.keepFor(conversationId, outcome);
  }

  /** `POST /app-act`: the act host's answer, with a screen request opened for `needs_physical` and where the conversation's step stands. */
  async handle(raw: unknown): Promise<unknown> {
    if (this.quitting) return refusal("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    // Turning Ask with a hotkey off begins a new era: what an act begun before it would open or run is let go.
    const era = this.era;
    const result = (await this.deps.act.handle(raw)) as ActResult;
    // The app began to quit while the act ran: no request opens now.
    if (this.quitting) return refusal("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    if (era !== this.era) return turnedOff();
    const conversationId = isRecord(raw) && typeof raw.conversationId === "string" ? raw.conversationId : null;
    if (!conversationId || !isRecord(result)) return result;
    const threadId = isRecord(raw) && typeof raw.threadId === "number" ? raw.threadId : null;
    const stands = this.standing(conversationId);
    const answer = { ...result, ...(stands ? { screen: stands } : {}) };
    if (result.status === "needs_confirm") return this.confirm(conversationId, threadId, result, answer);
    if (result.status !== "needs_physical") return answer;
    const step = screenStep(result.physical);
    // Typing and a key are the operator's own with the real keyboard: the result stays `needs_physical`, with no
    // request, and the agent asks the operator to do it (operator decision).
    if (!step) {
      this.deps.log.event("ask.screen_refused", { reason: "keyboard", kind: result.physical.kind });
      return answer;
    }
    const instance = (await this.deps.instanceOf?.(step.target.pid)) ?? null;
    const leave = instance === null ? undefined : mouseKey(conversationId, instance, step);
    if (this.quitting) return refusal("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    if (era !== this.era) return turnedOff();
    // Allowed in this run of this app before, in this conversation: it runs, with no question, unless it may already have run.
    if (leave && !(step.kind === "click" && step.mayHaveRun) && this.allowedIn(leave)) {
      const id = this.runAllowed(conversationId, threadId, step, leave);
      // How the step before ended is told with it, never lost under this one's `running`.
      const before = stands && stands.outcome !== "asking" && stands.outcome !== "running" ? `; the step before ended ${stands.outcome}: ${stands.did}` : "";
      return { ...answer, physical: { ...step, target: undefined }, screen: { id, outcome: "running", did: `the operator already let Hide use the real mouse in this app in this conversation, so Hide does this step now; run \`hide app read\` after it for how it ended${before}` } };
    }
    const full = this.full();
    if (full) return full;
    const takeover = this.open(conversationId, threadId, { kind: "screen", action: step }, this.deps.line(step), leave);
    // Who it was asked about stays here for the step; the agent is told what will be done, not how Hide knows it.
    return { ...answer, physical: { ...step, target: undefined }, takeover };
  }

  /** A hard-to-undo step: asked once. */
  private confirm(conversationId: string, threadId: number | null, result: Extract<ActResult, { status: "needs_confirm" }>, answer: object): unknown {
    const { confirm } = result;
    // The agent is told what is asked; the facts it is held to, and the words of the boxes, stay with the request and the card.
    const told = { ...answer, confirm: { kind: confirm.kind, label: confirm.label, app: confirm.app, windowTitle: confirm.windowTitle, whole: confirm.whole } };
    // The same step asked again while it waits is the one question, never a second card.
    const waits = [...this.asking, ...this.allowed, ...(this.running ? [this.running.request] : [])].find(
      ({ conversationId: of, wanted }) => of === conversationId && wanted.kind === "final" && wanted.confirm.windowId === confirm.windowId && wanted.confirm.kind === confirm.kind && changedFact(wanted.confirm.facts, confirm.facts) === null,
    );
    if (waits) return told;
    const full = this.full();
    if (full) return full;
    const { line, language, ...words } = this.deps.confirmWords(confirm);
    const takeover = this.open(conversationId, threadId, { kind: "final", confirm }, { line, language, confirm: words });
    return { ...told, takeover };
  }

  private full(): ActResult | null {
    if (this.asking.length < MAX_ASKING) return null;
    this.deps.log.event("ask.screen_refused", { reason: "busy", waiting: this.asking.length });
    return refusal("busy", `Hide already waits for the operator's answer to ${this.asking.length} requests`, "Tell the operator what you need and try again once they answered");
  }

  /**
   * `POST /app-screen` from `hided`: where request `id` was asked (`asked`), or how its thread's question settled
   * (`answer`). Answers whether this host holds the request; an answer for one it no longer holds reaches its
   * conversation as expired, and one it already took changes nothing.
   */
  note(raw: unknown): { known: boolean } {
    if (!isRecord(raw) || typeof raw.id !== "string" || raw.id === "" || raw.id.length > SCREEN_ID_MAX) return { known: false };
    const id = raw.id;
    const request = this.asking.find((one) => one.id === id);
    if (raw.asked === "thread" || raw.asked === "mini") {
      if (!request) return { known: false };
      this.placed(request);
      request.asked = raw.asked;
      this.refresh();
      return { known: true };
    }
    if (raw.asked === "failed") {
      if (!request) return { known: false };
      this.unplaced(request, "failed");
      return { known: true };
    }
    const answer = isRecord(raw.answer) ? raw.answer : null;
    if (!answer || typeof answer.allow !== "boolean") return { known: false };
    // The same answer delivered again (its first reply was lost on the way) runs nothing and changes no outcome.
    if (this.settled.includes(id)) return { known: true };
    if (!request) {
      // One the last run started: what is told of it stays that it is not known.
      if ([...this.outcomes.values()].some((outcome) => outcome.id === id)) return { known: true };
      const thread = typeof raw.thread === "number" && Number.isInteger(raw.thread) && raw.thread > 0 ? raw.thread : null;
      this.deps.log.event("ask.screen_answer_unknown", { request: id, thread_id: thread ?? undefined });
      if (thread !== null) this.keepFor(`thread:${thread}`, { id, outcome: "expired", did: "the answer came after Hide let the request go (the app quit or started again); nothing was done" });
      return { known: false };
    }
    this.settle(request, answer.allow, answer.how === "words" || answer.how === "replaced" || answer.how === "gone" ? answer.how : "choice");
    return { known: true };
  }

  /** The mini's own answer, taken only for a request the mini alone asks; a thread's request is answered on its card. */
  settleFromMini(id: string, allow: boolean): void {
    const request = this.asking.find((one) => one.id === id);
    if (!request || request.asked !== "mini") return;
    this.settle(request, allow, "choice");
  }

  /** 멈추기: the running step ends at once; once it is putting the window and the pointer back, that finishes. */
  stop(): void {
    if (!this.running || this.running.stop.restoring) return;
    this.running.stop.stopped = true;
    this.deps.cancel();
    // 멈추기 takes back the real mouse in that app for the conversation: what waits on that leave does not run, and the next step asks again.
    const key = this.running.request.leave;
    if (!key) return;
    this.mouseAllowed.delete(key);
    for (const waiting of this.allowed.filter((one) => one.byLeave && one.leave === key)) {
      this.allowed.splice(this.allowed.indexOf(waiting), 1);
      this.keepFor(waiting.conversationId, { id: waiting.id, outcome: "stopped", did: "the operator pressed 멈추기 on an earlier step in this app, so this one did not run; it asks them anew" });
    }
  }

  /**
   * Ask with a hotkey turned off: what waits is let go unasked and unrun, a
   * running step stops, and the mini goes. Answers the requests whose
   * question may still stand on a thread, for `hided` to take down.
   */
  off(): string[] {
    this.era += 1;
    const asked = this.asking.map((request) => request.id);
    this.letGo();
    this.stop();
    this.refresh();
    return asked;
  }

  private letGo(): void {
    this.mouseAllowed.clear();
    this.asking.splice(0);
    this.allowed.splice(0);
    this.clearDone();
    for (const timer of this.askedTimers.values()) timer.cancel();
    this.askedTimers.clear();
  }

  /**
   * On quit: no new request opens and nothing waiting runs; a running step is stopped, and the promise
   * ends once it put the window and the pointer back, or after `QUIT_WAIT_MS` (logged), so the headed child that
   * restores them is ended only then.
   */
  quit(): Promise<void> {
    this.quitting = true;
    this.era += 1;
    this.letGo();
    const running = this.current;
    if (!this.running || !running) return Promise.resolve();
    this.deps.log.event("ask.screen_quit_mid_step", { request: this.running.request.id, restoring: this.running.stop.restoring });
    this.stop();
    return new Promise((resolve) => {
      const timer = this.setTimer(() => {
        this.deps.log.event("ask.screen_quit_unrestored", {});
        resolve();
      }, QUIT_WAIT_MS);
      void running.finally(() => {
        timer.cancel();
        resolve();
      });
    });
  }

  /** What the mini shows now: a running step, else the oldest question it can take an answer for, else a finished step's line. */
  view(): HostMiniView {
    if (this.running) {
      const { id, threadId, line, wanted } = this.running.request;
      return { kind: "using", id, threadId, line, ...(wanted.kind === "final" ? { final: wanted.confirm.kind } : {}) };
    }
    const first = this.asking.find((request) => request.asked !== "pending") ?? this.asking[0];
    if (first) {
      const { id, threadId, line, language, asked, confirm } = first;
      return { kind: "asking", id, threadId, line, asked, language, confirm };
    }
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
    if (ended) {
      this.outcomes.delete(conversationId);
      this.deps.journal.told(ended.id);
    }
    return ended ?? null;
  }

  /** A hard-to-undo step nobody answered in time: its question goes everywhere, and nothing is pressed. */
  private lapse(request: Request): void {
    const at = this.asking.indexOf(request);
    if (at < 0) return;
    this.asking.splice(at, 1);
    this.placed(request);
    this.deps.log.event("ask.final_lapsed", { request: request.id, thread_id: request.threadId ?? undefined });
    this.keepFor(request.conversationId, { id: request.id, outcome: "expired", did: "the operator did not answer in time; nothing was pressed" });
    this.deps.ended([request.id]);
    this.refresh();
  }

  private settle(request: Request, allow: boolean, how: "choice" | "words" | "replaced" | "gone"): void {
    if (how === "gone") this.deps.conversationGone?.(request.conversationId);
    const at = this.asking.indexOf(request);
    if (at < 0) return;
    this.asking.splice(at, 1);
    this.placed(request);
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
    // An allow of a step that may already have run is for that one step: the operator looked, and said only that it did not run.
    if (request.leave && !(request.wanted.kind === "screen" && request.wanted.action.kind === "click" && request.wanted.action.mayHaveRun)) this.allowMouse(request.leave);
    this.queue(request);
  }

  /** Remembers that the conversation let the real mouse into the app of `key`, as the one used last. */
  private allowMouse(key: string): void {
    this.mouseAllowed.delete(key);
    this.mouseAllowed.add(key);
    while (this.mouseAllowed.size > MAX_MOUSE_ALLOWED) this.mouseAllowed.delete(this.mouseAllowed.values().next().value!);
  }

  /** Whether the conversation let the real mouse into that run of the app (`key`): used again, it is kept longest. */
  private allowedIn(key: string): boolean {
    if (!this.mouseAllowed.has(key)) return false;
    this.allowMouse(key);
    return true;
  }

  /** A screen step in an app the conversation already let the real mouse into: allowed as it opens, with no question. */
  private runAllowed(conversationId: string, threadId: number | null, action: ScreenAction, leave: string): string {
    this.seq += 1;
    const id = `s-${this.deps.ownPid}-${Date.now().toString(36)}${this.seq}`.slice(0, SCREEN_ID_MAX);
    const { line, language } = this.deps.line(action);
    const request: Request = { id, line: line.slice(0, SCREEN_LINE_MAX), language, conversationId, threadId, wanted: { kind: "screen", action }, openedAt: Date.now(), asked: "mini", byLeave: true, leave };
    this.deps.log.event("ask.screen_allowed_before", { request: id, kind: action.kind, thread_id: threadId ?? undefined });
    this.queue(request);
    this.refresh();
    return id;
  }

  /** Puts an allowed request in the act host's one queue, behind any step before it. */
  private queue(request: Request): void {
    this.allowed.push(request);
    const turn = this.deps.act.exclusive(() => (request.wanted.kind === "final" ? this.runFinal(request, request.wanted.confirm) : this.runStep(request, request.wanted.action)));
    this.current = turn;
    void turn.finally(() => {
      if (this.current === turn) this.current = null;
    });
  }

  /** `hided` placed request `id` (or it settled): its wait for that ends. */
  private placed(request: Request): void {
    this.askedTimers.get(request.id)?.cancel();
    this.askedTimers.delete(request.id);
    // A hard-to-undo step waits for its answer only so long.
    if (request.wanted.kind === "final" && this.asking.includes(request)) this.askedTimers.set(request.id, this.setTimer(() => this.lapse(request), CONFIRM_WAIT_MS));
  }

  /** `hided` could not ask request `id` anywhere, or never said where it did: it ends failed, nothing moved. */
  private unplaced(request: Request, why: "failed" | "unheard"): void {
    const at = this.asking.indexOf(request);
    if (at < 0) return;
    this.asking.splice(at, 1);
    this.placed(request);
    this.deps.log.event("ask.screen_unplaced", { request: request.id, why });
    this.keepFor(request.conversationId, { id: request.id, outcome: "failed", did: "failed (not_asked): Hide could not ask the operator; nothing was done" });
    this.refresh();
  }

  private open(conversationId: string, threadId: number | null, wanted: Wanted, words: Omit<ActTakeover, "id">, leave?: string): ActTakeover {
    this.seq += 1;
    const takeover: ActTakeover = {
      ...words,
      line: words.line.slice(0, SCREEN_LINE_MAX),
      id: `s-${this.deps.ownPid}-${Date.now().toString(36)}${this.seq}`.slice(0, SCREEN_ID_MAX),
    };
    const request: Request = {
      ...takeover,
      conversationId,
      threadId,
      wanted,
      ...(leave ? { leave } : {}),
      openedAt: Date.now(),
      // Every request waits for `hided` to say where it was asked, a pane's too (only the mini asks it): one `hided`
      // refused is never answered in the mini.
      asked: "pending",
    };
    this.asking.push(request);
    // `hided` says where it asked once it has; past the wait no screen decides in its place.
    this.askedTimers.set(
      request.id,
      this.setTimer(() => {
        this.askedTimers.delete(request.id);
        if (request.asked === "pending" && this.asking.includes(request)) this.unplaced(request, "unheard");
      }, ASKED_WAIT_MS),
    );
    this.deps.log.event("ask.screen_asked", { request: request.id, kind: wanted.kind === "screen" ? wanted.action.kind : wanted.confirm.kind, thread_id: threadId ?? undefined });
    this.refresh();
    return takeover;
  }

  /** Takes an allowed request up in its turn, or null when it was let go meanwhile. */
  private start(request: Request): Stop | null {
    const at = this.allowed.indexOf(request);
    if (at < 0 || this.quitting) return null;
    this.allowed.splice(at, 1);
    const stop: Stop = { stopped: false, restoring: false };
    this.running = { request, stop };
    this.clearDone();
    this.refresh();
    return stop;
  }

  /** One confirmed step: pressed at most once, by the act host, after the journal has that it starts. */
  private async runFinal(request: Request, confirm: ActConfirm): Promise<void> {
    const stop = this.start(request);
    if (!stop) return;
    const ended = await this.deps.act.confirmed(confirm, request.conversationId, () => !this.quitting && this.deps.journal.begin(request.id, request.conversationId), () => stop.stopped || this.quitting);
    this.running = null;
    const outcome: ActScreenOutcome = { id: request.id, outcome: ended.outcome, did: ended.did };
    this.deps.journal.end(request.conversationId, outcome);
    if (this.quitting) return;
    this.keepFor(request.conversationId, outcome);
    this.finish({ kind: "done", id: request.id, threadId: request.threadId, line: request.line, outcome: ended.outcome, action: confirm.kind, label: confirm.label, ...(ended.code ? { why: ended.code } : {}) }, ended.outcome === "done" ? MINI_DONE_MS : CHECK_MS);
    this.refresh();
  }

  private finish(view: Extract<MiniView, { kind: "done" }>, ms: number): void {
    this.done = { view, timer: this.setTimer(() => this.clearDone(true), ms) };
  }

  private async runStep(request: Request, action: ScreenAction): Promise<void> {
    const stop = this.start(request);
    if (!stop) return;
    const started = Date.now();
    let outcome: StepOutcome;
    // Its own `화면 쓰는 중 · 멈추기` must stand before anything moves, whichever request ran before it.
    if (!(await this.deps.miniShowing(request.id, SHOWING_WAIT_MS))) {
      outcome = { outcome: "failed", did: "failed (mini_unavailable): the screen mini that stops the step could not show; nothing was done", restored: true, refocused: 0, code: "mini_unavailable" };
    } else {
      try {
        outcome = await this.deps.run(action, stop);
      } catch (error) {
        // A code from a fixed set, never an error's own words.
        const code = isRecord(error) && typeof error.code === "string" ? error.code : "unknown";
        outcome = { outcome: stop.stopped ? "stopped" : "failed", did: `failed (${code})`, restored: false, refocused: 0, code };
      }
    }
    this.running = null;
    if (this.quitting) return;
    this.deps.log.event("ask.screen_ran", { request: request.id, outcome: outcome.outcome, restored: outcome.restored, refocused: outcome.refocused, elapsed_ms: Date.now() - started, ...(outcome.code ? { code: outcome.code } : {}), ...(outcome.check ? { check: outcome.check } : {}) });
    this.keepFor(request.conversationId, { id: request.id, outcome: outcome.outcome, did: outcome.restored ? outcome.did : `${outcome.did}; the window in front or the pointer could not be put back` });
    this.finish({ kind: "done", id: request.id, threadId: request.threadId, line: request.line, outcome: outcome.outcome, action: action.kind, label: action.label }, MINI_DONE_MS);
    this.refresh();
  }

  private keepFor(conversationId: string, outcome: ActScreenOutcome): void {
    const before = this.outcomes.get(conversationId);
    if (before && before.id !== outcome.id) this.deps.journal.told(before.id);
    this.outcomes.delete(conversationId);
    this.outcomes.set(conversationId, outcome);
    while (this.outcomes.size > MAX_OUTCOMES) {
      const oldest = this.outcomes.keys().next().value!;
      this.deps.log.event("ask.screen_outcome_dropped", { request: this.outcomes.get(oldest)!.id });
      this.deps.journal.told(this.outcomes.get(oldest)!.id);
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
