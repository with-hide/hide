// Ask with a hotkey, round 2: the desktop host's app-action runner.
//
// Receives `ActRequest` from `hided` over the existing loopback host gateway
// (`POST /app-act`), resolves the target window (picked window by default, or
// a named app's frontmost window), validates refs against the latest read only,
// executes background-first ladders through the bundled `agent-desktop` serial
// runner (plus Windows MSAA/wheel background fallbacks), re-reads after every
// step to confirm the observed effect, and returns one structured `ActResult`.
//
// Physical input is never performed here: when every background step fails or
// reads unchanged, `ActHost` returns `needs_physical` with the reason and the
// exact `PhysicalAction` for node `takeover` to ask permission for.

import type { LogFields } from "../../log";
import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot, type AdWindow, type AgentDesktop } from "../agentDesktop";
import { pickable, type PickWindow } from "../pick";
import { stackWindows, type MacStack } from "../stack";
import type { HostCall } from "../../browserCdp";
import {
  ACT_DEADLINE_MS,
  ACT_MAX_ATTEMPTS,
  ACT_MAX_BODY_BYTES,
  ACT_SOCKET_MS,
  hasLineBreak,
  isSubmitKey,
  parseActRequest,
  type ActAction,
  type ActDirection,
  type ActPhysicalReason,
  type ActReadElement,
  type ActReadView,
  type ActRefusalCode,
  type ActRequest,
  type ActResult,
  type ActStepAttempt,
  type ActTargetSelector,
  type PhysicalAction,
} from "./contract";
import {
  buildReadView,
  centerOf,
  detectScrollChange,
  detectUiChange,
  directionToward,
  elementLabel,
  fieldValueMatches,
  findComposerElement,
  findMatchingNode,
  findScrollContainer,
  scrollAncestor,
  findScrollbar,
  indexNodes,
  isNodeVisible,
  nextScrollbarValue,
  normalizeFieldValue,
  readFieldText,
  resolveTargetWindow,
  type PickedTarget,
} from "./ladders";
import { WIN_ACT_DEADLINE_MS, type WinBackgroundFallback } from "./winMsaa";

type Log = { event(name: string, fields: LogFields): void };

export type ActReader = Pick<
  AgentDesktop,
  | "actFolder"
  | "releaseActFolder"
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
  window: PickWindow;
  homeDir: string;
  snapshot: AdSnapshot;
  view: ActReadView;
  nodesByRef: Map<string, AdNode>;
  elementsByRef: Map<string, ActReadElement>;
};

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

const defaultSleep = (ms: number): Promise<void> =>
  ms <= 0 ? Promise.resolve() : new Promise((resolve) => setTimeout(resolve, ms));

function refused(code: ActRefusalCode, message: string, nextAction: string): ActResult {
  return { status: "refused", changed: false, code, message, nextAction };
}

function classifyError(error: unknown): { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean; timedOut: boolean } {
  if (error instanceof AgentDesktopError) {
    if (error.reason === "permission" || error.code === "PERM_DENIED") {
      return { outcome: "denied", detail: error.code, permission: true, timedOut: false };
    }
    if (error.code === "ACTION_NOT_SUPPORTED") {
      return { outcome: "unsupported", detail: error.code, permission: false, timedOut: false };
    }
    if (error.code === "POLICY_DENIED") {
      return { outcome: "denied", detail: error.code, permission: false, timedOut: false };
    }
    return { outcome: "failed", detail: error.code, permission: false, timedOut: error.code === "timed_out" };
  }
  return { outcome: "failed", detail: error instanceof Error ? error.message : "unknown", permission: false, timedOut: false };
}

function physicalReasonFrom(attempts: readonly ActStepAttempt[]): ActPhysicalReason {
  if (attempts.some((a) => a.outcome === "denied")) return "policy_denied";
  if (attempts.some((a) => a.outcome === "unchanged")) return "unchanged_after_background";
  return "no_background_action";
}

export class ActHost {
  /** The running act's request and deadline: acts run one at a time (`queue`). */
  private picked: PickedTarget | null = null;
  private deadline = 0;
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

  /** Stops pending fallback helpers and releases the latest act state folder. */
  async stop(): Promise<void> {
    this.stopped = true;
    const held = this.latestRead;
    this.latestRead = null;
    if (held && this.deps.reader) this.deps.reader.releaseActFolder(held.homeDir);
    await this.deps.winFallback?.stop();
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
    // Check submit-key guard before queueing so `press return` fails immediately.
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
    this.waiting += 1;
    const turn = this.queue.then(async (): Promise<ActResult> => {
      this.waiting -= 1;
      if (this.stopped) {
        return refused("host_unavailable", "Hide desktop app is shutting down", "Reopen the Hide desktop app and retry");
      }
      const started = this.now();
      const deadline = started + ACT_DEADLINE_MS;
      try {
        const result = await this.execute(request, deadline);
        this.logOutcome(request, result, this.now() - started);
        return result;
      } catch (error) {
        const classified = classifyError(error);
        const result = classified.permission
          ? refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings")
          : classified.timedOut
            ? refused("timed_out", "App action exceeded its time limit", "Run `hide app read` to check the window's current state")
            : refused("read_failed", `App action failed (${classified.detail})`, "Run `hide app read` and retry");
        this.logOutcome(request, result, this.now() - started);
        return result;
      }
    });
    this.queue = turn.catch(() => undefined);
    return turn;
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

  /**
   * What the next agent-desktop child may take: the act's time left, less
   * the child's own slack, at most one step's; with too little left the act
   * ends `timed_out` before starting it, so no child outlives the act
   * (principle 15) and `hided`'s 18 s wait sees the answer.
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

  private async listStackedWindows(homeDir: string): Promise<PickWindow[]> {
    const [listed, stack] = await Promise.all([
      this.deps.reader!.actListWindows(homeDir, this.stepMs()),
      this.deps.stack ? this.deps.stack.read().catch(() => null) : Promise.resolve(null),
    ]);
    return stackWindows(pickable(listed as readonly AdWindow[], this.deps.ownPid), stack);
  }

  /** Takes a fresh snapshot of `window` into a new state folder and installs it as `latestRead`. */
  private async readWindow(window: PickWindow): Promise<ReadSession> {
    const { readId, homeDir } = this.nextReadFolder();
    try {
      const snapshot = await this.deps.reader!.actSnapshot(window.id, homeDir, this.stepMs());
      const view = buildReadView({
        readId,
        readAt: this.now(),
        unit: this.unit(),
        window,
        snapshot,
        displays: this.deps.displays(),
      });
      const session: ReadSession = {
        readId,
        window,
        homeDir,
        snapshot,
        view,
        nodesByRef: indexNodes(snapshot.tree),
        elementsByRef: new Map(view.elements.map((el) => [el.ref, el])),
      };
      this.installRead(session);
      return session;
    } catch (error) {
      this.deps.reader!.releaseActFolder(homeDir);
      throw error;
    }
  }

  /** Resolves the target window by selector or picked target, returning either the window or a refusal. */
  private async resolveWindow(selector: ActTargetSelector | undefined): Promise<{ window: PickWindow } | { refusal: ActResult }> {
    const { homeDir } = this.nextReadFolder();
    let windows: PickWindow[];
    try {
      windows = await this.listStackedWindows(homeDir);
    } finally {
      this.deps.reader!.releaseActFolder(homeDir);
    }
    const resolved = resolveTargetWindow(windows, selector, this.picked);
    if ("code" in resolved) {
      if (resolved.code === "no_target") {
        return { refusal: refused("no_target", "No app window is picked for this conversation", "Pass `--app <name>` or ask over an app with the hotkey first") };
      }
      if (resolved.code === "app_not_found") {
        return { refusal: refused("app_not_found", "No visible window found for the named app", "Open the app or check its name and retry") };
      }
      return { refusal: refused("window_not_found", "The target window is no longer open", "Run `hide app read --app <name>` to pick an open window") };
    }
    return { window: resolved.window };
  }

  /**
   * Resolves a ref-bearing action against `latestRead`, refusing any stale ref
   * or target mismatch so an agent can never act on an outdated snapshot (A2).
   */
  private async requireLatestRef(
    ref: string,
    selector: ActTargetSelector | undefined,
  ): Promise<{ session: ReadSession; node: AdNode } | { refusal: ActResult }> {
    const current = this.latestRead;
    if (!current) {
      return { refusal: refused("stale_ref", "No current read exists for this ref", "Run `hide app read` to get fresh element refs") };
    }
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
    if (!node) {
      return { refusal: refused("stale_ref", "Element ref is not from the latest read", "Run `hide app read` to get fresh element refs") };
    }
    return { session: current, node };
  }

  /**
   * Reads the target now for a ref-less action (`scroll <dir>`, `type`,
   * `press`, `submit`): the window may have changed since the agent's last
   * read, and the change check compares against this read.
   */
  private async ensureBaseline(selector: ActTargetSelector | undefined): Promise<{ session: ReadSession } | { refusal: ActResult }> {
    const resolved = await this.resolveWindow(selector);
    if ("refusal" in resolved) return resolved;
    return { session: await this.readWindow(resolved.window) };
  }

  /**
   * Re-reads `window` across bounded poll intervals until `check` observes the
   * expected effect or the verification budget expires (report-round3-actions.md).
   */
  private async pollVerify(
    window: PickWindow,
    deadline: number,
    check: (after: ReadSession) => string | null,
  ): Promise<{ observed: string | null; after: ReadSession }> {
    const pollEnd = Math.min(deadline, this.now() + VERIFY_BUDGET_MS);
    let lastSession: ReadSession | null = null;
    for (let i = 0; i < VERIFY_POLL_DELAYS_MS.length; i += 1) {
      const wait = VERIFY_POLL_DELAYS_MS[i]!;
      if (wait > 0) {
        const remaining = pollEnd - this.now();
        if (remaining <= 0) break;
        await this.sleep(Math.min(wait, remaining));
      }
      const after = await this.readWindow(window);
      lastSession = after;
      const observed = check(after);
      if (observed !== null) return { observed, after };
      if (this.now() >= pollEnd) break;
    }
    if (!lastSession) lastSession = await this.readWindow(window);
    return { observed: null, after: lastSession };
  }

  private async execute(request: ActRequest, deadline: number): Promise<ActResult> {
    const { action, target } = request;
    this.picked = request.picked ?? null;
    this.deadline = deadline;
    switch (action.kind) {
      case "read":
        return this.runRead(target);
      case "fill":
        return this.runFill(action.ref, action.text, target, deadline);
      case "click":
        return this.runClick(action.ref, target, deadline);
      case "scroll":
        return this.runScroll(action, target, deadline);
      case "type":
        return this.runType(action.text, action.ref, target, deadline);
      case "press":
        return this.runPress(action.key, action.ref, target, deadline);
      case "submit":
        return this.runSubmit(action.ref, target, deadline);
    }
  }

  // --- read -------------------------------------------------------------------

  private async runRead(selector: ActTargetSelector | undefined): Promise<ActResult> {
    const resolved = await this.resolveWindow(selector);
    if ("refusal" in resolved) return resolved.refusal;
    const session = await this.readWindow(resolved.window);
    return {
      status: "ok",
      changed: false,
      via: "read",
      observed: `read ${session.view.pieces.length} pieces and ${session.view.elements.length} elements`,
      attempts: [{ step: "read", outcome: "verified" }],
      read: session.view,
    };
  }

  // --- fill ladder: set-value -> Windows MSAA accValue -> needs_physical ------

  private async runFill(ref: string, text: string, selector: ActTargetSelector | undefined, deadline: number): Promise<ActResult> {
    const found = await this.requireLatestRef(ref, selector);
    if ("refusal" in found) return found.refusal;
    const { session, node } = found;
    const attempts: ActStepAttempt[] = [];
    const checkField = (after: ReadSession): string | null => {
      const matched = findMatchingNode(after.snapshot.tree, node);
      const current = readFieldText(matched);
      if (fieldValueMatches(current, text)) return "field value verified";
      return null;
    };

    // Already matches requested text: do not touch the control.
    if (fieldValueMatches(readFieldText(node), text)) {
      const after = await this.readWindow(session.window);
      return {
        status: "ok",
        changed: false,
        via: "already_matches",
        observed: "field already holds the requested value",
        attempts: [{ step: "check_before", outcome: "verified" }],
        read: after.view,
      };
    }

    // Step 1: Accessibility set-value (or clear when empty) via agent-desktop.
    let after: ReadSession = session;
    const step1 = await this.tryFillStep(
      text === "" ? "clear" : "set_value",
      () => (text === "" ? this.deps.reader!.actClear(ref, session.homeDir, this.stepMs()) : this.deps.reader!.actSetValue(ref, text, session.homeDir, this.stepMs())),
      session.window,
      deadline,
      checkField,
      attempts,
    );
    if (step1.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
    if (step1.verified) return step1.verified;
    after = step1.after;

    // If clearing via `clear` didn't clear it, also try explicit empty `set-value` on the fresh ref.
    if (text === "" && this.now() < deadline) {
      const freshNode = findMatchingNode(after.snapshot.tree, node);
      if (freshNode?.ref_id) {
        const step1b = await this.tryFillStep(
          "set_value_empty",
          () => this.deps.reader!.actSetValue(freshNode.ref_id!, "", after.homeDir, this.stepMs()),
          session.window,
          deadline,
          checkField,
          attempts,
        );
        if (step1b.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
        if (step1b.verified) return step1b.verified;
        after = step1b.after;
      }
    }

    // Step 2 (Windows only): MSAA IAccessible.accValue for apps that ignore UIA (KakaoTalk).
    if (this.deps.platform === "win32" && this.deps.winFallback && node.bounds && this.fallbackFits()) {
      const msaaOutcome = await this.deps.winFallback.setMsaaValue(session.window.id, node.bounds, text);
      if (msaaOutcome === "ok") {
        const verified = await this.pollVerify(session.window, deadline, checkField);
        after = verified.after;
        if (verified.observed) {
          attempts.push({ step: "msaa_value", outcome: "verified" });
          return {
            status: "ok",
            changed: true,
            via: "msaa_value",
            observed: verified.observed,
            attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
            read: after.view,
          };
        }
        attempts.push({ step: "msaa_value", outcome: "unchanged", detail: "value unchanged after MSAA write" });
      } else {
        attempts.push({ step: "msaa_value", outcome: msaaOutcome === "no_match" ? "unsupported" : "failed", detail: msaaOutcome });
      }
    }

    // Step 3: All background steps failed or read unchanged -> needs_physical.
    const point = centerOf(node.bounds ?? session.window.bounds, this.unit());
    const freshNode = findMatchingNode(after.snapshot.tree, node);
    const physical: PhysicalAction = {
      kind: "fill",
      app: session.window.app_name,
      windowId: session.window.id,
      windowTitle: session.view.window.title,
      ref: freshNode?.ref_id,
      label: elementLabel(node, "input field"),
      point,
      text,
    };
    return {
      status: "needs_physical",
      changed: false,
      reason: physicalReasonFrom(attempts),
      message: "Background value write did not update the field; physical keyboard input is needed",
      attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
      physical,
      read: after.view,
    };
  }

  private async tryFillStep(
    step: string,
    run: () => Promise<unknown>,
    window: PickWindow,
    deadline: number,
    check: (after: ReadSession) => string | null,
    attempts: ActStepAttempt[],
  ): Promise<{ verified?: ActResult; after: ReadSession; permission?: boolean }> {
    let errorDetail: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
    try {
      await run();
    } catch (error) {
      const classified = classifyError(error);
      if (classified.permission) return { after: this.latestRead!, permission: true };
      errorDetail = classified;
    }
    // Always re-read even when agent-desktop reported an error (report-round3-actions: clear/set-value can succeed despite UNVERIFIED).
    const verified = await this.pollVerify(window, deadline, check);
    if (verified.observed) {
      attempts.push({ step, outcome: "verified", ...(errorDetail ? { detail: `applied despite ${errorDetail.detail}` } : {}) });
      return {
        verified: {
          status: "ok",
          changed: true,
          via: step,
          observed: verified.observed,
          attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
          read: verified.after.view,
        },
        after: verified.after,
      };
    }
    if (errorDetail) {
      attempts.push({ step, outcome: errorDetail.outcome, detail: errorDetail.detail });
    } else {
      attempts.push({ step, outcome: "unchanged", detail: "reported success but re-read showed unchanged value" });
    }
    return { after: verified.after };
  }

  // --- click ladder: accessibility press -> needs_physical --------------------

  private async runClick(ref: string, selector: ActTargetSelector | undefined, deadline: number): Promise<ActResult> {
    const found = await this.requireLatestRef(ref, selector);
    if ("refusal" in found) return found.refusal;
    const { session, node } = found;
    const attempts: ActStepAttempt[] = [];
    let errorDetail: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;

    try {
      await this.deps.reader!.actClick(ref, session.homeDir, this.stepMs());
    } catch (error) {
      const classified = classifyError(error);
      if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
      errorDetail = classified;
    }

    // Re-read even after error (report-round3-actions: Windows Slack emoji & Aside button returned UNVERIFIED after applying).
    const verified = await this.pollVerify(session.window, deadline, (after) => {
      const afterNode = findMatchingNode(after.snapshot.tree, node);
      return detectUiChange({ tree: session.snapshot.tree, view: session.view }, { tree: after.snapshot.tree, view: after.view }, node, afterNode);
    });
    if (verified.observed) {
      attempts.push({ step: "ax_press", outcome: "verified", ...(errorDetail ? { detail: `applied despite ${errorDetail.detail}` } : {}) });
      return {
        status: "ok",
        changed: true,
        via: "ax_press",
        observed: verified.observed,
        attempts,
        read: verified.after.view,
      };
    }

    attempts.push(
      errorDetail
        ? { step: "ax_press", outcome: errorDetail.outcome, detail: errorDetail.detail }
        : { step: "ax_press", outcome: "unchanged", detail: "reported success but re-read showed no change" },
    );
    const freshNode = findMatchingNode(verified.after.snapshot.tree, node);
    const physical: PhysicalAction = {
      kind: "click",
      app: session.window.app_name,
      windowId: session.window.id,
      windowTitle: verified.after.view.window.title,
      ref: freshNode?.ref_id,
      label: elementLabel(node, "button"),
      point: centerOf(node.bounds ?? session.window.bounds, this.unit()),
    };
    return {
      status: "needs_physical",
      changed: false,
      reason: physicalReasonFrom(attempts),
      message: "Background accessibility press did not activate the element; physical click is needed",
      attempts,
      physical,
      read: verified.after.view,
    };
  }

  // --- scroll ladder: scroll-to -> scroll container -> scrollbar value -> win wheel -> needs_physical

  private async runScroll(
    action: Extract<ActAction, { kind: "scroll" }>,
    selector: ActTargetSelector | undefined,
    deadline: number,
  ): Promise<ActResult> {
    const amount = action.amount ?? DEFAULT_SCROLL_AMOUNT;
    const attempts: ActStepAttempt[] = [];
    let current: ReadSession;
    let direction: ActDirection;
    let targetNode: AdNode | undefined;
    // The container the target scrolls in, which bounds what "visible" and "moved" mean.
    let scope: AdNode | null = null;

    if (action.ref) {
      const found = await this.requireLatestRef(action.ref, selector);
      if ("refusal" in found) return found.refusal;
      current = found.session;
      targetNode = found.node;
      scope = scrollAncestor(current.snapshot.tree, targetNode);
      const shown = (node: AdNode, within: AdNode | null) =>
        isNodeVisible(node, current.window.bounds) && (!within?.bounds || isNodeVisible(node, within.bounds));

      // Already visible: report ok with changed: false rather than scrolling needlessly.
      if (shown(targetNode, scope)) {
        const after = await this.readWindow(current.window);
        return {
          status: "ok",
          changed: false,
          via: "already_visible",
          observed: "element is already visible",
          attempts: [{ step: "check_before", outcome: "verified" }],
          read: after.view,
        };
      }

      // Step 1: scroll-to-visible (AXScrollToVisible / UIA ScrollItemPattern).
      let err1: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
      try {
        await this.deps.reader!.actScrollTo(action.ref, current.homeDir, this.stepMs());
      } catch (error) {
        const classified = classifyError(error);
        if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
        err1 = classified;
      }
      const afterStep1 = await this.pollVerify(current.window, deadline, (after) => {
        const matched = findMatchingNode(after.snapshot.tree, targetNode!);
        const within = scope ? findMatchingNode(after.snapshot.tree, scope) ?? null : null;
        if (matched && shown(matched, within)) return "element scrolled into view";
        return detectScrollChange(current.snapshot.tree, after.snapshot.tree, scope ?? undefined);
      });
      if (afterStep1.observed) {
        attempts.push({ step: "scroll_to", outcome: "verified", ...(err1 ? { detail: err1.detail } : {}) });
        return {
          status: "ok",
          changed: true,
          via: "scroll_to",
          observed: afterStep1.observed,
          attempts,
          read: afterStep1.after.view,
        };
      }
      attempts.push(
        err1
          ? { step: "scroll_to", outcome: err1.outcome, detail: err1.detail }
          : { step: "scroll_to", outcome: "unchanged", detail: "re-read showed no scroll movement" },
      );
      current = afterStep1.after;
      scope = scope ? findMatchingNode(current.snapshot.tree, scope) ?? null : null;
      direction = directionToward(targetNode.bounds, scope?.bounds ?? current.window.bounds);
    } else {
      const base = await this.ensureBaseline(selector);
      if ("refusal" in base) return base.refusal;
      current = base.session;
      direction = action.direction!;
    }

    // Step 2: directional container scroll (`agent-desktop scroll`), on the
    // container around the target when there is one.
    const container = scope ?? findScrollContainer(current.snapshot.tree);
    if (container?.ref_id && this.now() < deadline) {
      let err2: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
      try {
        await this.deps.reader!.actScroll(container.ref_id, direction, amount, current.homeDir, this.stepMs());
      } catch (error) {
        const classified = classifyError(error);
        if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
        err2 = classified;
      }
      const afterStep2 = await this.pollVerify(current.window, deadline, (after) =>
        detectScrollChange(current.snapshot.tree, after.snapshot.tree, container ?? undefined),
      );
      if (afterStep2.observed) {
        attempts.push({ step: "scroll_container", outcome: "verified", ...(err2 ? { detail: err2.detail } : {}) });
        return {
          status: "ok",
          changed: true,
          via: "scroll_container",
          observed: afterStep2.observed,
          attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
          read: afterStep2.after.view,
        };
      }
      attempts.push(
        err2
          ? { step: "scroll_container", outcome: err2.outcome, detail: err2.detail }
          : { step: "scroll_container", outcome: "unchanged", detail: "re-read showed no scroll movement" },
      );
      current = afterStep2.after;
    }

    // Step 3: scroll bar value (`agent-desktop set-value <scrollbar> <next>`),
    // which scrolls Mac KakaoTalk in the background when AXScrollToVisible / AXIncrement fail.
    const scrollbar = findScrollbar(current.snapshot.tree, direction);
    if (scrollbar?.ref_id && this.now() < deadline) {
      const nextVal = nextScrollbarValue(scrollbar.value, direction, amount);
      if (nextVal !== null) {
        let err3: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
        try {
          await this.deps.reader!.actSetValue(scrollbar.ref_id, nextVal, current.homeDir, this.stepMs());
        } catch (error) {
          const classified = classifyError(error);
          if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
          err3 = classified;
        }
        const afterStep3 = await this.pollVerify(current.window, deadline, (after) =>
          detectScrollChange(current.snapshot.tree, after.snapshot.tree, container ?? undefined),
        );
        if (afterStep3.observed) {
          attempts.push({ step: "scrollbar_value", outcome: "verified", ...(err3 ? { detail: err3.detail } : {}) });
          return {
            status: "ok",
            changed: true,
            via: "scrollbar_value",
            observed: afterStep3.observed,
            attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
            read: afterStep3.after.view,
          };
        }
        attempts.push(
          err3
            ? { step: "scrollbar_value", outcome: err3.outcome, detail: err3.detail }
            : { step: "scrollbar_value", outcome: "unchanged", detail: "scrollbar value did not move content" },
        );
        current = afterStep3.after;
      } else {
        attempts.push({ step: "scrollbar_value", outcome: "unchanged", detail: "scrollbar already at boundary" });
      }
    }

    // Step 4 (Windows only): background WM_MOUSEWHEEL / WM_MOUSEHWHEEL to the window.
    const scrollTargetRect = container?.bounds ?? current.window.bounds;
    const scrollPoint = centerOf(scrollTargetRect, this.unit());
    if (this.deps.platform === "win32" && this.deps.winFallback && this.fallbackFits()) {
      const posted = await this.deps.winFallback.postWheel(current.window.id, scrollPoint, direction, amount);
      if (posted) {
        const afterStep4 = await this.pollVerify(current.window, deadline, (after) =>
          detectScrollChange(current.snapshot.tree, after.snapshot.tree, container ?? undefined),
        );
        if (afterStep4.observed) {
          attempts.push({ step: "win_wheel", outcome: "verified" });
          return {
            status: "ok",
            changed: true,
            via: "win_wheel",
            observed: afterStep4.observed,
            attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
            read: afterStep4.after.view,
          };
        }
        attempts.push({ step: "win_wheel", outcome: "unchanged", detail: "wheel message did not move content" });
        current = afterStep4.after;
      } else {
        attempts.push({ step: "win_wheel", outcome: "failed", detail: "post_message_failed" });
      }
    }

    // Step 5: All background scroll steps failed or unchanged -> needs_physical.
    const reason: ActPhysicalReason = attempts.length === 0 ? "no_scrollable_container" : physicalReasonFrom(attempts);
    const physical: PhysicalAction = {
      kind: "scroll",
      app: current.window.app_name,
      windowId: current.window.id,
      windowTitle: current.view.window.title,
      ref: container?.ref_id,
      label: elementLabel(container ?? targetNode, `${direction} scroll`),
      point: scrollPoint,
      direction,
      amount,
    };
    return {
      status: "needs_physical",
      changed: false,
      reason,
      message: "Background scroll did not move the view; physical wheel scroll is needed",
      attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
      physical,
      read: current.view,
    };
  }

  // --- type ladder: headless type -> set-value append -> Windows MSAA -> needs_physical

  private async runType(
    text: string,
    ref: string | undefined,
    selector: ActTargetSelector | undefined,
    deadline: number,
  ): Promise<ActResult> {
    let session: ReadSession;
    let node: AdNode;
    let targetRef: string;

    if (ref) {
      const found = await this.requireLatestRef(ref, selector);
      if ("refusal" in found) return found.refusal;
      session = found.session;
      node = found.node;
      targetRef = ref;
    } else {
      const base = await this.ensureBaseline(selector);
      if ("refusal" in base) return base.refusal;
      session = base.session;
      const composer = findComposerElement(session.view, session.nodesByRef);
      if (!composer) {
        return refused("element_not_found", "No focused or writable input field found in the window", "Run `hide app read` and pass `--ref <@ref>`");
      }
      node = composer.node;
      targetRef = composer.element.ref;
    }

    const beforeText = normalizeFieldValue(readFieldText(node));
    const expectedCombined = `${beforeText}${text}`;
    const attempts: ActStepAttempt[] = [];
    const checkTyped = (after: ReadSession): string | null => {
      const matched = findMatchingNode(after.snapshot.tree, node);
      const current = normalizeFieldValue(readFieldText(matched));
      if (current !== beforeText && current.includes(normalizeFieldValue(text))) return "typed text verified";
      return null;
    };

    // Step 1: headless `agent-desktop type`.
    let after = session;
    const step1 = await this.tryFillStep(
      "type_text",
      () => this.deps.reader!.actType(targetRef, text, session.homeDir, this.stepMs()),
      session.window,
      deadline,
      checkTyped,
      attempts,
    );
    if (step1.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
    if (step1.verified) return step1.verified;
    after = step1.after;

    // Step 2: set-value with appended text on the fresh ref.
    const freshNode = findMatchingNode(after.snapshot.tree, node);
    if (freshNode?.ref_id && this.now() < deadline) {
      const step2 = await this.tryFillStep(
        "set_value",
        () => this.deps.reader!.actSetValue(freshNode.ref_id!, expectedCombined, after.homeDir, this.stepMs()),
        session.window,
        deadline,
        (next) => (fieldValueMatches(readFieldText(findMatchingNode(next.snapshot.tree, node)), expectedCombined) ? "field value updated" : null),
        attempts,
      );
      if (step2.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
      if (step2.verified) return step2.verified;
      after = step2.after;
    }

    // Step 3 (Windows only): MSAA accValue fallback.
    if (this.deps.platform === "win32" && this.deps.winFallback && node.bounds && this.fallbackFits()) {
      const msaaOutcome = await this.deps.winFallback.setMsaaValue(session.window.id, node.bounds, expectedCombined);
      if (msaaOutcome === "ok") {
        const verified = await this.pollVerify(session.window, deadline, (next) =>
          fieldValueMatches(readFieldText(findMatchingNode(next.snapshot.tree, node)), expectedCombined) ? "field value updated via MSAA" : null,
        );
        after = verified.after;
        if (verified.observed) {
          attempts.push({ step: "msaa_value", outcome: "verified" });
          return {
            status: "ok",
            changed: true,
            via: "msaa_value",
            observed: verified.observed,
            attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
            read: after.view,
          };
        }
        attempts.push({ step: "msaa_value", outcome: "unchanged", detail: "value unchanged after MSAA write" });
      } else {
        attempts.push({ step: "msaa_value", outcome: msaaOutcome === "no_match" ? "unsupported" : "failed", detail: msaaOutcome });
      }
    }

    const latestMatch = findMatchingNode(after.snapshot.tree, node);
    const physical: PhysicalAction = {
      kind: "type",
      app: session.window.app_name,
      windowId: session.window.id,
      windowTitle: after.view.window.title,
      ref: latestMatch?.ref_id,
      label: elementLabel(node, "input field"),
      point: centerOf(node.bounds ?? session.window.bounds, this.unit()),
      text,
    };
    return {
      status: "needs_physical",
      changed: false,
      reason: physicalReasonFrom(attempts),
      message: "Background typing did not update the field; physical keyboard input is needed",
      attempts: attempts.slice(0, ACT_MAX_ATTEMPTS),
      physical,
      read: after.view,
    };
  }

  // --- press (non-submit keys only) -------------------------------------------

  private async runPress(
    key: string,
    ref: string | undefined,
    selector: ActTargetSelector | undefined,
    deadline: number,
  ): Promise<ActResult> {
    let session: ReadSession;
    let node: AdNode | undefined;
    if (ref) {
      const found = await this.requireLatestRef(ref, selector);
      if ("refusal" in found) return found.refusal;
      session = found.session;
      node = found.node;
    } else {
      const base = await this.ensureBaseline(selector);
      if ("refusal" in base) return base.refusal;
      session = base.session;
    }

    const attempts: ActStepAttempt[] = [];
    let err: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
    try {
      await this.deps.reader!.actPress(key, session.homeDir, { windowId: session.window.id }, this.stepMs());
    } catch (error) {
      const classified = classifyError(error);
      if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
      err = classified;
    }

    const verified = await this.pollVerify(session.window, deadline, (after) => {
      const afterNode = node ? findMatchingNode(after.snapshot.tree, node) : undefined;
      return detectUiChange({ tree: session.snapshot.tree, view: session.view }, { tree: after.snapshot.tree, view: after.view }, node, afterNode);
    });
    if (verified.observed) {
      attempts.push({ step: "press", outcome: "verified", ...(err ? { detail: err.detail } : {}) });
      return {
        status: "ok",
        changed: true,
        via: "press",
        observed: verified.observed,
        attempts,
        read: verified.after.view,
      };
    }

    attempts.push(
      err
        ? { step: "press", outcome: err.outcome, detail: err.detail }
        : { step: "press", outcome: "unchanged", detail: "re-read showed no change after key press" },
    );
    const point = node?.bounds ? centerOf(node.bounds, this.unit()) : undefined;
    const physical: PhysicalAction = {
      kind: "press",
      app: session.window.app_name,
      windowId: session.window.id,
      windowTitle: verified.after.view.window.title,
      ref: node ? findMatchingNode(verified.after.snapshot.tree, node)?.ref_id : undefined,
      label: node ? elementLabel(node, key) : key,
      ...(point ? { point } : {}),
      key,
    };
    return {
      status: "needs_physical",
      changed: false,
      reason: physicalReasonFrom(attempts),
      message: "Background key press did not take effect; physical keyboard input is needed",
      attempts,
      physical,
      read: verified.after.view,
    };
  }

  // --- submit (A4: explicit send action, never auto-retried) ------------------

  private async runSubmit(ref: string | undefined, selector: ActTargetSelector | undefined, deadline: number): Promise<ActResult> {
    const attempts: ActStepAttempt[] = [];
    if (ref) {
      const found = await this.requireLatestRef(ref, selector);
      if ("refusal" in found) return found.refusal;
      const { session, node } = found;
      let err: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
      // Submit runs ONCE: never automatically retry a non-idempotent send.
      try {
        await this.deps.reader!.actClick(ref, session.homeDir, this.stepMs());
      } catch (error) {
        const classified = classifyError(error);
        if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
        err = classified;
      }
      const verified = await this.pollVerify(session.window, deadline, (after) => {
        const afterNode = findMatchingNode(after.snapshot.tree, node);
        return detectUiChange({ tree: session.snapshot.tree, view: session.view }, { tree: after.snapshot.tree, view: after.view }, node, afterNode);
      });
      if (verified.observed) {
        attempts.push({ step: "submit_click", outcome: "verified", ...(err ? { detail: err.detail } : {}) });
        return {
          status: "ok",
          changed: true,
          via: "submit_click",
          observed: verified.observed,
          attempts,
          read: verified.after.view,
        };
      }
      attempts.push(
        err
          ? { step: "submit_click", outcome: err.outcome, detail: err.detail }
          : { step: "submit_click", outcome: "unchanged", detail: "re-read showed no change after submit click" },
      );
      const freshNode = findMatchingNode(verified.after.snapshot.tree, node);
      const physical: PhysicalAction = {
        kind: "submit",
        method: "click",
        app: session.window.app_name,
        windowId: session.window.id,
        windowTitle: verified.after.view.window.title,
        ref: freshNode?.ref_id,
        label: elementLabel(node, "Send"),
        point: centerOf(node.bounds ?? session.window.bounds, this.unit()),
      };
      return {
        status: "needs_physical",
        changed: false,
        reason: physicalReasonFrom(attempts),
        message: "Background submit button press did not send; physical click is needed",
        attempts,
        physical,
        read: verified.after.view,
      };
    }

    // Ref-less submit: send Return to the target window once.
    const base = await this.ensureBaseline(selector);
    if ("refusal" in base) return base.refusal;
    const { session } = base;
    const composer = findComposerElement(session.view, session.nodesByRef);
    let err: { outcome: "unsupported" | "denied" | "failed"; detail: string; permission: boolean } | null = null;
    try {
      await this.deps.reader!.actPress("return", session.homeDir, { windowId: session.window.id }, this.stepMs());
    } catch (error) {
      const classified = classifyError(error);
      if (classified.permission) return refused("permission_denied", "macOS Accessibility permission is required", "Grant Accessibility permission to Hide in System Settings");
      err = classified;
    }
    const verified = await this.pollVerify(session.window, deadline, (after) => {
      const afterComposer = composer ? findMatchingNode(after.snapshot.tree, composer.node) : undefined;
      return detectUiChange({ tree: session.snapshot.tree, view: session.view }, { tree: after.snapshot.tree, view: after.view }, composer?.node, afterComposer);
    });
    if (verified.observed) {
      attempts.push({ step: "submit_press", outcome: "verified", ...(err ? { detail: err.detail } : {}) });
      return {
        status: "ok",
        changed: true,
        via: "submit_press",
        observed: verified.observed,
        attempts,
        read: verified.after.view,
      };
    }
    attempts.push(
      err
        ? { step: "submit_press", outcome: err.outcome, detail: err.detail }
        : { step: "submit_press", outcome: "unchanged", detail: "re-read showed no change after Return" },
    );
    const point = composer?.node.bounds
      ? centerOf(composer.node.bounds, this.unit())
      : centerOf(session.window.bounds, this.unit());
    const physical: PhysicalAction = {
      kind: "submit",
      method: "press",
      app: session.window.app_name,
      windowId: session.window.id,
      windowTitle: verified.after.view.window.title,
      ref: composer ? findMatchingNode(verified.after.snapshot.tree, composer.node)?.ref_id : undefined,
      label: composer ? elementLabel(composer.node, "Send") : "Send",
      point,
      key: "return",
    };
    return {
      status: "needs_physical",
      changed: false,
      reason: physicalReasonFrom(attempts),
      message: "Background Return did not submit; physical key press is needed",
      attempts,
      physical,
      read: verified.after.view,
    };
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
