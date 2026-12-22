// The desktop app against a private hided state directory, whose daemon runs
// the core's own engine over the bundle's `hide-holder`. Nothing here can
// reach the operator's daemon: the app is refused a launch unless
// HIDE_STATE_DIR, HOME and its own userData all sit under this run's
// temporary directory.

import { _electron as electron, test as base, expect, type ElectronApplication, type Page } from "@playwright/test";
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { linkFixtureTranscripts } from "../../web/e2e/pane-fixture";
import { bundledExecutable, linkBundle } from "../../web/e2e/bundled-app";
import { dumpOnFailure, pageSide } from "../../web/e2e/failure-dump";
import { failOnPolicyRefusal } from "../../web/e2e/page-policy";
import { startFixture, type AgentFixture } from "../../web/e2e/engine-fixture";
import { aiSettingsFile, type Daemon } from "../../web/e2e/hided-fixture";
import { endPaneHolders } from "../../web/e2e/pane-holders.mjs";
import { afterCleanup, ownUntilWorkerExit } from "../../web/e2e/worker-owned";
import { endWindowsProcesses, fixtureExecutable, fixtureHomeEnv, fixtureLoginShellPath, fixtureOpenCommand, fixtureToolPath, inheritedFixtureEnv, windowsProcessTree } from "../../web/e2e/platform-fixture";
import { SHOW_INACTIVE_SWITCH } from "../src/main/launchSwitches";
import { FUSED_ELECTRON_ENV } from "./fused-env";

export const DESKTOP_DIR = path.resolve(__dirname, "..");
export const REPO = path.resolve(DESKTOP_DIR, "..");
export const HIDE_CLI = path.join(REPO, "target", "debug", fixtureExecutable("hide"));
const isolations = new Map<string, { cleanup: () => void; candidates: Set<ChildProcess>; launching: number }>();
const MAX_ISOLATIONS = 16;
const MAX_CANDIDATES_PER_HOME = 16;

export type Isolated = {
  root: string;
  env: Record<string, string>;
  /** Runs a `hide` verb against this run's state directory. */
  hide: (args: string[]) => { status: number | null; stdout: string; stderr: string };
  daemonPid: () => number | null;
  /** A host exception this test causes on purpose, by a part of its message; cleanup fails on any other. */
  allowHostUncaught: (part: string) => void;
  cleanup: () => void;
};

/**
 * What an isolated home's daemon is given: the engine fixture's run root,
 * whose transcripts and stand-ins it lends, and `daemonEnv` (the pane shell
 * and its prompt, `web/e2e/engine-fixture.ts`).
 */
export type IsolatedEngine = { root?: string; daemonEnv?: NodeJS.ProcessEnv };

/**
 * The app's `hide` is the worker's app bundle of the debug build
 * (`web/e2e/bundled-app.ts`), so the daemon it starts runs the install kit
 * into the private HOME as a packaged one does. The HOME carries an empty kit
 * record (`seedKitRecord`), as a Mac the kit has run on.
 *
 * A fixture with its `root` also lends the daemon its `claude`, which
 * is the label provider the fixture's transcripts are answered by, and those
 * transcripts; without one the daemon finds whatever `claude` PATH has, on a
 * HOME where it is not logged in. It also saves `claude` as the agent Hide AI runs on.
 *
 * The daemon's panes are its node's children, so they start in this HOME,
 * whose `.zshrc` gives them the fixture's prompt, and the holders they run in
 * are ended with the home.
 */
export function isolate(engine: IsolatedEngine, label: string): Isolated {
  if (isolations.size >= MAX_ISOLATIONS) throw new Error(`desktop fixture has ${MAX_ISOLATIONS} unclosed homes; clean an owned fixture before creating another`);
  // macOS's temporary base already uses most of a Unix socket's path bound.
  // Keep the state's holder socket short regardless of the test's label.
  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(process.platform === "win32" ? os.tmpdir() : "/tmp", "hdd-")));
  const home = path.join(root, "home");
  let env: Record<string, string>;
  try {
    fs.mkdirSync(path.join(home, "projects"), { recursive: true });
    seedKitRecord(home);
    // The prompt the fixture's waits read.
    fs.writeFileSync(path.join(home, ".zshrc"), "PS1='fixture %# '\n");
    if (engine.root) {
      linkFixtureTranscripts({ root: engine.root }, home);
      // Hide AI asks no model until an agent is chosen (PRD settings-cleanup B47), and this app has
      // no signed-in agent for the first-run rule to pick, so the operator here has already chosen
      // the `claude` fixture shim, as a saved choice that is kept (B48).
      const aiFile = aiSettingsFile(home);
      fs.mkdirSync(path.dirname(aiFile), { recursive: true });
      fs.writeFileSync(aiFile, JSON.stringify({ provider: "claude" }));
    }
    env = {
      ...inheritedFixtureEnv(),
      ...fixtureHomeEnv(home),
      HIDE_STATE_DIR: path.join(root, "state"),
      HIDE_DESKTOP_USER_DATA_DIR: path.join(root, "user-data"),
      // The words the host draws follow the system when no language was chosen; the run must not depend on the machine.
      HIDE_DESKTOP_SYSTEM_LANGUAGE: "en-US",
      HIDE_CLI_PATH: bundledExecutable("hide"),
      HIDED_UI_DIR: path.join(REPO, "web", "dist"),
      PATH: fixtureToolPath(path.join(engine.root ?? root, "bin")),
      // `open_external` must not launch a GUI application during a test.
      HIDE_OPEN_COMMAND: fixtureOpenCommand(undefined, root),
      // A run never reaches the production relay or the account's own
      // Tailscale, whose door hided opens whenever a phone is paired or the
      // QR window wants a code: a spec with a phone gives its loopback relay
      // (`web/e2e/loopback-relay.ts`), and none runs a tailscale CLI.
      HIDE_RELAY_URL: "ws://127.0.0.1:9/ws",
      HIDE_TAILSCALE_BIN: path.join(root, "no-tailscale"),
      ...definedEnv(engine.daemonEnv),
    };
  } catch (error) {
    fs.rmSync(root, { recursive: true, force: true });
    throw error;
  }
  const cleanupEnv = { ...env };
  const hide = (args: string[]) => {
    const run = spawnSync(HIDE_CLI, args, { env, encoding: "utf8", timeout: 20_000 });
    return { status: run.status, stdout: run.stdout, stderr: run.error?.message ?? run.stderr };
  };
  const daemonPid = () => {
    const answer = JSON.parse(hide(["status", "--json"]).stdout) as { running: boolean; pid?: number };
    return answer.running ? (answer.pid ?? null) : null;
  };
  // Every state folder a daemon of this home may have used: the one the app is given and the two `hide` falls back to.
  const states = () => [cleanupEnv.HIDE_STATE_DIR!, path.join(home, ".hide", "state"), path.join(home, ".local", "state", "hide")];
  const owner = { cleanup: () => {}, candidates: new Set<ChildProcess>(), launching: 0 };
  const allowed: string[] = [];
  let cleaned = false;
  const cleanup = () => {
    if (cleaned) return;
    const live = [...owner.candidates].filter((child) => child.exitCode === null && child.signalCode === null);
    if (live.length || owner.launching) {
      const pids = live.map((child) => child.pid ?? "unavailable").join(", ");
      throw new Error(`fixture cleanup incomplete (${label}); preserve ${root}: candidate exit unconfirmed (PIDs: ${pids || "none"}, pending launches: ${owner.launching}); close only the recorded owned candidates, confirm their exit, then call cleanup() again`);
    }
    // Read before the root goes: an exception nothing in the host caught fails
    // the test with its stack, instead of passing unseen (issue 675).
    const errors: unknown[] = [];
    let uncaught: ReturnType<typeof hostLog> = [];
    try {
      uncaught = hostLog(cleanupEnv).filter((line) => line.event === "host.uncaught"
        && !allowed.some((part) => String(line.message).includes(part)));
    } catch (error) { errors.push(error); }
    const stoppedStates: string[] = [];
    for (const state of states()) {
      if (!fs.existsSync(state)) continue;
      const stopped = spawnSync(HIDE_CLI, ["stop"], { env: { ...cleanupEnv, HIDE_STATE_DIR: state }, encoding: "utf8", timeout: 20_000 });
      if (stopped.error || stopped.status !== 0) errors.push(new Error(`private hided stop failed for ${state}: ${stopped.error?.message ?? (stopped.stderr || stopped.stdout || stopped.status)}`));
      else stoppedStates.push(state);
    }
    // A spec cleans up in its own hooks, before the test's outcome is final,
    // so the logs are read here and the test fixture decides whether to keep them.
    if (daemonLogs) {
      try { daemonLogs.push(...daemonLogTails(states(), root, home)); } catch (error) { errors.push(error); }
    }
    // The holders outlive their daemon by design; the home that started them ends them.
    // A log read failure must not strand holders after their daemon stopped.
    for (const state of stoppedStates) {
      if (!fs.existsSync(path.join(state, "holders"))) continue;
      try {
        endPaneHolders(state, process.platform === "win32" ? { endTree: (pid: number) => endWindowsProcesses(windowsProcessTree(pid)) } : {});
      } catch (error) { errors.push(error); }
    }
    if (errors.length) throw new AggregateError(errors, `fixture cleanup incomplete; preserve ${root} and resolve the reported stop/unload failure`);
    // Windows keeps a running executable and a process's folder locked: end what still runs from the root first.
    if (process.platform === "win32") endWindowsProcesses([], root);
    fs.rmSync(root, { recursive: true, force: true });
    cleaned = true;
    isolations.delete(home);
    owned.disown();
    if (uncaught.length) {
      throw new Error(`the host recorded ${uncaught.length} exception(s) or rejection(s) nothing caught:\n${uncaught.map((line) => `${String(line.kind)}: ${String(line.stack ?? line.message)}`).join("\n")}`);
    }
  };
  const owned = ownUntilWorkerExit(() => {
    try { cleanup(); } catch (error) { process.exitCode = 1; throw error; }
  });
  owner.cleanup = cleanup;
  isolations.set(home, owner);
  return { root, env, hide, daemonPid, allowHostUncaught: (part) => { allowed.push(part); }, cleanup };
}

/** `env` without its unset values, as a child's environment takes it. */
function definedEnv(env: NodeJS.ProcessEnv | undefined): Record<string, string> {
  return Object.fromEntries(Object.entries(env ?? {}).filter((entry): entry is [string, string] => entry[1] !== undefined));
}

/** A test's engine, its isolated home, and the daemon that holds the fixture's checkout and panes. */
export type Stack = {
  fixture: AgentFixture;
  run: Isolated;
  /** The home's daemon, which the app attaches to; it is stopped with the home. */
  daemon: Pick<Daemon, "origin" | "token" | "stateDir" | "home">;
  /** Ends the home (its app, daemon and holders) and then the engine. */
  stop: () => void;
};

/**
 * The default stack of a desktop spec (`web/e2e/engine-fixture.ts`,
 * `startFixture`): one checkout, the folder
 * `fixture` under the engine's root, whose one tab holds two panes, each the
 * `claude` stand-in (`agents: false` leaves two shells; `family` makes the
 * second the first one's delegated child). Its home's daemon is started as
 * the app's own `hide connect` starts it, and the fixture is made through
 * that daemon with the web shell's events before the app opens; the app
 * then attaches to that daemon
 * (`launch`). `prepare` runs between the isolated home and its daemon, for
 * what must exist before the daemon registers the checkout or reads its
 * environment (a repository, a program on PATH, a variable): the home's
 * daemon starts only once.
 */
export async function startStack(
  label: string,
  options: { agents?: boolean; family?: boolean; prepare?: (fixture: AgentFixture, run: Isolated) => void } = {},
): Promise<Stack> {
  const { prepare, ...kind } = options;
  const fixture = await startFixture(kind);
  let run: Isolated | null = null;
  const stop = () => {
    try { run?.cleanup(); } finally { fixture.stop(); }
  };
  try {
    run = isolate(fixture, label);
    prepare?.(fixture, run);
    const daemon = await connectHome(run);
    await fixture.opened!(daemon);
    return { fixture, run, daemon, stop };
  } catch (error) {
    throw afterCleanup(error, stop);
  }
}

/**
 * Starts the home's daemon with the bundle's `hide connect`, as the app
 * does, and returns once it answers; a launch then attaches to it.
 */
export async function connectHome(run: Isolated): Promise<Pick<Daemon, "origin" | "token" | "stateDir" | "home">> {
  linkBundle();
  fixtureLoginShellPath(run.env.HOME!, run.env.PATH!);
  const connected = spawnSync(bundledExecutable("hide"), ["connect"], { env: run.env, encoding: "utf8", timeout: 30_000 });
  if (connected.error || connected.status !== 0) throw new Error(`hide connect failed for ${run.root}: ${connected.error?.message ?? (connected.stdout || connected.stderr || `exit ${connected.status}`)}`);
  const stateDir = run.env.HIDE_STATE_DIR!;
  const { port, token } = JSON.parse(fs.readFileSync(path.join(stateDir, "hided.json"), "utf8")) as { port: number; token: string };
  return { origin: `http://127.0.0.1:${port}`, token, stateDir, home: run.env.HOME! };
}

/**
 * An empty kit record, so this HOME reads as a machine the kit has run on. A
 * machine with no record is held for the first-run agent choice, a dialog over
 * the whole shell that takes the rest of the page out of the accessibility tree,
 * and gets no hook until the operator answers it. A spec about the first run
 * removes `~/.hide/kit/installed.json`; the dialog itself is covered by the web
 * `agent-onboarding` spec, a component test, the core's decision tests and the
 * hide-kit hold tests.
 */
export function seedKitRecord(home: string): void {
  const dir = path.join(home, ".hide", "kit");
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, "installed.json"), `${JSON.stringify({ format: 1, installed: [] })}\n`);
}

/**
 * Ends a child this fixture started and returns once it has exited, so a
 * folder it held can be removed. A child that does not exit within `ms` is a
 * failure that names it, not a wait that grows.
 */
export async function endChild(child: ChildProcess, ms = 10_000): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exited = exitOf(child, ms, "after SIGTERM");
  child.kill("SIGTERM");
  await exited;
}

/** How long a closed app's process may take to exit before its close fails naming it. */
const CANDIDATE_EXIT_MS = 10_000;

/** Returns once `child` has exited; one that has not within `ms` is a failure that names it and what came `before`. */
async function exitOf(child: ChildProcess, ms: number, before: string): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null) return;
  let timer: NodeJS.Timeout | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(`child ${child.pid} did not exit within ${ms} ms ${before}`)), ms);
  });
  try {
    await Promise.race([new Promise<void>((resolve) => child.once("exit", () => resolve())), late]);
  } finally {
    clearTimeout(timer);
  }
}

export function assertIsolated(env: Record<string, string>): void {
  // The fixture keeps its state directly under /tmp for the socket path length limit.
  const roots = [fs.realpathSync.native(os.tmpdir()), ...(process.platform === "win32" ? [] : [fs.realpathSync.native("/tmp")])];
  const nativeHomeKeys = process.platform === "win32" ? ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] : [];
  for (const key of ["HOME", "HIDE_STATE_DIR", "HIDE_DESKTOP_USER_DATA_DIR", ...nativeHomeKeys]) {
    const value = env[key];
    const parent = value ? fs.realpathSync.native(path.dirname(value)) : null;
    if (!parent || !roots.some((root) => {
      const relative = path.relative(root, parent);
      return relative === "" || (!relative.startsWith(`..${path.sep}`) && relative !== ".." && !path.isAbsolute(relative));
    })) throw new Error(`${key} is not isolated under ${roots.join(" or ")}`);
  }
  if (process.platform === "win32" && (env.USERPROFILE !== env.HOME || env.APPDATA !== path.join(env.HOME!, "AppData", "Roaming") || env.LOCALAPPDATA !== path.join(env.HOME!, "AppData", "Local"))) throw new Error("Windows native home and AppData must belong to this fixture's HOME");
}

/**
 * Every launch runs beside the operator's own work (issue 232): the host shows
 * its window behind the operator's without activating the app, so a run never
 * takes the screen, the keyboard or the frontmost app, and the covered window
 * keeps painting, so a capture by window id is current.
 */
const BACKGROUND_SWITCHES = [`--${SHOW_INACTIVE_SWITCH}`, "--disable-backgrounding-occluded-windows"];

/**
 * The tag of a test that needs the key window or native input (a page
 * holding the keyboard, a pinch, a native drag). Such a test brings its
 * window to the front itself, so it takes the keyboard while it runs;
 * `--grep-invert @needs-focus` leaves it out.
 */
/** The core's own node id, as the state folder's `node.json` records it once its daemon has started. */
export function nodeOf(env: Record<string, string>): string {
  return (JSON.parse(fs.readFileSync(path.join(env.HIDE_STATE_DIR!, "node.json"), "utf8")) as { node: string }).node;
}

export const NEEDS_FOCUS = "@needs-focus";

const FOCUS_GUARD = path.join(__dirname, "focus-guard.cjs");

/** The running test's report folder and the apps it launched; null outside a test from this module's `test`. */
let focusReports: { dir: string; apps: { close: () => Promise<void>; child: ChildProcess }[] } | null = null;

/**
 * The desktop e2e `test`: after each test not tagged `NEEDS_FOCUS`, any app
 * it launched that became active or gave a window the keyboard fails it, so
 * "an e2e app never comes to the front" is checked on every run, CI included.
 * It sees only this app; other programs a spec could open (a browser, Finder)
 * are stubbed by the specs that reach them. A spec must take `test` from
 * here; `launch` refuses otherwise.
 */
export const test = base.extend<{ focusGuard: void }>({
  focusGuard: [
    // eslint-disable-next-line no-empty-pattern -- Playwright requires the fixtures argument to be destructured.
    async ({}, use, testInfo) => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hide-e2e-focus-"));
      focusReports = { dir, apps: [] };
      daemonLogs = [];
      const errors: unknown[] = [];
      try {
        await use();
      } catch (error) {
        errors.push(error);
      } finally {
        // Test failures and timeouts skip local finally blocks. The fixture
        // still closes each app; cleanup retains any home whose candidate
        // has not exited, even if close returned or threw.
        for (const { close, child } of focusReports.apps) {
          if (child.exitCode === null && child.signalCode === null) {
            try { await close(); } catch (error) { errors.push(error); }
          }
        }
        for (const { cleanup } of [...isolations.values()]) {
          try { cleanup(); } catch (error) { errors.push(error); }
        }
        if (testInfo.status !== testInfo.expectedStatus) {
          try {
            fs.mkdirSync(testInfo.outputPath(), { recursive: true });
            daemonLogs.forEach((text, index) => fs.writeFileSync(testInfo.outputPath(`hided-${index + 1}.jsonl`), text));
          } catch (error) { errors.push(error); }
        }
        daemonLogs = null;
        const reports = fs.readdirSync(dir).flatMap((file) => fs.readFileSync(path.join(dir, file), "utf8").split("\n").filter(Boolean));
        focusReports = null;
        fs.rmSync(dir, { recursive: true, force: true });
        if (!testInfo.tags.includes(NEEDS_FOCUS)) {
          try { expect(reports, `the app came to the front in a test not tagged ${NEEDS_FOCUS}`).toEqual([]); } catch (error) { errors.push(error); }
        }
      }
      if (errors.length) throw new AggregateError(errors, "desktop fixture teardown failed");
    },
    { auto: true },
  ],
});

/** The most of one daemon log a failed attempt keeps: the end of it, where the failure is. */
const KEPT_LOG_BYTES = 256 * 1024;

/**
 * The end of each private daemon log the running test's cleanups have read,
 * written beside its report as `hided-<n>.jsonl` when the test fails: the
 * host log does not show the order of the core's focus, tab and pane records,
 * and without them a CI flake could only be classified by inference (issue
 * 629). Null outside a test from this module's `test`.
 */
let daemonLogs: string[] | null = null;

/**
 * The end of each core log under `states`, at most `KEPT_LOG_BYTES` of whole
 * records, with the run's folders, the repository, the home and the
 * temporary folder written as placeholders; the core log carries no token or
 * credential.
 */
function daemonLogTails(states: string[], root: string, home: string): string[] {
  const placeholders: [string, string][] = [
    [home, "<run>/home"], [root, "<run>"], [REPO, "<repo>"], [os.homedir(), "<home>"],
    [fs.realpathSync.native(os.tmpdir()), "<tmp>"], [os.tmpdir(), "<tmp>"],
  ];
  // Paths reach the log as JSON strings, so a Windows path appears with its backslashes escaped.
  const spellings = placeholders
    .flatMap(([from, to]): [string, string][] => [[JSON.stringify(from).slice(1, -1), to], [from, to]])
    .sort(([a], [b]) => b.length - a.length);
  const tails: string[] = [];
  for (const state of states) {
    const file = path.join(state, "Logs", "core.jsonl");
    if (!fs.existsSync(file)) continue;
    const size = fs.statSync(file).size;
    const start = Math.max(0, size - KEPT_LOG_BYTES);
    const handle = fs.openSync(file, "r");
    const bytes = Buffer.alloc(size - start);
    try { fs.readSync(handle, bytes, 0, bytes.length, start); } finally { fs.closeSync(handle); }
    let text = bytes.toString("utf8");
    // A cut record is dropped whole, so every kept line is JSON.
    if (start > 0) text = text.slice(text.indexOf("\n") + 1);
    for (const [from, to] of spellings) text = text.replaceAll(from, to);
    const note = start > 0 ? `${JSON.stringify({ kind: "e2e.log_tail", kept_bytes: KEPT_LOG_BYTES, total_bytes: size })}\n` : "";
    tails.push(note + text);
  }
  return tails;
}

/**
 * Starts the app with the focus guard preloaded, reporting into the running test's folder; `switches` are Chromium's
 * own, after the fixture's (a recording as the microphone, `voice-input.spec.ts`).
 */
async function start(appDir: string, env: Record<string, string>, executablePath?: string, switches: readonly string[] = []): Promise<ElectronApplication> {
  assertIsolated(env);
  if (!focusReports) throw new Error("launch the desktop app from a test imported from desktop/e2e/fixture.ts, so its focus guard runs");
  const owner = isolations.get(env.HOME!);
  if (!owner) throw new Error("launch the desktop app with the HOME of an unclosed isolate() fixture");
  for (const child of owner.candidates) {
    if (child.exitCode !== null || child.signalCode !== null) owner.candidates.delete(child);
  }
  if (owner.candidates.size + owner.launching >= MAX_CANDIDATES_PER_HOME) throw new Error(`desktop fixture has ${MAX_CANDIDATES_PER_HOME} live or launching candidates; close an owned candidate before launching another`);
  // The bundle is linked when an app is about to run its `hide`, so a fixture that launches nothing needs no build.
  if (env.HIDE_CLI_PATH === bundledExecutable("hide")) linkBundle();
  // Written at each launch, since a spec may put its own shims on the PATH after `isolate`.
  fixtureLoginShellPath(env.HOME!, env.PATH!);
  const report = path.join(focusReports.dir, `launch-${focusReports.apps.length + 1}.jsonl`);
  owner.launching++;
  try {
    // A packaged app is given as `executablePath`; otherwise the app folder runs on the fused copy of Electron.
    const fused = executablePath ?? process.env[FUSED_ELECTRON_ENV];
    if (!fused) throw new Error(`${FUSED_ELECTRON_ENV} is not set: the global setup makes the fused Electron an end-to-end launch runs on`);
    const app = await electron.launch({ executablePath: fused, args: ["-r", FOCUS_GUARD, ...(!executablePath ? [appDir] : []), ...BACKGROUND_SWITCHES, ...switches, `--hide-e2e-focus-report=${report}`], cwd: appDir, env });
    // Taken now: `app.process()` throws once the app is closed. The home
    // retains this handle beyond test teardown if closing the app fails.
    const child = app.process();
    owner.candidates.add(child);
    failOnPolicyRefusal(app.context());
    // Playwright's `close()` returns once the app's debugging pipe closes,
    // which can come before this process has exited: on Windows the process is
    // the cmd.exe Playwright starts the app under, which exits after it. A
    // cleanup right after then found the candidate still running. This close
    // returns once the recorded process has exited.
    const closeApp = app.close.bind(app);
    app.close = async () => {
      await closeApp();
      await exitOf(child, CANDIDATE_EXIT_MS, "after app.close() returned");
    };
    focusReports.apps.push({ close: () => app.close(), child });
    return app;
  } finally {
    owner.launching--;
  }
}

/** Native visibility cannot be measured with a Playwright renderer attached:
 * its focus emulation holds a visible capturer even when BrowserWindow hides.
 * The private main-process probe observes the DOM without a renderer session.
 */
export async function launchNative(env: Record<string, string>, probe: string): Promise<() => Promise<void>> {
  assertIsolated(env);
  const owner = isolations.get(env.HOME!);
  if (!focusReports || !owner) throw new Error("native launch needs an active isolated desktop fixture");
  for (const child of owner.candidates) {
    if (child.exitCode !== null || child.signalCode !== null) owner.candidates.delete(child);
  }
  if (owner.candidates.size + owner.launching >= MAX_CANDIDATES_PER_HOME) throw new Error("too many native candidates");
  if (env.HIDE_CLI_PATH === bundledExecutable("hide")) linkBundle();
  fixtureLoginShellPath(env.HOME!, env.PATH!);
  const fused = process.env[FUSED_ELECTRON_ENV];
  if (!fused) throw new Error(`${FUSED_ELECTRON_ENV} is not set`);
  const report = path.join(focusReports.dir, `launch-${focusReports.apps.length + 1}.jsonl`);
  owner.launching++;
  try {
    // The probe exits on stdin EOF even if its worker is killed before cleanup.
    const child = spawn(fused, ["-r", FOCUS_GUARD, "-r", probe, DESKTOP_DIR, `--${SHOW_INACTIVE_SWITCH}`, "--disable-backgrounding-occluded-windows", `--hide-e2e-focus-report=${report}`], { cwd: DESKTOP_DIR, env, stdio: ["pipe", "ignore", "ignore"] });
    const owned = ownUntilWorkerExit(() => { child.kill("SIGKILL"); });
    owner.candidates.add(child);
    child.once("exit", () => owned.disown());
    await new Promise<void>((resolve, reject) => {
      child.once("spawn", resolve);
      child.once("error", (error) => {
        if (!child.pid) { owner.candidates.delete(child); owned.disown(); }
        reject(error);
      });
    });
    // End only the recorded candidate; isolate() stops its private daemon.
    const close = async () => { child.kill("SIGKILL"); await endChild(child); owned.disown(); };
    focusReports.apps.push({ close, child });
    return close;
  } finally { owner.launching--; }
}

/** `appDir` is the app folder to run, the desktop package unless a test copies it. */
export async function launch(
  env: Record<string, string>,
  { appDir = DESKTOP_DIR, executablePath }: { appDir?: string; executablePath?: string } = {},
): Promise<{ app: ElectronApplication; page: Page }> {
  const app = await start(appDir, env, executablePath);
  const page = await app.firstWindow();
  return { app, page };
}

/**
 * A launch that attaches to a daemon already running and waits for the shell
 * in the window, read through the main process. Such a launch leaves the
 * status page for the daemon's origin within tens of milliseconds, and
 * Playwright can lose that early renderer swap: its page stays on the status
 * page, or no window event arrives at all, while the window shows the shell
 * (checked by reading the window through the main process when Playwright's
 * page did not). The main process sees the window as the operator does.
 */
export async function relaunch(env: Record<string, string>, { appDir = DESKTOP_DIR, switches = [] }: { appDir?: string; switches?: readonly string[] } = {}): Promise<ElectronApplication> {
  const app = await start(appDir, env, undefined, switches);
  await dumpOnFailure("shell wait", () => shellWaitSides(app), () =>
    expect
      .poll(
        () =>
          app.evaluate(async ({ BrowserWindow }) => {
            const window = BrowserWindow.getAllWindows()[0];
            if (!window || window.webContents.isLoading()) return false;
            return window.webContents
              .executeJavaScript("document.querySelector('[data-main-screen], [data-workspace-screen]') !== null")
              .catch(() => false) as Promise<boolean>;
          }),
        { timeout: 30_000 },
      )
      .toBe(true),
  );
  return app;
}

/**
 * The page that holds the shell. A browser display is a page of its own to
 * Playwright, and one a relaunch restores can be the first page it reports,
 * so the shell is found by what it draws rather than by order.
 */
export async function shellPage(app: ElectronApplication): Promise<Page> {
  let shell: Page | null = null;
  await dumpOnFailure("shell wait", () => shellWaitSides(app), () =>
    expect
      .poll(
        async () => {
          for (const page of app.windows()) {
            const drawn = await page.locator("[data-main-screen], [data-workspace-screen]").count().catch(() => 0);
            if (drawn > 0) {
              shell = page;
              return true;
            }
          }
          return false;
        },
        { timeout: 30_000 },
      )
      .toBe(true),
  );
  return shell!;
}

/** The longest one read of a side may take: a renderer or a main process that stopped answering is itself the finding. */
const SIDE_READ_MS = 5_000;

function sideRead<T>(read: () => Promise<T>): Promise<T | string> {
  let timer: NodeJS.Timeout | undefined;
  const late = new Promise<string>((resolve) => {
    timer = setTimeout(() => resolve(`no answer within ${SIDE_READ_MS} ms`), SIDE_READ_MS);
  });
  return Promise.race([read().catch((error: unknown) => `failed: ${String(error)}`), late]).finally(() => clearTimeout(timer));
}

/**
 * Each side of a wait for the shell that gave up (with-hide/hide-private#328),
 * where the private daemon had started and no view had reported its size: the
 * host's log of its discovery and window, each window as the main process
 * sees it (address path, whether it is loading or its renderer is gone, what
 * the page drew), and each page Playwright reports with the requests its
 * performance entries list and their status (`pageSide`). Why a request
 * failed is not recorded: nothing attaches `keepFailedRequests` to these
 * pages. Paths only: an address's hash carries the daemon's token.
 */
async function shellWaitSides(app: ElectronApplication): Promise<unknown> {
  const windows = await sideRead(() =>
    app.evaluate(({ BrowserWindow }) =>
      Promise.all(
        BrowserWindow.getAllWindows().map(async (window) => {
          const contents = window.webContents;
          const drawn = contents.isCrashed() || contents.isLoading()
            ? null
            : await contents
                .executeJavaScript(
                  "({ readyState: document.readyState, mounted: (document.getElementById('root')?.childElementCount ?? 0) > 0, shell: document.querySelector('[data-main-screen], [data-workspace-screen]') !== null, status: document.querySelector('[data-status]:not([hidden])')?.getAttribute('data-status') ?? null, text: (document.body?.innerText ?? '').slice(0, 200) })",
                )
                .catch((error: unknown) => `failed: ${String(error)}`);
          return {
            id: window.id,
            visible: window.isVisible(),
            path: (() => {
              try {
                const url = new URL(contents.getURL());
                return `${url.protocol}//${url.host}${url.pathname}`;
              } catch {
                return contents.getURL().split("#")[0];
              }
            })(),
            loading: contents.isLoading(),
            crashed: contents.isCrashed(),
            drawn,
          };
        }),
      ),
    ),
  );
  const pages = await Promise.all(app.windows().map((page) => sideRead(() => pageSide(page))));
  // The host's own log, the last of it: discovery, the CLI's connect records and the window's loads.
  const logs = await sideRead(() => app.evaluate(({ app: host }) => host.getPath("logs")));
  const log = typeof logs === "string" && path.isAbsolute(logs) ? path.join(logs, "desktop.log") : null;
  const host = log && fs.existsSync(log) ? fs.readFileSync(log, "utf8").split("\n").filter(Boolean).slice(-40) : `no host log (${logs})`;
  return { windows, pages, host };
}

/**
 * TAKES THE APP'S FOCUS: gives the keyboard to the browser page whose URL
 * or title is `page`, once. A page holds the keyboard only in the key
 * window, and macOS makes the window key after the app activates; Electron
 * then restores the shell's focus, so a page focused while that activation
 * is in flight loses the keyboard a moment later. This activates the app,
 * waits for the window's `focus` event, and only then focuses the shell and
 * the page: a page already holding native focus announces nothing when
 * focused again, so the shell takes it first and the page enters as an
 * operator's click would. Throws when the page does not take it. The caller
 * waits for the host to show the page first: a page focused while its view
 * is hidden does not keep the keyboard once shown.
 *
 * A focus the page gets while its document is loading is not an operator's:
 * the host reads it as the navigation taking the keyboard and gives it back
 * (docs/BROWSER_DISPLAYS.md, Keyboard), so the shell would never hear the
 * page take it. The page's title can be known before its load stops, and a
 * page that refreshes itself loads again every second, so this waits for the
 * load to stop and focuses in the same turn of the host's loop, where no new
 * load can have begun.
 */
export async function focusPage(app: ElectronApplication, page: { url: string } | { title: string }): Promise<void> {
  await app.evaluate(async ({ app: electron, BrowserWindow }, page) => {
    const window = BrowserWindow.getAllWindows()[0]!;
    if (!window.isFocused()) {
      await new Promise<void>((resolve, reject) => {
        const deadline = setTimeout(() => reject(new Error("the window never became the key window")), 10_000);
        window.once("focus", () => {
          clearTimeout(deadline);
          resolve();
        });
        electron.focus({ steal: true });
        window.focus();
      });
    }
    const view = window.contentView.children.find((child) => {
      const contents = (child as { webContents?: Electron.WebContents }).webContents;
      return contents !== undefined && ("url" in page ? contents.getURL() === page.url : contents.getTitle() === page.title);
    });
    if (!view) throw new Error(`no page ${JSON.stringify(page)} in the window`);
    const contents = (view as unknown as { webContents: Electron.WebContents }).webContents;
    if (contents.isLoading()) {
      await new Promise<void>((resolve, reject) => {
        const deadline = setTimeout(() => reject(new Error(`page ${JSON.stringify(page)} never stopped loading`)), 10_000);
        contents.once("did-stop-loading", () => {
          clearTimeout(deadline);
          resolve();
        });
      });
    }
    window.webContents.focus();
    contents.focus();
    if (!contents.isFocused()) throw new Error(`page ${JSON.stringify(page)} did not take the keyboard in the key window`);
  }, page);
}

/**
 * Sizes the first window to what a layout needs, within the primary work
 * area: a CI runner's screen is 1024 points wide and its usable height
 * differs by runner (681 on one, 700 or more on another), and macOS clamps a
 * window to the work area without saying so. It can keep a larger size until
 * the window is next ordered in (a `blur()` or `focus()` of the test's own)
 * and clamp it then, which changes the layout in the middle of a test (issue
 * 511), so a spec sizes its window here (`hide-e2e/window-size-through-fixture`).
 * The width is the layout's and must be granted whole; the height is the work
 * area's when that is shorter. Returns the size macOS granted, so a spec
 * asserts its layout against it.
 */
export async function fitWindow(app: ElectronApplication, wanted: { width: number; height: number }): Promise<{ width: number; height: number }> {
  const { granted, area } = await app.evaluate(({ BrowserWindow, screen }, size) => {
    const work = screen.getPrimaryDisplay().workArea;
    const window = BrowserWindow.getAllWindows()[0]!;
    window.setBounds({ x: work.x, y: work.y, width: size.width, height: Math.min(size.height, work.height) });
    const bounds = window.getBounds();
    return { granted: { width: bounds.width, height: bounds.height }, area: { width: work.width, height: work.height } };
  }, wanted);
  expect(granted.width, `the screen's work area is ${area.width} wide and this layout needs ${wanted.width}`).toBe(wanted.width);
  expect(granted.height, "macOS granted a different height than the work area allows").toBe(Math.min(wanted.height, area.height));
  return granted;
}

/**
 * A launch that returns once the host's own navigation from the status page
 * to the shell has landed, for a spec that reloads or navigates the window
 * itself. A spec navigation sent while the host's is in flight replaces it:
 * the host drops a superseded load as not a failure, so the window stays on
 * the status page with no socket, or the spec's reload is the one aborted.
 */
export async function launchShell(env: Record<string, string>, { switches = [] }: { switches?: readonly string[] } = {}): Promise<{ app: ElectronApplication; page: Page }> {
  const app = await relaunch(env, { switches });
  return { app, page: await shellPage(app) };
}

/**
 * The built app copied under this run's directory, so an unpackaged launch
 * has no worktree `target/` beside it and searches for `hide` the way an
 * installed app does.
 */
export function detachedApp(root: string): string {
  const dir = path.join(root, "app");
  fs.mkdirSync(dir);
  fs.copyFileSync(path.join(DESKTOP_DIR, "package.json"), path.join(dir, "package.json"));
  fs.cpSync(path.join(DESKTOP_DIR, "dist"), path.join(dir, "dist"), { recursive: true });
  return dir;
}

/** The host's structured log lines for this run's profile. */
export function hostLog(env: Record<string, string>): { event: string; [key: string]: unknown }[] {
  const file = path.join(env.HIDE_DESKTOP_USER_DATA_DIR!, "logs", "desktop.log");
  if (!fs.existsSync(file)) return [];
  return fs
    .readFileSync(file, "utf8")
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line) as { event: string });
}

/**
 * What the host was doing around an exception nothing caught (issue 2561).
 *
 * `timer._onTimeout is not a function` names Node's own dispatch, not the timer
 * that caused it. Node selects a timer, checks that it still has a callback,
 * and calls it later; anything that clears that callback in between makes the
 * call throw, and the stack then names only `listOnTimeout`. A run that only
 * keeps the stack cannot say which timer was armed or what else the main
 * process held, so both sides are written: the host's own log around the throw
 * and what Node still lists as active work.
 *
 * `process._getActiveHandles()` does not list timeouts (they are not handles),
 * so the timer side comes from `getActiveResourcesInfo()`, which names every
 * pending resource kind. That names no individual timer; when a later failure
 * needs one, the host has to record its own timers.
 */
export async function hostTimerDump(app: ElectronApplication, env: Record<string, string>): Promise<unknown> {
  const log = hostLog(env);
  let resources: unknown;
  try {
    resources = await app.evaluate(() => {
      const read = (process as unknown as { getActiveResourcesInfo?: () => string[] }).getActiveResourcesInfo;
      return typeof read === "function" ? read() : "unavailable in this Node";
    });
  } catch (error) {
    resources = { unavailable: String(error) };
  }
  return { uncaught: log.filter((line) => line.event === "host.uncaught"), resources, log: log.slice(-60) };
}

/**
 * A screenshot under the run directory when one is named; nothing is written
 * otherwise. Running CSS transitions are finished first, so a capture taken
 * right after a click shows the state the click produced rather than a fade.
 */
export async function screenshot(page: Page, name: string): Promise<void> {
  const dir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (dir) await page.screenshot({ path: path.join(dir, `${name}.png`), animations: "disabled" });
}
