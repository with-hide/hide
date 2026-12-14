// Ask with a hotkey, round 2: the desktop host's app-action runner.
//
// Receives `ActRequest` from `hided` over the existing loopback host gateway
// (`POST /app-act`), resolves the target window (the window the conversation
// was asked over by default, or a named app's front window), validates refs
// against the latest read only, executes background-first ladders through
// the bundled `agent-desktop` serial runner (plus Windows MSAA/wheel
// background fallbacks), re-reads after every step to confirm the observed
// effect, and returns one structured `ActResult`.
//
// Every step goes through one runner (`attempt`): run the child with the
// act's time left, read the window again whatever the child answered, and
// judge the read with the act's own test. Physical input is never performed
// here: when every background step fails or reads unchanged, `ActHost`
// returns `needs_physical` with the reason and the exact `PhysicalAction`,
// placed from the latest read, for node `takeover` to ask permission for.

import type { LogFields } from "../../log";
import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot, type AdWindow, type AgentDesktop } from "../agentDesktop";
import { addressOf } from "../bundle";
import { pickable, type PickWindow } from "../pick";
import { stackWindows, type MacStack } from "../stack";
import type { HostCall } from "../../browserCdp";
import {
  ACT_DEADLINE_MS,
  ACT_MAX_ATTEMPTS,
  ACT_MAX_BODY_BYTES,
  ACT_MAX_READ_BYTES,
  ACT_SOCKET_MS,
  hasLineBreak,
  isActivatingKey,
  isSendControl,
  isSubmitKey,
  parseActRequest,
  valueMark,
  type ActAction,
  type ActDirection,
  type ActPhysicalReason,
  type ActRefusalCode,
  type ActRequest,
  type ActResult,
  type ActStepAttempt,
  type ActStepOutcome,
  type ActTargetSelector,
  type PhysicalAction,
  type PhysicalPoint,
} from "./contract";
import {
  buildReadView,
  centerOf,
  detectScrollChange,
  detectUiChange,
  directionToward,
  elementLabel,
  fieldValueMatches,
  detectSendEffect,
  findComposer,
  findSameNode,
  isEditable,
  isFocused,
  findMatchingNode,
  findScrollContainer,
  findScrollbar,
  fitReadView,
  heldOnOneLine,
  indexNodes,
  isNodeVisible,
  nextScrollbarValue,
  normalizeFieldValue,
  readFieldText,
  resolveTargetWindow,
  scrollAncestor,
  type PickedTarget,
} from "./ladders";
import { WIN_ACT_DEADLINE_MS, type MsaaOutcome, type WinBackgroundFallback } from "./winMsaa";

type Log = { event(name: string, fields: LogFields): void };

export type ActReader = Pick<
  AgentDesktop,
  | "actFolder"
  | "releaseActFolder"
  | "actFoldersHeld"
  | "actListWindows"
  | "actSnapshot"
  | "actSetValue"
  | "actClear"
  | "actClick"
  | "actScroll"
  | "actScrollTo"
  | "actType"
  | "actPress"
>;

export type ActHostDeps = {
  platform: NodeJS.Platform;
  ownPid: number;
  reader: ActReader | null;
  stack: Pick<MacStack, "read"> | null;
  winFallback: WinBackgroundFallback | null;
  displays: () => readonly AdRect[];
  log: Log;
  sleep?: (ms: number) => Promise<void>;
  now?: () => number;
};

type ReadSession = {
  readId: string;
  /** The conversation whose read this is: its refs are that conversation's alone. */
  conversationId: string;
  window: PickWindow;
  homeDir: string;
  snapshot: AdSnapshot;
  view: ReturnType<typeof buildReadView>;
  nodesByRef: Map<string, AdNode>;
};

type Classified = { outcome: Exclude<ActStepOutcome, "verified" | "unchanged">; detail: string };

/** One background step's answer: what the read after it observed (null: nothing), that read, and the child's error if it had one. */
type Attempted = { observed: string | null; after: ReadSession; error: Classified | null };

const MAX_QUEUE = 8;
/** One agent-desktop step's own cap (its verbs' deadline). */
const STEP_MS = 4_000;
/** What a child may run past its own deadline before it is ended (`CHILD_SLACK_MS` in agentDesktop.ts). */
const CHILD_RESERVE_MS = 2_000;
/** Too little time to start one more child. */
const MIN_STEP_MS = 300;
/** Re-read poll delays after an action (report-round3-actions.md: immediate, 100, 250, 500 ms, capped at 3 s). */
const VERIFY_POLL_DELAYS_MS = [0, 100, 250, 500] as const;
const VERIFY_BUDGET_MS = 3_000;
const DEFAULT_SCROLL_AMOUNT = 3;
/** How many times one scroll rung repeats while the list moves and the element is still out of view. */
const MAX_SCROLL_REPEATS = 6;
/** Act state folders left by failed removals past which no new read starts (principle 15). */
const MAX_HELD_FOLDERS = 16;

const defaultSleep = (ms: number): Promise<void> =>
  ms <= 0 ? Promise.resolve() : new Promise((resolve) => setTimeout(resolve, ms));

function refused(code: ActRefusalCode, message: string, nextAction: string): ActResult {
  return { status: "refused", changed: false, code, message, nextAction };
}

/** The system refused the reader: nothing was done, and no later step can do better. */
class PermissionDenied extends Error {}

/** A Windows fallback's answer other than success, as a step error. */
class StepFailure extends Error {
  constructor(readonly classified: Classified) {
    super(classified.detail);
  }
}

function classifyError(error: unknown): Classified & { timedOut: boolean } {
  if (error instanceof StepFailure) return { ...error.classified, timedOut: false };
  if (error instanceof AgentDesktopError) {
    if (error.code === "ACTION_NOT_SUPPORTED") return { outcome: "unsupported", detail: error.code, timedOut: false };
    if (error.code === "POLICY_DENIED") return { outcome: "denied", detail: error.code, timedOut: false };
    return { outcome: "failed", detail: error.code, timedOut: error.code === "timed_out" };
  }
  return { outcome: "failed", detail: error instanceof Error ? error.message : "unknown", timedOut: false };
}

const isPermission = (error: unknown): boolean =>
  error instanceof PermissionDenied || (error instanceof AgentDesktopError && (error.reason === "permission" || error.code === "PERM_DENIED"));

/**
 * The field's value mark for a screen step (`valueMark`), none when the field is not in the read (review S2).
 * agent-desktop leaves an empty field's value out, so a field with no value reads as empty here; one whose typing then
 * never reads back stops the step after its first part (`runScreenStep`).
 */
function markOf(field: AdNode | null | undefined): { valueMark?: string } {
  // The same text the act reads and verifies a field by (`readFieldText`): a rich editor's draft is its text (review S2).
  return field ? { valueMark: valueMark(readFieldText(field)) } : {};
}

function physicalReasonFrom(attempts: readonly ActStepAttempt[]): ActPhysicalReason {
  if (attempts.some((a) => a.outcome === "denied")) return "policy_denied";
  if (attempts.some((a) => a.outcome === "unchanged")) return "unchanged_after_background";
  return "no_background_action";
}

/** What an attempt is recorded as: verified, the child's error, or a success the read did not show. */
function attemptOf(step: string, attempted: Attempted, unchanged: string): ActStepAttempt {
  if (attempted.observed) return { step, outcome: "verified", ...(attempted.error ? { detail: `applied despite ${attempted.error.detail}` } : {}) };
  if (attempted.error) return { step, outcome: attempted.error.outcome, detail: attempted.error.detail };
  return { step, outcome: "unchanged", detail: unchanged };
}

const gone = (): ActResult => refused("element_not_found", "The element is no longer in the window", "Run `hide app read` and act on a fresh ref");

export class ActHost {
  /** The running act's default window, deadline and whether it started a step that acts: acts run one at a time (`queue`). */
  private picked: PickedTarget | null = null;
  private deadline = 0;
  private acted = false;
  private latestRead: ReadSession | null = null;
  private readSeq = 0;
  private queue: Promise<unknown> = Promise.resolve();
  private waiting = 0;
  private stopped = false;
  private readonly sleep: (ms: number) => Promise<void>;
  private readonly now: () => number;

  constructor(private readonly deps: ActHostDeps) {
    this.sleep = deps.sleep ?? defaultSleep;
    this.now = deps.now ?? Date.now;
  }

  /** Latest read session's readId (for tests). */
  getLatestReadId(): string | null {
    return this.latestRead?.readId ?? null;
  }

  /**
   * Refuses what waits, ends the Windows helpers and hands the latest read's
   * folder back; the reader's own stop, which the quit runs after this one,
   * waits for its children and removes every folder it owns.
   */
  async stop(): Promise<void> {
    this.stopped = true;
    const held = this.latestRead;
    this.latestRead = null;
    if (held && this.deps.reader) this.deps.reader.releaseActFolder(held.homeDir);
    await this.deps.winFallback?.stop();
  }

  /**
   * Runs `job` in this host's one queue, after every act call queued before
   * it and before any queued after (`../physical/`): a screen step the
   * operator allowed never runs beside a background step, and a `hide app
   * read` sent meanwhile answers once it ended.
   */
  exclusive<T>(job: () => Promise<T>): Promise<T> {
    const turn = this.queue.then(job);
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  /** Entry point of the `POST /app-act` host call (`actHostCall`). */
  async handle(raw: unknown): Promise<ActResult> {
    const request = parseActRequest(raw);
    if (!request) {
      return refused("invalid_request", "Invalid app act request", "Check the command arguments and retry");
    }
    if (this.stopped) {
      return refused("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    }
    if ((this.deps.platform !== "darwin" && this.deps.platform !== "win32") || !this.deps.reader) {
      return refused("unsupported_os", "App actions are supported on macOS and Windows only", "See docs/INSTALL.md for system support");
    }
    if (request.action.kind === "press" && isSubmitKey(request.action.key)) {
      return refused(
        "use_submit",
        "Return/Enter submits a message or form and cannot be sent via press",
        "Use `hide app submit` only when the operator's latest message explicitly asked to send",
      );
    }
    // A line break in `type` is a Return keystroke, which sends in a chat: text with line breaks is written with `fill`.
    if (request.action.kind === "type" && hasLineBreak(request.action.text)) {
      return refused("use_fill", "Typed text cannot hold a line break, which the app reads as Return", "Use `hide app fill <ref> <text>`, which keeps line breaks in the field");
    }
    if (this.waiting >= MAX_QUEUE) {
      return refused("busy", "Too many app actions are already queued", "Wait for the current app action to finish and retry");
    }
    // The act's time runs from here, its wait behind earlier acts included, so `hided`'s wait always sees the answer.
    const accepted = this.now();
    const deadline = accepted + ACT_DEADLINE_MS;
    this.waiting += 1;
    const turn = this.queue.then(async (): Promise<ActResult> => {
      this.waiting -= 1;
      const result = await this.run(request, deadline);
      this.logOutcome(request, result, this.now() - accepted);
      return result;
    });
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  private async run(request: ActRequest, deadline: number): Promise<ActResult> {
    if (this.stopped) {
      return refused("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
    }
    this.picked = request.picked ?? null;
    this.deadline = deadline;
    this.acted = false;
    if (!this.timeFor()) {
      return refused("timed_out", "App action waited too long behind earlier ones and did nothing", "Run the command again");
    }
    if (this.deps.reader!.actFoldersHeld() >= MAX_HELD_FOLDERS) {
      return refused("read_failed", "Hide could not clean up its earlier reads of this window", "Quit and reopen the Hide desktop app, then retry");
    }
    try {
      const result = await this.execute(request);
      return "attempts" in result ? { ...result, attempts: result.attempts.slice(0, ACT_MAX_ATTEMPTS) } : result;
    } catch (error) {
      if (isPermission(error)) return this.permissionRefusal();
      const classified = classifyError(error);
      // A step that may have acted and could not be read after: what it did is unknown, so it is never retried blind.
      if (this.acted) {
        return refused(
          "unconfirmed",
          `App action ran but its result could not be read (${classified.detail})`,
          "Run `hide app read` and check what changed before acting again; never send twice",
        );
      }
      return classified.timedOut
        ? refused("timed_out", "App action exceeded its time limit before it acted", "Run `hide app read` to check the window's current state")
        : refused("read_failed", `App action failed before it acted (${classified.detail})`, "Run `hide app read` and retry");
    }
  }

  private permissionRefusal(): ActResult {
    return this.deps.platform === "darwin"
      ? refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings")
      : refused("permission_denied", "The system refused Hide access to the window", "Run Hide as the same user as the app and retry");
  }

  private logOutcome(request: ActRequest, result: ActResult, elapsedMs: number): void {
    const base: LogFields = {
      conversation_id: request.conversationId,
      action: request.action.kind,
      status: result.status,
      changed: result.changed,
      elapsed_ms: elapsedMs,
    };
    if (request.threadId !== undefined) base.thread_id = request.threadId;
    if (result.status === "ok") {
      base.via = result.via;
      base.attempts = result.attempts.length;
    } else if (result.status === "needs_physical") {
      base.reason = result.reason;
      base.physical_kind = result.physical.kind;
      base.attempts = result.attempts.length;
    } else {
      base.code = result.code;
    }
    this.deps.log.event(request.action.kind === "submit" ? "ask.act_submit" : "ask.act", base);
  }

  /** Whether one more child fits in the act's time left. */
  private timeFor(): boolean {
    return this.deadline - this.now() - CHILD_RESERVE_MS >= MIN_STEP_MS;
  }

  /**
   * What the next agent-desktop child may take: the act's time left, less
   * the child's own slack, at most one step's; with too little left the act
   * ends before starting it, so no child outlives the act (principle 15) and
   * `hided`'s 18 s wait sees the answer.
   */
  private stepMs(): number {
    const left = this.deadline - this.now() - CHILD_RESERVE_MS;
    if (left < MIN_STEP_MS) throw new AgentDesktopError("read", "timed_out");
    return Math.min(left, STEP_MS);
  }

  /** Whether a Windows PowerShell fallback (`WIN_ACT_DEADLINE_MS`) and the read after it fit in the act's time left. */
  private fallbackFits(): boolean {
    return this.deadline - this.now() >= WIN_ACT_DEADLINE_MS + CHILD_RESERVE_MS + MIN_STEP_MS;
  }

  private unit(): "point" | "pixel" {
    return this.deps.platform === "win32" ? "pixel" : "point";
  }

  private nextReadFolder(): { readId: string; homeDir: string } {
    this.readSeq += 1;
    return { readId: `r-${this.readSeq}`, homeDir: this.deps.reader!.actFolder(this.readSeq) };
  }

  private installRead(next: ReadSession): void {
    const previous = this.latestRead;
    this.latestRead = next;
    if (previous && previous.homeDir !== next.homeDir) {
      this.deps.reader!.releaseActFolder(previous.homeDir);
    }
  }

  /** The pickable windows, front to back when the order is known (Windows lists that way; macOS needs its stack read). */
  private async listStackedWindows(homeDir: string): Promise<{ windows: PickWindow[]; ordered: boolean }> {
    const [listed, stack] = await Promise.all([
      this.deps.reader!.actListWindows(homeDir, this.stepMs()),
      this.deps.stack ? this.deps.stack.read().catch(() => null) : Promise.resolve(null),
    ]);
    const ordered = this.deps.platform === "win32" || stack !== null;
    return { windows: stackWindows(pickable(listed as readonly AdWindow[], this.deps.ownPid), stack), ordered };
  }

  /** Takes a fresh snapshot of `window` into a new state folder and installs it as `latestRead`. */
  private async readWindow(window: PickWindow, conversationId: string): Promise<ReadSession> {
    const { readId, homeDir } = this.nextReadFolder();
    try {
      const snapshot = await this.deps.reader!.actSnapshot(window.id, homeDir, this.stepMs());
      const view = fitReadView(
        buildReadView({ readId, readAt: this.now(), unit: this.unit(), window, snapshot, displays: this.deps.displays() }),
        ACT_MAX_READ_BYTES,
      );
      const session: ReadSession = { readId, conversationId, window, homeDir, snapshot, view, nodesByRef: indexNodes(snapshot.tree) };
      this.installRead(session);
      return session;
    } catch (error) {
      this.deps.reader!.releaseActFolder(homeDir);
      throw error;
    }
  }

  /** Resolves the target window by selector or the conversation's picked window, or refuses. */
  private async resolveWindow(selector: ActTargetSelector | undefined): Promise<{ window: PickWindow } | { refusal: ActResult }> {
    const { homeDir } = this.nextReadFolder();
    let listed: { windows: PickWindow[]; ordered: boolean };
    try {
      listed = await this.listStackedWindows(homeDir);
    } finally {
      this.deps.reader!.releaseActFolder(homeDir);
    }
    const resolved = resolveTargetWindow(listed.windows, listed.ordered, selector, this.picked);
    if ("window" in resolved) return resolved;
    switch (resolved.code) {
      case "no_target":
        return { refusal: refused("no_target", "No app window was picked for this conversation", "Pass `--app <name>` or ask over an app with the hotkey first") };
      case "app_not_found":
        return {
          refusal: refused(
            "app_not_found",
            "No open window belongs to an app of that exact name",
            resolved.apps.length > 0 ? `Pass one of the open apps' names exactly: ${resolved.apps.join(", ")}` : "Open the app and retry",
          ),
        };
      case "ambiguous_target":
        return {
          refusal: refused(
            "ambiguous_target",
            "More than one window matches and which is in front is unknown",
            `Pass \`--window <id>\` for one of: ${resolved.candidates.map((c) => `${c.id} (${c.app}: ${JSON.stringify(c.title)})`).join(", ")}`,
          ),
        };
      case "window_not_found":
        return {
          refusal: refused(
            "window_not_found",
            selector?.windowId ? "That window is no longer open" : "The window this conversation was asked over is no longer open",
            "Ask over the window again with the hotkey, or pass `--app <name>`",
          ),
        };
    }
  }

  /**
   * Resolves a ref against the latest read, refusing a ref of an older read,
   * of another conversation's read or of another window than the one named
   * (A2): an agent never acts on an outdated or someone else's read.
   */
  private async requireLatestRef(
    ref: string,
    request: ActRequest,
  ): Promise<{ session: ReadSession; node: AdNode } | { refusal: ActResult }> {
    const current = this.latestRead;
    const stale = refused("stale_ref", "Element ref is not from this conversation's latest read", "Run `hide app read` to get fresh element refs");
    if (!current || current.conversationId !== request.conversationId) return { refusal: stale };
    const selector = request.target;
    if (selector?.windowId && selector.windowId !== current.window.id) {
      return { refusal: refused("stale_ref", "Element ref belongs to a different window", "Run `hide app read` for the target window first") };
    }
    if (selector?.app) {
      const resolved = await this.resolveWindow(selector);
      if ("refusal" in resolved) return resolved;
      if (resolved.window.id !== current.window.id) {
        return { refusal: refused("stale_ref", "Element ref belongs to a different window than the named app", "Run `hide app read --app <name>` first") };
      }
    }
    const node = current.nodesByRef.get(ref);
    return node ? { session: current, node } : { refusal: stale };
  }

  /**
   * Reads the target now for a ref-less action (`scroll <dir>`, `type`,
   * `press`, `submit`): the window may have changed since the agent's last
   * read, and the change check compares against this read.
   */
  private async baseline(request: ActRequest): Promise<{ session: ReadSession } | { refusal: ActResult }> {
    const resolved = await this.resolveWindow(request.target);
    if ("refusal" in resolved) return resolved;
    return { session: await this.readWindow(resolved.window, request.conversationId) };
  }

  /**
   * Re-reads `window` across bounded poll intervals until `judge` observes
   * the expected effect, the verification budget ends, or no read fits in
   * the act's time left (report-round3-actions.md). The first read always
   * runs: without it the step's result is unknown, and the act ends
   * `unconfirmed`.
   */
  private async pollVerify(window: PickWindow, conversationId: string, judge: (after: ReadSession) => string | null): Promise<{ observed: string | null; after: ReadSession }> {
    const pollEnd = Math.min(this.deadline, this.now() + VERIFY_BUDGET_MS);
    let last: ReadSession | null = null;
    for (const wait of VERIFY_POLL_DELAYS_MS) {
      if (last) {
        if (this.now() + wait >= pollEnd || !this.timeFor()) break;
        await this.sleep(wait);
        if (!this.timeFor()) break;
      }
      last = await this.readWindow(window, conversationId);
      const observed = judge(last);
      if (observed !== null) return { observed, after: last };
    }
    return { observed: null, after: last! };
  }

  /**
   * The one step runner: runs `run` with the act's time left, then reads the
   * window again whatever it answered (an agent-desktop error can come after
   * the effect, report-round3-actions.md), and judges that read.
   */
  private async attempt(run: (ms: number) => Promise<unknown>, window: PickWindow, conversationId: string, judge: (after: ReadSession) => string | null): Promise<Attempted> {
    const ms = this.stepMs();
    const actedBefore = this.acted;
    this.acted = true;
    let error: Classified | null = null;
    try {
      await run(ms);
    } catch (caught) {
      if (isPermission(caught)) throw new PermissionDenied();
      // Its time ran out while it waited behind a pick's reads: it never started, so this step did nothing.
      if (caught instanceof AgentDesktopError && caught.code === "not_started") {
        this.acted = actedBefore;
        throw new AgentDesktopError("read", "timed_out");
      }
      const { outcome, detail } = classifyError(caught);
      error = { outcome, detail };
    }
    const verified = await this.pollVerify(window, conversationId, judge);
    return { ...verified, error };
  }

  /** A Windows MSAA write as a step: anything but `ok` is the step's error. */
  private msaaRun(windowId: string, bounds: AdRect, text: string): (ms: number) => Promise<void> {
    return async () => {
      const outcome: MsaaOutcome = await this.deps.winFallback!.setMsaaValue(windowId, bounds, text);
      if (outcome !== "ok") throw new StepFailure({ outcome: outcome === "no_match" ? "unsupported" : "failed", detail: outcome });
    };
  }

  private ok(via: string, changed: boolean, observed: string, attempts: ActStepAttempt[], after: ReadSession): ActResult {
    return { status: "ok", changed, via, observed, attempts, read: after.view };
  }

  private needsPhysical(message: string, attempts: ActStepAttempt[], physical: PhysicalAction, after: ReadSession, reason = physicalReasonFrom(attempts)): ActResult {
    return { status: "needs_physical", changed: false, reason, message, attempts, physical, read: after.view };
  }

  /** Where `node` is in the latest read `after`: its fresh ref and its center, or null when it is gone or has no place. */
  private locate(after: ReadSession, node: AdNode): { ref?: string; point: PhysicalPoint } | null {
    const matched = findSameNode(after.snapshot.tree, node);
    if (!matched?.bounds) return null;
    return { ...(matched.ref_id ? { ref: matched.ref_id } : {}), point: centerOf(matched.bounds, this.unit()) };
  }

  private window(after: ReadSession) {
    // The title whole, as the window has it, for a screen step to tell the same conversation (the read's is cut).
    const address = addressOf(after.snapshot.tree);
    return { app: after.window.app_name, windowId: after.window.id, windowTitle: after.window.title, ...(address ? { address } : {}) };
  }

  private async execute(request: ActRequest): Promise<ActResult> {
    const { action } = request;
    switch (action.kind) {
      case "read":
        return this.runRead(request);
      case "fill":
        return this.runFill(action.ref, action.text, request);
      case "click":
        return this.runClick(action.ref, request);
      case "scroll":
        return this.runScroll(action, request);
      case "type":
        return this.runType(action.text, action.ref, request);
      case "press":
        return this.runPress(action.key, action.ref, request);
      case "submit":
        return this.runSubmit(action.ref, request);
    }
  }

  // --- read -------------------------------------------------------------------

  private async runRead(request: ActRequest): Promise<ActResult> {
    const base = await this.baseline(request);
    if ("refusal" in base) return base.refusal;
    const { view } = base.session;
    return this.ok("read", false, `read ${view.pieces.length} pieces and ${view.elements.length} elements`, [{ step: "read", outcome: "verified" }], base.session);
  }

  // --- fill ladder: set-value -> Windows MSAA accValue -> needs_physical ------

  private async runFill(ref: string, text: string, request: ActRequest): Promise<ActResult> {
    const found = await this.requireLatestRef(ref, request);
    if ("refusal" in found) return found.refusal;
    const { session, node } = found;
    const { window } = session;
    const id = request.conversationId;
    const attempts: ActStepAttempt[] = [];
    // The field must still be there and hold exactly the text: a field gone is never an empty one.
    const judge = (after: ReadSession): string | null => {
      const matched = findSameNode(after.snapshot.tree, node);
      if (!matched) return null;
      const held = readFieldText(matched);
      if (fieldValueMatches(held, text)) return "field value verified";
      return heldOnOneLine(held, text) ? "field value verified on one line: the field keeps no line breaks" : null;
    };
    const changed = !fieldValueMatches(readFieldText(node), text);

    const step1 = text === "" ? "clear" : "set_value";
    const first = await this.attempt(
      (ms) => (text === "" ? this.deps.reader!.actClear(ref, session.homeDir, ms) : this.deps.reader!.actSetValue(ref, text, session.homeDir, ms)),
      window,
      id,
      judge,
    );
    attempts.push(attemptOf(step1, first, "reported success but the read after showed the old value"));
    if (first.observed) return this.ok(step1, changed, first.observed, attempts, first.after);
    let after = first.after;

    // A `clear` that left text: an explicit empty set-value on the fresh ref, only on the same field told apart for sure.
    const fresh = findSameNode(after.snapshot.tree, node);
    if (text === "" && fresh?.ref_id && this.timeFor()) {
      const homeDir = after.homeDir;
      const second = await this.attempt((ms) => this.deps.reader!.actSetValue(fresh.ref_id!, "", homeDir, ms), window, id, judge);
      attempts.push(attemptOf("set_value_empty", second, "reported success but the field still holds text"));
      if (second.observed) return this.ok("set_value_empty", changed, second.observed, attempts, second.after);
      after = second.after;
    }

    // Windows: MSAA IAccessible.accValue for apps that ignore UIA (KakaoTalk), at the field's place in the latest read.
    const latest = findSameNode(after.snapshot.tree, node);
    if (this.deps.platform === "win32" && this.deps.winFallback && latest?.bounds && this.fallbackFits()) {
      const msaa = await this.attempt(this.msaaRun(window.id, latest.bounds, text), window, id, judge);
      attempts.push(attemptOf("msaa_value", msaa, "value unchanged after MSAA write"));
      if (msaa.observed) return this.ok("msaa_value", changed, msaa.observed, attempts, msaa.after);
      after = msaa.after;
    }

    const at = this.locate(after, node);
    if (!at) return gone();
    return this.needsPhysical(
      "Background value write did not update the field; physical keyboard input is needed",
      attempts,
      { kind: "fill", ...this.window(after), ...at, label: elementLabel(node, "input field"), text, ...markOf(findMatchingNode(after.snapshot.tree, node)) },
      after,
    );
  }

  // --- click ladder: accessibility press -> needs_physical --------------------

  private async runClick(ref: string, request: ActRequest): Promise<ActResult> {
    const found = await this.requireLatestRef(ref, request);
    if ("refusal" in found) return found.refusal;
    const { session, node } = found;
    if (isSendControl(node.name, node.description)) {
      return refused("use_submit", "This control sends; sending is `hide app submit` alone", "Use `hide app submit <ref>` only when the operator's latest message explicitly asked to send");
    }
    const before = { tree: session.snapshot.tree, view: session.view };
    const pressed = await this.attempt(
      (ms) => this.deps.reader!.actClick(ref, session.homeDir, ms),
      session.window,
      request.conversationId,
      (after) => detectUiChange(before, { tree: after.snapshot.tree, view: after.view }, node),
    );
    const attempts = [attemptOf("ax_press", pressed, "reported success but nothing around the element changed")];
    if (pressed.observed) return this.ok("ax_press", true, pressed.observed, attempts, pressed.after);
    const at = this.locate(pressed.after, node);
    if (!at) return gone();
    // A box that has the focus now was the click's whole effect when it already had it before.
    const now = findMatchingNode(pressed.after.snapshot.tree, node);
    if (now && isEditable(now) && isFocused(now)) {
      attempts[0] = { step: "ax_press", outcome: "verified", detail: "the field has the focus" };
      return this.ok("ax_press", false, "the field has the focus", attempts, pressed.after);
    }
    return this.needsPhysical(
      "Background accessibility press did not activate the element; physical click is needed",
      attempts,
      { kind: "click", ...this.window(pressed.after), ...at, label: elementLabel(node, "button") },
      pressed.after,
    );
  }

  // --- scroll ladder: scroll-to -> scroll container -> scrollbar value -> win wheel -> needs_physical

  private async runScroll(action: Extract<ActAction, { kind: "scroll" }>, request: ActRequest): Promise<ActResult> {
    const amount = action.amount ?? DEFAULT_SCROLL_AMOUNT;
    const id = request.conversationId;
    const attempts: ActStepAttempt[] = [];
    let current: ReadSession;
    let direction: ActDirection;
    let target: AdNode | undefined;
    // The container being scrolled, matched again in each read: what "moved" and "in view" are judged inside.
    let container: AdNode | null;

    if (action.ref) {
      const found = await this.requireLatestRef(action.ref, request);
      if ("refusal" in found) return found.refusal;
      current = found.session;
      target = found.node;
      container = scrollAncestor(current.snapshot.tree, target);
      const first = current;
      // Rung 1: scroll-to-visible (AXScrollToVisible / UIA ScrollItemPattern), judged by the element being in view.
      const scrolled = await this.attempt((ms) => this.deps.reader!.actScrollTo(action.ref!, first.homeDir, ms), first.window, id, (after) => this.inView(after, target!, container));
      attempts.push(attemptOf("scroll_to", scrolled, "the element is still out of view"));
      if (scrolled.observed) {
        const moved = detectScrollChange(first.snapshot.tree, scrolled.after.snapshot.tree, container ?? undefined) !== null;
        return this.ok("scroll_to", moved || this.inView(first, target, container) === null, scrolled.observed, attempts, scrolled.after);
      }
      current = scrolled.after;
      const matchedTarget = findMatchingNode(current.snapshot.tree, target);
      container = (container && findMatchingNode(current.snapshot.tree, container)) ?? findScrollContainer(current.snapshot.tree);
      direction = directionToward(matchedTarget?.bounds, container?.bounds ?? current.window.bounds);
    } else {
      const base = await this.baseline(request);
      if ("refusal" in base) return base.refusal;
      current = base.session;
      container = findScrollContainer(current.snapshot.tree);
      direction = action.direction!;
    }
    // A screen step scrolls the whole window only when no list stood there from the start; one that went meanwhile is gone (review S9).
    const listed = container !== null;

    // Each rung moves the container; scrolling to an element repeats a rung while the list moves and the element is still out of view.
    const rungs: { step: string; run: (at: ReadSession, box: AdNode | null) => ((ms: number) => Promise<unknown>) | null }[] = [
      {
        step: "scroll_container",
        run: (at, box) => (box?.ref_id ? (ms) => this.deps.reader!.actScroll(box.ref_id!, direction, amount, at.homeDir, ms) : null),
      },
      {
        // The container's own scroll bar value, which scrolls Mac KakaoTalk in the background when scroll-to-visible fails.
        step: "scrollbar_value",
        run: (at, box) => {
          const bar = findScrollbar(at.snapshot.tree, box ?? at.snapshot.tree, direction);
          const next = bar?.ref_id ? nextScrollbarValue(bar.value, direction, amount) : null;
          return bar?.ref_id && next !== null ? (ms) => this.deps.reader!.actSetValue(bar.ref_id!, next, at.homeDir, ms) : null;
        },
      },
    ];
    if (this.deps.platform === "win32" && this.deps.winFallback) {
      // Windows: a background WM_MOUSEWHEEL / WM_MOUSEHWHEEL at the container's place.
      rungs.push({
        step: "win_wheel",
        run: (at, box) =>
          this.fallbackFits()
            ? async () => {
                if (!(await this.deps.winFallback!.postWheel(at.window.id, centerOf(box?.bounds ?? at.window.bounds, this.unit()), direction, amount))) {
                  throw new StepFailure({ outcome: "failed", detail: "post_message_failed" });
                }
              }
            : null,
      });
    }

    for (const rung of rungs) {
      let moves = 0;
      let last: Attempted | null = null;
      for (let repeat = 0; repeat < (target ? MAX_SCROLL_REPEATS : 1) && this.timeFor(); repeat += 1) {
        const run = rung.run(current, container);
        if (!run) break;
        const before = current;
        const box = container;
        const attempted = await this.attempt(run, before.window, id, (after) =>
          target ? this.inView(after, target, box) : detectScrollChange(before.snapshot.tree, after.snapshot.tree, box ?? undefined),
        );
        last = attempted;
        current = attempted.after;
        container = box ? findMatchingNode(current.snapshot.tree, box) ?? null : null;
        if (attempted.observed) {
          attempts.push({ ...attemptOf(rung.step, attempted, ""), ...(moves > 0 ? { detail: `in view after ${moves + 1} moves` } : {}) });
          return this.ok(rung.step, true, attempted.observed, attempts, current);
        }
        if (!target || attempted.error || detectScrollChange(before.snapshot.tree, current.snapshot.tree, box ?? undefined) === null) break;
        moves += 1;
      }
      if (last) {
        attempts.push(
          moves > 0 && !last.error
            ? { step: rung.step, outcome: "unchanged", detail: `the list moved ${moves} times and the element is still out of view` }
            : attemptOf(rung.step, last, "the read after showed no movement"),
        );
      }
    }

    if (listed && !container) return gone();
    const reason: ActPhysicalReason = attempts.length === 0 ? "no_scrollable_container" : physicalReasonFrom(attempts);
    return this.needsPhysical(
      "Background scroll did not bring the view where it was asked; physical wheel scroll is needed",
      attempts,
      {
        kind: "scroll",
        ...this.window(current),
        ...(container?.ref_id ? { ref: container.ref_id } : {}),
        label: elementLabel(container ?? target, `${direction} scroll`),
        point: centerOf(container?.bounds ?? current.window.bounds, this.unit()),
        direction,
        amount,
        ...(container ? {} : { whole: true as const }),
      },
      current,
      reason,
    );
  }

  /** Whether `target` is in view in `after`: inside the window and inside its scroll container (both as read now). */
  private inView(after: ReadSession, target: AdNode, container: AdNode | null): string | null {
    const matched = findMatchingNode(after.snapshot.tree, target);
    if (!matched || !isNodeVisible(matched, after.window.bounds)) return null;
    const box = container ? findMatchingNode(after.snapshot.tree, container) : undefined;
    if (container && (!box?.bounds || !isNodeVisible(matched, box.bounds))) return null;
    return "element is in view";
  }

  // --- type ladder: headless type -> set-value append -> Windows MSAA -> needs_physical

  private async runType(text: string, ref: string | undefined, request: ActRequest): Promise<ActResult> {
    let session: ReadSession;
    let node: AdNode;
    let targetRef: string;
    if (ref) {
      const found = await this.requireLatestRef(ref, request);
      if ("refusal" in found) return found.refusal;
      ({ session, node } = found);
      targetRef = ref;
    } else {
      const base = await this.baseline(request);
      if ("refusal" in base) return base.refusal;
      session = base.session;
      const composer = findComposer(session.snapshot.tree, session.window.bounds);
      if (!composer?.ref_id) {
        return refused("element_not_found", "No focused or writable input field found in the window", "Run `hide app read` and pass `--ref <@ref>`");
      }
      node = composer;
      targetRef = composer.ref_id;
    }
    const { window } = session;
    const id = request.conversationId;
    const beforeText = normalizeFieldValue(readFieldText(node));
    const typed = normalizeFieldValue(text);
    const attempts: ActStepAttempt[] = [];
    const fieldText = (after: ReadSession): string | null => {
      const matched = findSameNode(after.snapshot.tree, node);
      return matched ? normalizeFieldValue(readFieldText(matched)) : null;
    };

    const first = await this.attempt((ms) => this.deps.reader!.actType(targetRef, text, session.homeDir, ms), window, id, (after) => {
      const now = fieldText(after);
      return now !== null && now !== beforeText && now.includes(typed) ? "typed text verified" : null;
    });
    attempts.push(attemptOf("type_text", first, "reported success but the field did not change"));
    if (first.observed) return this.ok("type_text", true, first.observed, attempts, first.after);
    let after = first.after;

    // What the field holds now: only an untouched field is written whole; anything else (part of the text typed, the operator's own edit) is kept.
    const now = fieldText(after);
    if (now === null) return gone();
    if (now !== beforeText) {
      return refused("unconfirmed", "The field changed while typing and does not hold the text", "Run `hide app read` and check the field before writing more");
    }
    const combined = `${now}${text}`;
    const judge = (next: ReadSession): string | null => {
      const matched = findSameNode(next.snapshot.tree, node);
      return matched && fieldValueMatches(readFieldText(matched), combined) ? "field value updated" : null;
    };
    const fresh = findSameNode(after.snapshot.tree, node);
    if (fresh?.ref_id && this.timeFor()) {
      const homeDir = after.homeDir;
      const set = await this.attempt((ms) => this.deps.reader!.actSetValue(fresh.ref_id!, combined, homeDir, ms), window, id, judge);
      attempts.push(attemptOf("set_value", set, "reported success but the field did not change"));
      if (set.observed) return this.ok("set_value", true, set.observed, attempts, set.after);
      after = set.after;
    }

    // Each write over the whole field goes only while the field still holds what that write was built on (review S7).
    const latest = findSameNode(after.snapshot.tree, node);
    if (latest && normalizeFieldValue(readFieldText(latest)) !== now) {
      return refused("unconfirmed", "The field changed while writing and does not hold the text", "Run `hide app read` and check the field before writing more");
    }
    if (this.deps.platform === "win32" && this.deps.winFallback && latest?.bounds && this.fallbackFits()) {
      const msaa = await this.attempt(this.msaaRun(window.id, latest.bounds, combined), window, id, judge);
      attempts.push(attemptOf("msaa_value", msaa, "value unchanged after MSAA write"));
      if (msaa.observed) return this.ok("msaa_value", true, msaa.observed, attempts, msaa.after);
      after = msaa.after;
    }

    const at = this.locate(after, node);
    if (!at) return gone();
    return this.needsPhysical(
      "Background typing did not update the field; physical keyboard input is needed",
      attempts,
      { kind: "type", ...this.window(after), ...at, label: elementLabel(node, "input field"), text, ...markOf(findMatchingNode(after.snapshot.tree, node)) },
      after,
    );
  }

  // --- press (non-submit keys only) -------------------------------------------

  private async runPress(key: string, ref: string | undefined, request: ActRequest): Promise<ActResult> {
    let session: ReadSession;
    let node: AdNode | undefined;
    if (ref) {
      const found = await this.requireLatestRef(ref, request);
      if ("refusal" in found) return found.refusal;
      ({ session, node } = found);
    } else {
      const base = await this.baseline(request);
      if ("refusal" in base) return base.refusal;
      session = base.session;
      // A key goes to what has the focus: its change is the key's effect.
      node = session.view.focus ? session.nodesByRef.get(session.view.focus.ref) : undefined;
    }
    if (node && isActivatingKey(key) && isSendControl(node.name, node.description)) {
      return refused("use_submit", "That key presses a control that sends; sending is `hide app submit` alone", "Use `hide app submit <ref>` only when the operator's latest message explicitly asked to send");
    }
    const before = { tree: session.snapshot.tree, view: session.view };
    const pressed = await this.attempt(
      (ms) => this.deps.reader!.actPress(key, session.homeDir, { windowId: session.window.id }, ms),
      session.window,
      request.conversationId,
      (after) => detectUiChange(before, { tree: after.snapshot.tree, view: after.view }, node),
    );
    const attempts = [attemptOf("press", pressed, "reported success but nothing the key reaches changed")];
    if (pressed.observed) return this.ok("press", true, pressed.observed, attempts, pressed.after);
    const at = node ? this.locate(pressed.after, node) : null;
    return this.needsPhysical(
      "Background key press did not take effect; physical keyboard input is needed",
      attempts,
      { kind: "press", ...this.window(pressed.after), ...(at ?? {}), label: node ? elementLabel(node, key) : key, key },
      pressed.after,
    );
  }

  // --- submit (A4: explicit send action, never retried) ------------------------

  /**
   * Sends once: by pressing the send control `ref`, or Return in the box
   * that has the focus (`ref` naming that box, or none). Return goes to the
   * focused control, so a box without the focus is refused rather than
   * pressing Return wherever the focus is. It is judged by what a sent
   * message leaves (`detectSendEffect`), never by a focus change. A send the
   * system refused outright did nothing and asks for the physical step; one
   * that ran and showed no send may have sent, so it ends `unconfirmed` and
   * is never repeated.
   */
  private async runSubmit(ref: string | undefined, request: ActRequest): Promise<ActResult> {
    let session: ReadSession;
    let control: AdNode | undefined;
    let composer: AdNode | null;
    const noSendTarget = (why: string) =>
      refused("use_send_button", why, "Pass the send button's ref to `hide app submit`, or click into the message box first and run `hide app submit` with no ref");
    if (ref) {
      const found = await this.requireLatestRef(ref, request);
      if ("refusal" in found) return found.refusal;
      session = found.session;
      if (isEditable(found.node)) {
        // The focus may have moved since the agent's read: read the window now, and press Return only while this same box has it (review N2).
        if (!isFocused(found.node)) return noSendTarget("That box does not have the focus, so Return would go elsewhere");
        session = await this.readWindow(found.session.window, request.conversationId);
        const now = findSameNode(session.snapshot.tree, found.node);
        if (!now || !isFocused(now)) return noSendTarget("That box does not have the focus now, so Return would go elsewhere");
        composer = now;
      } else {
        control = found.node;
        composer = findComposer(session.snapshot.tree, session.window.bounds);
      }
    } else {
      const base = await this.baseline(request);
      if ("refusal" in base) return base.refusal;
      session = base.session;
      composer = findComposer(session.snapshot.tree, session.window.bounds);
      if (!composer || !isFocused(composer)) return noSendTarget("No message box has the focus, so Return would go elsewhere");
    }
    const before = { tree: session.snapshot.tree, view: session.view };
    const step = control ? "submit_click" : "submit_press";
    const sent = await this.attempt(
      (ms) => (control ? this.deps.reader!.actClick(control.ref_id!, session.homeDir, ms) : this.deps.reader!.actPress("return", session.homeDir, { windowId: session.window.id }, ms)),
      session.window,
      request.conversationId,
      (after) => detectSendEffect(before, { tree: after.snapshot.tree, view: after.view }, composer, control),
    );
    const attempts = [attemptOf(step, sent, "ran but the read after showed no send")];
    if (sent.observed) return this.ok(step, true, sent.observed, attempts, sent.after);
    if (!sent.error || sent.error.outcome === "failed") {
      return refused(
        "unconfirmed",
        "The send ran but the read after it showed no send: it may or may not have gone",
        "Run `hide app read` and check whether the message went before anything else; never send twice",
      );
    }
    const at = this.locate(sent.after, control ?? composer!);
    if (control && !at) return gone();
    return this.needsPhysical(
      control ? "Background press of the send control did nothing; physical click is needed" : "Background Return did nothing; physical key press is needed",
      attempts,
      control
        ? { kind: "submit", method: "click", ...this.window(sent.after), ...at!, label: elementLabel(control, "Send") }
        : { kind: "submit", method: "press", ...this.window(sent.after), ...(at ?? {}), label: elementLabel(composer!, "Send"), key: "return" },
      sent.after,
    );
  }
}

/**
 * The host call `hide app` reaches (`ACT_PATH`), registered on every system:
 * with no act host (no reader in this package, or a system without the
 * feature) it refuses `unsupported_os`.
 */
export function actHostCall(act: () => ActHost | null): HostCall {
  return {
    maxBodyBytes: ACT_MAX_BODY_BYTES,
    timeoutMs: ACT_SOCKET_MS,
    run: (body) => act()?.handle(body) ?? Promise.resolve(refused("unsupported_os", "App actions are supported on macOS and Windows only", "See docs/INSTALL.md for system support")),
  };
}
