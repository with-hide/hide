// An isolated `hided` on a private HOME and state directory, for the web e2e
// lanes. It reads the daemon's state file for the loopback origin and token,
// so nothing here touches the operator's running daemon.

import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { linkFixtureTranscripts } from "./pane-fixture";
import { afterCleanup, ownUntilWorkerExit } from "./worker-owned";
import { bundledExecutable, linkBundle } from "./bundled-app";
import { endPaneHolders } from "./pane-holders.mjs";
import { connectControl } from "./hided-control.mjs";
import { endWindowsProcesses, fixtureExecutable, fixtureHomeEnv, fixtureLoginShellPath, fixtureOpenCommand, holderEnding, inheritedFixtureEnv, windowsProcessTree, type WindowsProcess } from "./platform-fixture";

/**
 * What a fixture daemon runs its panes on: the core's own engine over pane
 * holders (`engine-fixture.ts`).
 * `daemonEnv` is laid over the daemon's environment before a spec's own.
 */
export type DaemonEngine = {
  /** The fixture root; `fixture/` under it is the first workspace's cwd. */
  root: string;
  /** The controlled shim and system-tool PATH for the panes and daemon. */
  fixturePath: string;
  /** Runs `cleanup` once the fixture's panes are gone, or now when they already are. */
  afterStop: (cleanup: () => void) => void;
  daemonEnv?: NodeJS.ProcessEnv;
  /** The HOME the daemon runs in when a spec names none: the own engine's panes are its children and read their shell's files there. */
  home?: string;
  /** Makes what the fixture holds through its first daemon, once that daemon answers (`startFixture`; the desktop fixture's `startStack`). */
  opened?: (daemon: OpenedDaemon) => Promise<void>;
};

/** What a fixture reads of the daemon it makes its panes through. */
export type OpenedDaemon = Pick<Daemon, "origin" | "token" | "stateDir">;

/**
 * `restart` stops the daemon and starts it again on the same state directory
 * and port, as a daemon restart does: the core loses what it held in memory,
 * the host keeps its id, and the browser keeps its origin and so its drafts.
 */
export type Daemon = {
  /** Owned fixture process, used for isolated resource measurements. */
  pid: number;
  origin: string;
  token: string;
  home: string;
  stateDir: string;
  hostId: string;
  /** The core's own node id, as the state folder's `node.json` records it. */
  node: string;
  stop: () => void;
  /** `beforeStart` runs on the daemon's state directory while it is down, and may wait. */
  restart: (beforeStart?: (stateDir: string) => void | Promise<void>) => Promise<Daemon>;
};

/**
 * Starts a fixture daemon tied to this worker. On Unix it takes the channel on
 * descriptor 3 as its owner (`OwnerWatch`), so it ends, with what it started,
 * when the worker ends however it ends: a SIGKILL or an OOM kill runs no exit
 * callback. Windows passes an owner as a job, which Node cannot make.
 * One not `tied` has no channel, as the daemon a person runs has none: a
 * successor it starts would read the number of a channel it was not given.
 */
function spawnDaemon(binary: string, env: NodeJS.ProcessEnv, tied: boolean): ChildProcess {
  if (env.HOME && env.PATH) fixtureLoginShellPath(env.HOME, env.PATH);
  if (process.platform === "win32" || !tied) return spawn(binary, [], { env, stdio: ["ignore", "pipe", "pipe"] });
  return spawn(binary, [], { env: { ...env, HIDE_PROCESS_OWNER_FD: "3" }, stdio: ["ignore", "pipe", "pipe", "pipe"] });
}

/**
 * Ends a fixture daemon through `hide stop`, using the platform's termination
 * and exit proof. On Unix a stopped daemon holds SIGTERM pending, so it is
 * continued first. True once the end is confirmed; a daemon that never wrote
 * its state has nothing to save and is killed, and false says its exit is not
 * observed yet. Throws, naming `root` to keep, when the stop is not confirmed.
 */
function stopDaemon(child: ChildProcess, binary: string, env: NodeJS.ProcessEnv, root: string): boolean {
  if (child.pid === undefined || child.exitCode !== null || child.signalCode !== null) return true;
  if (process.platform !== "win32") child.kill("SIGCONT");
  if (!fs.existsSync(path.join(env.HIDE_STATE_DIR!, "hided.json"))) {
    child.kill("SIGKILL");
    return false;
  }
  const cli = path.join(path.dirname(binary), fixtureExecutable("hide"));
  const stopped = spawnSync(cli, ["stop"], { env, encoding: "utf8", timeout: 20_000 });
  if (stopped.error || stopped.status !== 0) {
    throw new Error(`hided ${child.pid} did not stop; preserve ${root}: ${stopped.error?.message ?? (stopped.stderr || stopped.stdout || `exit ${stopped.status}`)}`);
  }
  return true;
}

/**
 * Appends what each pane holder of `stateDir` logged to `file`, beside the
 * daemon's own log. Only the holder logs a read of its terminal that failed,
 * and its log goes with the state folder: an agent that stayed starting while
 * its daemon ran at normal speed could not be explained (with-hide/hide#3680).
 */
function keepHolderLogs(stateDir: string, file: string): void {
  const holders = path.join(stateDir, "holders");
  if (!fs.existsSync(holders)) return;
  for (const name of fs.readdirSync(holders).filter((entry) => entry.endsWith(".log"))) {
    fs.appendFileSync(file, `== ${name}\n${fs.readFileSync(path.join(holders, name), "utf8")}`);
  }
}

/**
 * `extraEnv` is laid over the daemon's environment; an undefined value leaves that variable unset.
 * `bundled` runs the daemon from the worker's app bundle of the debug binaries (`bundled-app.ts`),
 * the one place a daemon installs the kit (`hide_kit::bundled_kit_dir`); the kit then writes into
 * the fixture's private HOME and nowhere else.
 * `seedHideAi: false` leaves Hide AI unchosen, as a Mac that has never been asked is, for a spec
 * about the first-run rule.
 * `memory` is what the operator here answered of Memory for every project (`seededHideAi`), off when not given.
 * `tied: false` starts the daemon without this worker's owner channel, for a spec whose daemon starts
 * its own successor; the spec then stops that successor itself.
 */
export async function startHided(engine: DaemonEngine, label = "s2", homeOverride?: string, extraEnv: NodeJS.ProcessEnv = {}, bundled = false, options: { seedHideAi?: boolean; memory?: MemoryAnswer; tied?: boolean } = {}): Promise<Daemon> {
  // The daemon places pane-bootstrap.sock below this directory. Keep the
  // fixture root short enough for macOS's Unix socket path limit.
  const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hde-")));
  const home = homeOverride ?? engine.home ?? path.join(dir, "home");
  fs.mkdirSync(path.join(home, "projects", "alpha"), { recursive: true });
  fs.mkdirSync(path.join(home, "projects", ".hidden"), { recursive: true });
  fs.writeFileSync(path.join(home, "projects", "notes.txt"), "x");
  linkFixtureTranscripts(engine, home);
  // Hide AI asks no model until an agent is chosen (PRD settings-cleanup B47), and a fixture
  // Mac has no signed-in agent for the first-run rule to pick, so the operator here has
  // already chosen the `claude` fixture shim; a home that brought its own choice keeps it.
  const aiFile = aiSettingsFile(home);
  if (options.seedHideAi !== false && !fs.existsSync(aiFile)) {
    fs.mkdirSync(path.dirname(aiFile), { recursive: true });
    fs.writeFileSync(aiFile, seededHideAi(options.memory));
  }
  if (bundled) linkBundle();
  const daemon = await launch(engine, label, dir, home, "0", extraEnv, options.tied !== false, bundled ? bundledExecutable("hided") : undefined);
  if (engine.opened) {
    try {
      await engine.opened(daemon);
    } catch (error) {
      throw afterCleanup(error, daemon.stop);
    }
  }
  return daemon;
}

/**
 * Where `daemon`'s hooks keep their records (`hide_agent_hooks::route::records_root`): the account's
 * `~/.hide/agent-hooks` while the daemon runs on the account's own state folder, and `<state>/agent-hooks` for a daemon
 * whose state folder is elsewhere, as a fixture's is (docs/agent-hooks.md, Where the hooks keep their records).
 */
export function hookRecords(daemon: Pick<Daemon, "home" | "stateDir">): string {
  const account = path.join(daemon.home, ".hide", "agent-hooks");
  return daemon.stateDir === path.join(daemon.home, ".hide", "state") ? account : path.join(daemon.stateDir, "agent-hooks");
}

/** What a fixture's operator answered when Hide told them Memory is on for every project: let it stand, turned it off, or not asked yet. */
export type MemoryAnswer = "on" | "off" | "untold";

/**
 * Hide AI's choice as a fixture's home starts with it: the `claude` shim, and Memory answered `off` unless the spec is
 * about Memory. Untold, every page would carry the notice in its corner; on, each project would send its conversations
 * to the shim beside what the spec asks of it.
 */
export function seededHideAi(memory: MemoryAnswer = "off"): string {
  return JSON.stringify({ provider: "claude", ...(memory === "untold" ? {} : { memory: memory === "on", memory_told: MEMORY_DISCLOSURE_VERSION }) });
}

/** `hide_memory::MEMORY_DISCLOSURE_VERSION`, the disclosure an answer is for. */
const MEMORY_DISCLOSURE_VERSION = 3;

/** Where the daemon keeps Hide AI's choice under a home: the platform's state folder, `hide/ai.json`. */
/**
 * The same daemon started again as on a first run, with no Workspace in
 * front: a fixture made through the daemon brings its Workspace forward, so
 * its page would open on it. Open its page through `about:blank` afterwards
 * (docs/TESTING.md, Writing a Playwright e2e test, step 7).
 */
export async function asFirstRun(daemon: Daemon): Promise<Daemon> {
  return daemon.restart((stateDir) => {
    const file = path.join(stateDir, "workspace-views.json");
    const saved = JSON.parse(fs.readFileSync(file, "utf8")) as { workspaces: { last_used_unix_ms: number }[] };
    for (const workspace of saved.workspaces) workspace.last_used_unix_ms = 0;
    fs.writeFileSync(file, JSON.stringify(saved));
  });
}

/**
 * Seeds the delivery ledger of a stopped daemon's `stateDir` with `ledger`, a ledger in the JSON shape of
 * `delivery-ledger.json`: the file builds before the store kept it in, which the next start imports into a new
 * `delivery.sqlite3` as an update's first start does (docs/delivery.md, Persistence, clocks and limits).
 */
export function seedLedger(stateDir: string, ledger: string): void {
  for (const sidecar of ["", "-wal", "-shm"]) fs.rmSync(path.join(stateDir, `delivery.sqlite3${sidecar}`), { force: true });
  fs.writeFileSync(path.join(stateDir, "delivery-ledger.json"), ledger, { mode: 0o600 });
}

export function aiSettingsFile(home: string): string {
  const stateUnderHome = process.platform === "darwin" ? path.join("Library", "Application Support") : process.platform === "win32" ? path.join("AppData", "Local") : path.join(".local", "state");
  return path.join(home, stateUnderHome, "hide", "ai.json");
}

/** How long the core's minute lasts in a daemon started with `shortMinute`. */
export const FIXTURE_MINUTE_MS = 1_000;

/**
 * The environment of a daemon whose core keeps a short minute (`hide_core::minute`): agent sleep decides once in it, the
 * machine's memory is read four times in it, waits are passed six times in it, and one wait on free memory is let go in it.
 * A bell still waits for 30 s without a key, which no test shortens.
 * For a spec that crosses several of those passes: it waits for each pass and asserts the same order, without a real
 * minute per pass. The daemon reads it only under a HOME that carries the fixture marker (`hide_kit::layout::fixture_home`).
 */
export function shortMinute(engine: DaemonEngine): NodeJS.ProcessEnv {
  if (!engine.home) throw new Error("a short minute needs a fixture that names its HOME");
  fs.writeFileSync(path.join(engine.home, ".hide-e2e-device-home"), "");
  return { HIDE_TEST_MINUTE_MS: String(FIXTURE_MINUTE_MS) };
}

/** 100 ms ticks a started daemon is given to write its state file and answer /health: 30 s, three times the product's own bound. */
const START_WAIT_TICKS = 300;

async function launch(engine: DaemonEngine, label: string, dir: string, home: string, port: string, extraEnv: NodeJS.ProcessEnv, tied: boolean, bundledAt?: string): Promise<Daemon> {
  const env = inheritedFixtureEnv();
  const statePath = path.join(dir, "hide", "hided.json");
  fs.rmSync(statePath, { force: true });
  const binary = bundledAt ?? path.resolve("..", "target", "debug", fixtureExecutable("hided"));
  const daemonEnv: NodeJS.ProcessEnv = {
    ...env,
    ...fixtureHomeEnv(home),
    HIDE_STATE_DIR: path.join(dir, "hide"),
    HIDE_KEEP_ALIVE: "1",
    HIDE_PORT: port,
    HIDED_UI_DIR: path.resolve("dist"),
    // Catalog discovery probes every provider on hided's PATH, so use the
    // same controlled shim and system tools as the engine fixture.
    // Specs adding a shim prepend it to this path through extraEnv.
    PATH: engine.fixturePath,
    // `open_external` must not launch a GUI application on the runner.
    HIDE_OPEN_COMMAND: fixtureOpenCommand(engine.root),
    // A fixture never reaches the production relay or the account's own
    // Tailscale, whose door hided opens whenever a phone is paired or the QR
    // window wants a code: a spec with a phone gives its loopback relay
    // (`loopback-relay.ts`), and none runs a tailscale CLI.
    HIDE_RELAY_URL: "ws://127.0.0.1:9/ws",
    HIDE_TAILSCALE_BIN: path.join(dir, "no-tailscale"),
    ...engine.daemonEnv,
    ...extraEnv,
  };
  const child = spawnDaemon(binary, daemonEnv, tied);
  // A daemon that cannot be spawned (no debug build in this worktree) is an
  // error event; unheard, it kills the worker before any test cleanup runs.
  let spawnFailed = null as Error | null;
  child.once("error", (error) => {
    spawnFailed = error;
  });
  const logDir = process.env.HIDE_E2E_SCREENSHOT_DIR;
  if (logDir) {
    const log = fs.createWriteStream(path.join(logDir, `hided-${label}-${path.basename(dir)}.log`), { flags: "a" });
    // Two pipes share the file: the first stream to end must not close it
    // under the other's last write ("write after end" on a restart), so it
    // closes once the daemon's output has ended on both.
    child.stdout?.pipe(log, { end: false });
    child.stderr?.pipe(log, { end: false });
    child.once("close", () => log.end());
  }
  const exited = new Promise<void>((resolve) => child.once("exit", () => resolve()));
  // Panes started under the home keep their working folders locked on
  // Windows until their processes are gone, so the daemon's directory
  // (the home is inside it) is removed by the engine fixture's stop, after them.
  const removeDir = () => {
    // The daemon may still be writing its state file (and, with S3, staged
    // files) as it dies; removing the directory under it fails with ENOTEMPTY.
    for (let attempt = 0; attempt < 40; attempt += 1) {
      try {
        fs.rmSync(dir, { recursive: true, force: true });
        return;
      } catch {
        // Synchronous worker-exit cleanup cannot await a timer. Keep the
        // same 50 ms filesystem retry interval without a Unix child tool.
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
      }
    }
    fs.rmSync(dir, { recursive: true, force: true });
  };
  // A killed daemon on Windows keeps the folders it holds open (the checkouts
  // it watches) until it is gone, and the engine fixture's stop deletes the fixture root
  // next. So its tree is listed while it runs, then ended, and this returns
  // once none of it is left.
  const end = () => {
    if (process.platform !== "win32") {
      stopDaemon(child, binary, daemonEnv, dir);
      return;
    }
    if (!child.pid || child.exitCode !== null || child.signalCode !== null) {
      child.kill();
      return;
    }
    let tree: WindowsProcess[] = [];
    let failure: unknown;
    try { tree = windowsProcessTree(child.pid); } catch (error) { failure = error; }
    child.kill();
    endWindowsProcesses(tree);
    if (failure !== undefined) throw failure;
  };
  // The directory goes only after the daemon's end is confirmed: one that
  // throws keeps it, named in the error.
  // The own engine's pane holders outlive a daemon by design, so a restart
  // keeps them for the next daemon to adopt, and only the fixture's end
  // ends them, after the daemon and before its folders go.
  const { stop, disown } = ownUntilWorkerExit(() => {
    end();
    if (logDir) keepHolderLogs(path.join(dir, "hide"), path.join(logDir, `holders-${label}-${path.basename(dir)}.log`));
    endPaneHolders(path.join(dir, "hide"), holderEnding);
    engine.afterStop(removeDir);
  });
  // The product itself gives a started daemon `HEALTHY_WITHIN` (10 s, `hided/src/cli.rs`) to answer
  // /health, and a loaded Windows runner needs most of it, so this waits at least that long. A daemon
  // that has already exited is named at once instead of after the bound.
  let exitedWith = null as string | null;
  child.once("exit", (code, signal) => {
    exitedWith = signal ? `signal ${signal}` : `code ${code}`;
  });
  for (let i = 0; i < START_WAIT_TICKS; i += 1) {
    if (spawnFailed) {
      stop();
      throw new Error(`hided did not start from ${binary}: ${spawnFailed.message}; run cargo build -p hided in this worktree`);
    }
    if (exitedWith !== null && !fs.existsSync(statePath)) {
      stop();
      throw new Error(`hided exited with ${exitedWith} before it wrote a state file; its output is in hided-${label}-${path.basename(dir)}.log under HIDE_E2E_SCREENSHOT_DIR`);
    }
    if (fs.existsSync(statePath)) {
      try {
        // The file may be mid-write on the first read; the next tick reads it whole.
        const state = JSON.parse(fs.readFileSync(statePath, "utf8")) as { port: number; token: string };
        const origin = `http://127.0.0.1:${state.port}`;
        if ((await fetch(`${origin}/health`)).ok) {
          const hostId = fs.readFileSync(path.join(dir, "hide", "host-id"), "utf8").trim();
          const node = (JSON.parse(fs.readFileSync(path.join(dir, "hide", "node.json"), "utf8")) as { node: string }).node;
          const restart = async (beforeStart?: (stateDir: string) => void | Promise<void>) => {
            // A restart ends only the daemon. Windows fixture teardown's
            // descendant sweep would also kill the holders it must adopt.
            stopDaemon(child, binary, daemonEnv, dir);
            await exited;
            await beforeStart?.(path.join(dir, "hide"));
            // The next daemon takes over the directory and its removal.
            disown();
            const restarted = await launch(engine, label, dir, home, String(state.port), extraEnv, tied, bundledAt);
            try {
              // /health proves the listener is back, not that the core has
              // adopted the holders and resolved its saved Workspace. Keep
              // every restart caller behind the same snapshot boundary.
              const control = await connectControl(restarted);
              try {
                await control.until((rest) => {
                  // This fixture is also compiled by the desktop host's
                  // non-JSX project; read just the wire fields needed here.
                  const snapshot = rest as {
                    status?: { engine?: { state: string } };
                    ui_state?: { focused_checkout_id?: string | null };
                    workspace_view?: unknown;
                  };
                  return snapshot.status?.engine?.state === "connected"
                    && (!snapshot.ui_state?.focused_checkout_id || Boolean(snapshot.workspace_view));
                }, "the restarted core's engine and saved Workspace");
              } finally {
                control.close();
              }
              return restarted;
            } catch (error) {
              throw afterCleanup(error, restarted.stop);
            }
          };
          return { pid: child.pid!, origin, token: state.token, home: fs.realpathSync(home), stateDir: path.join(dir, "hide"), hostId, node, stop, restart };
        }
      } catch {
        /* still starting */
      }
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  stop();
  const wrote = fs.existsSync(statePath);
  throw new Error(`hided ${wrote ? "wrote a state file but did not answer /health" : "did not write a state file"} within ${(START_WAIT_TICKS * 100) / 1000} s`);
}

/**
 * Gives the daemon's private HOME an ssh config with one Host, so Add device has an entry to
 * choose. The host name is reserved for documentation and never resolves, which keeps the
 * device registered and unreachable; hided reads this file and the operator's own is untouched.
 */
export function writeSshHost(daemon: Daemon, alias: string): void {
  const dir = path.join(daemon.home, ".ssh");
  fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
  fs.writeFileSync(path.join(dir, "config"), `Host ${alias}\n  HostName ${alias}.invalid\n  User e2e\n`, { mode: 0o600 });
}
