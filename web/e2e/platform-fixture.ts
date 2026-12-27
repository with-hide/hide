// Native spellings for the isolated e2e homes and tools. The home/state
// contract is hide-platform::host; a filesystem socket path is accepted
// on every OS and mapped to a named pipe on Windows.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { runBounded } from "./bounded-child";
import { endWindowsTree, listWindowsTree, type WindowsProcess } from "./process-tree";
import { copyFixtureShim, fixtureShimPath } from "./shims/build";

export type { WindowsProcess };

export const fixtureExecutable = (name: string): string => `${name}${process.platform === "win32" ? ".exe" : ""}`;

/**
 * A new private folder named `prefix` and six more characters, for a fixture's
 * HOME and state folder. It is directly under `/tmp` on Unix: a socket below a
 * state folder has to fit a Unix socket path (104 bytes on macOS), over half of
 * which macOS's own temporary folder takes, and the daemon reads a test-only
 * setting only under a HOME there (`hide_kit::layout::fixture_home`). Windows
 * names pipes, which have no such limit.
 */
export const shortFixtureRoot = (prefix: string): string => fs.realpathSync.native(fs.mkdtempSync(path.join(process.platform === "win32" ? os.tmpdir() : "/tmp", prefix)));

/**
 * Whether a pane's holder says which rows soft-wrap (`WRAP_OSC`,
 * `web/src/terminalWrap.ts`). A Windows holder says none: ConPTY places a
 * wrapped line's rows itself and does not reliably leave a soft wrap
 * (docs/INSTALL.md, What each system supports), so there a plain URL that
 * fills its row is read as running on into the next.
 */
export const holderSoftWraps = process.platform !== "win32";

/** The label the item that hands a file to the system's file manager has here (`revealLabel`, `web/src/revealExternal.ts`). */
export const revealMenuLabel = ({ darwin: "Reveal in Finder", win32: "Reveal in File Explorer", linux: "Open Containing Folder" } as Record<string, string>)[process.platform] ?? "Show in File Manager";

/** Whether a spec can capture its candidate's own native window: `screencapture -l` and the CoreGraphics window list are macOS's. */
export const nativeWindowCapture = process.platform === "darwin";

/**
 * Puts the fixture's own programs in `bin` (the `claude` stand-in, and on
 * Windows the opener and the process lister the fixtures call) and returns
 * the PATH every fixture pane and daemon runs with, `bin` first and the
 * system's tools after it, on either engine.
 */
export function fixturePrograms(bin: string): string {
  copyFixtureShim("claude-shim", path.join(bin, fixtureExecutable("claude")));
  if (process.platform === "win32") {
    copyFixtureShim("noop", path.join(bin, "hide-open.exe"));
    copyFixtureShim("hide-children", path.join(bin, "hide-children.exe"));
  }
  return fixtureToolPath(bin);
}

/**
 * Where a client reaches the local stream a `socket` path names: the path
 * itself on Unix, the pipe `\\.\pipe\<path>` on Windows (hide-platform's
 * `ipc` makes the same mapping, so a fixture standing in front of that stream
 * listens and connects there).
 */
export const localEndpoint = (socket: string): string => (process.platform === "win32" ? `\\\\.\\pipe\\${socket}` : socket);

// `launcher.c` (built once, e2e/shims/build.ts) runs the Node script next to it
// that shares its name: `name.exe` runs `name.js`, interpreted by the program
// its first line (`#!<path>`) names, with the arguments it was given, and
// exits with that program's status.

/**
 * An executable `name` in `dir` that runs the Node `script`, the same way on
 * every system: Unix runs the file through its interpreter line, and Windows,
 * which cannot run a script by name, gets `name.exe`, one compiled launcher
 * copied beside `name.js`. Returns the executable's path. The script reads
 * its arguments from `process.argv.slice(2)`.
 */
export function fixtureProgram(dir: string, name: string, script: string): string {
  fs.mkdirSync(dir, { recursive: true });
  const body = `#!${process.execPath}\n${script}`;
  if (process.platform !== "win32") {
    const executable = path.join(dir, name);
    fs.writeFileSync(executable, body, { mode: 0o755 });
    return executable;
  }
  fs.writeFileSync(path.join(dir, `${name}.js`), body);
  const executable = path.join(dir, `${name}.exe`);
  copyFixtureShim("launcher", executable);
  return executable;
}

/**
 * A command `name` in `dir` that runs the Node `script`, as npm installs a
 * package's command on each system: Unix gets the script itself behind its
 * interpreter line, and Windows npm's own `.cmd` launcher (the platform
 * layer's fixture, `hide-platform/tests/fixtures/launchers/npm-script.cmd`)
 * over the script in the package's folder, with Node beside it. Returns the
 * file a search of the `PATH` finds.
 */
export function fixtureNpmCommand(dir: string, name: string, script: string): string {
  if (process.platform !== "win32") return fixtureProgram(dir, name, script);
  const folder = path.join(dir, "node_modules", name);
  fs.mkdirSync(folder, { recursive: true });
  fs.writeFileSync(path.join(folder, "cli.js"), script);
  fs.writeFileSync(path.join(folder, "package.json"), JSON.stringify({ name, bin: { [name]: "cli.js" } }));
  const node = path.join(dir, "node.exe");
  if (!fs.existsSync(node)) fs.copyFileSync(process.execPath, node);
  const template = fs.readFileSync(path.resolve("..", "hide-platform", "tests", "fixtures", "launchers", "npm-script.cmd"), "utf8");
  const target = "..\\@openai\\codex\\bin\\codex.js";
  if (!template.includes(target)) throw new Error("npm's launcher fixture no longer names the script this helper replaces");
  const launcher = path.join(dir, `${name}.cmd`);
  // The checkout decides the fixture's line ends; npm writes CRLF, and the reader matches the template whole.
  fs.writeFileSync(launcher, template.replace(target, `node_modules\\${name}\\cli.js`).replace(/\r?\n/g, "\r\n"));
  return launcher;
}

/** What the system says a running process has used: cumulative CPU seconds and resident memory. */
export function processUsage(pid: number): { cpuSeconds: number; rssKiB: number } {
  if (process.platform === "win32") {
    const [cpu, bytes] = powershell(`$p = Get-Process -Id ${pid}; "$($p.TotalProcessorTime.TotalSeconds) $($p.WorkingSet64)"`).trim().split(" ");
    return { cpuSeconds: Number(cpu), rssKiB: Number(bytes) / 1024 };
  }
  const [time, rss] = execFileSync("/bin/ps", ["-p", String(pid), "-o", "time=,rss="], { encoding: "utf8" }).trim().split(/\s+/);
  return { cpuSeconds: time!.split(":").map(Number).reduce((sum, part) => sum * 60 + part, 0), rssKiB: Number(rss) };
}

/** Windows environment keys are case-insensitive, including Path/PATH. */
export function inheritedFixtureEnv(): Record<string, string> {
  return Object.fromEntries(Object.entries(process.env).flatMap(([key, value]) => {
    const canonical = process.platform === "win32" ? key.toUpperCase() : key;
    if (value === undefined || ["HERDR_", "HIDE_", "ELECTRON_", "HCOORD_", "SASU_"].some((prefix) => key.toUpperCase().startsWith(prefix))) return [];
    return [[canonical, value]];
  }));
}

/** Move native home lookups and CLI credential discovery together. */
export function fixtureHomeEnv(home: string): Record<string, string> {
  // Disable-only marker: works on every OS and with the shipped build token.
  // It grants none of the privileged device fixture's service-control rights.
  fs.mkdirSync(path.join(home, ".hide"), { recursive: true });
  fs.writeFileSync(path.join(home, ".hide", "product-analytics-disabled"), "");
  const windows: Record<string, string> = process.platform === "win32" ? {
    USERPROFILE: home,
    APPDATA: path.join(home, "AppData", "Roaming"),
    LOCALAPPDATA: path.join(home, "AppData", "Local"),
  } : {};
  for (const dir of Object.values(windows)) fs.mkdirSync(dir, { recursive: true });
  return {
    HOME: home,
    ...windows,
    XDG_CONFIG_HOME: path.join(home, ".config"),
    XDG_STATE_HOME: path.join(home, ".local", "state"),
    CLAUDE_CONFIG_DIR: path.join(home, ".claude"),
    CODEX_HOME: path.join(home, ".codex"),
    // The background fetch runs `git fetch origin` for every registered repository; a fixture's
    // `https://github.com/example/...` origin is refused as a transport here and never reaches the network.
    GIT_ALLOW_PROTOCOL: "file",
    // Turning Desk on runs `npm ci` for its agents' adapters; offline, npm answers from the
    // fixture home's empty cache and fails at once, so a test never downloads an adapter.
    npm_config_offline: "true",
  };
}

/**
 * The fixture HOME's login shell puts `toolPath` first, as an account's own
 * startup files put the folders it installs into first. A daemon starts the
 * programs it names (`gh`, `git`, Hide AI's agents) from that shell's PATH
 * before its own (`hide_platform::programs`), and macOS's `path_helper` puts
 * the system's folders, with a runner's own `gh` and `git`, ahead of the PATH
 * a shell was handed, so without this a shim on the fixture PATH loses to the
 * runner's program. Windows asks no login shell.
 */
export function fixtureLoginShellPath(home: string, toolPath: string): void {
  if (process.platform === "win32") return;
  fs.mkdirSync(home, { recursive: true });
  const quote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;
  const posix = `PATH=${quote(toolPath)}:"$PATH"\nexport PATH\n`;
  for (const file of [".zprofile", ".bash_profile", ".profile"]) fs.writeFileSync(path.join(home, file), posix);
  const fish = path.join(home, ".config", "fish", "config.fish");
  fs.mkdirSync(path.dirname(fish), { recursive: true });
  fs.writeFileSync(fish, `set -gx PATH ${toolPath.split(path.delimiter).map(quote).join(" ")} $PATH\n`);
}

/** System tools only: do not append the account's agent-provider PATH. */
export function fixtureToolPath(bin: string): string {
  if (process.platform !== "win32") return [bin, "/usr/bin", "/bin", "/usr/sbin", "/sbin"].join(path.delimiter);
  const env = inheritedFixtureEnv();
  const system = env.SYSTEMROOT;
  const programs = env.PROGRAMFILES;
  if (!system || !path.isAbsolute(system) || !programs || !path.isAbsolute(programs)) throw new Error("Windows fixture needs absolute SystemRoot and ProgramFiles for its controlled system-tool PATH");
  return [bin, path.join(system, "System32"), system, path.join(system, "System32", "WindowsPowerShell", "v1.0"), path.join(programs, "Git", "cmd"), path.join(programs, "Git", "usr", "bin")].join(path.delimiter);
}

/** The Unix no-op has no native Windows counterpart; use the compiled shim. */
export function fixtureOpenCommand(root?: string, privateRoot?: string): string {
  if (process.platform !== "win32") return "/usr/bin/true";
  if (!root && !privateRoot) throw new Error("Windows fixture opener needs a private root");
  const command = path.join((root ?? privateRoot)!, "bin", fixtureExecutable("hide-open"));
  // Unit/private-home fixtures need no engine. Give those homes the
  // same native no-op without falling back to an account's GUI opener.
  if (!root) {
    fs.mkdirSync(path.dirname(command), { recursive: true });
    copyFixtureShim("noop", command);
  }
  if (!fs.existsSync(command)) throw new Error(`Windows fixture opener is missing: ${command}`);
  return command;
}

const powershell = (script: string, env: NodeJS.ProcessEnv = {}): string =>
  execFileSync("powershell.exe", ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", `$ErrorActionPreference = 'Stop'\n${script}`], {
    env: { ...process.env, ...env },
    encoding: "utf8",
    timeout: 30_000,
    maxBuffer: 1024 * 1024,
    windowsHide: true,
  });

/**
 * What holds TCP connections on this Windows machine now: the total, the
 * count in each state, the ten process names holding the most, the dynamic
 * port range those connections draw from, and the kernel's nonpaged pool
 * beside the memory still available. Chromium's `ERR_NO_BUFFER_SPACE`
 * (WSAENOBUFS) on a loopback connect to a test's hided left nothing saying
 * who held the sockets, and when the count turned out far below the port range
 * (with-hide/hide-private#296), nothing saying whether the kernel's own buffer
 * memory ran short; `windows-sockets-reporter.ts` prints this when a test
 * attempt fails.
 */
export function windowsTcpSummary(): string[] {
  return powershell(`
    $connections = @(Get-NetTCPConnection)
    $names = @{}
    foreach ($process in Get-Process) { $names[[int]$process.Id] = $process.ProcessName }
    "TCP connections: $($connections.Count)"
    "by state: " + (($connections | Group-Object State | Sort-Object Count -Descending | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', ')
    "by process: " + (($connections | ForEach-Object { $name = $names[[int]$_.OwningProcess]; if ($name) { $name } else { "pid $($_.OwningProcess)" } } |
      Group-Object | Sort-Object Count -Descending | Select-Object -First 10 | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', ')
    $ports = Get-NetTCPSetting -SettingName Internet
    "dynamic ports: $($ports.DynamicPortRangeStartPort)-$($ports.DynamicPortRangeStartPort + $ports.DynamicPortRangeNumberOfPorts - 1)"
    $memory = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory
    "memory: nonpaged pool $([math]::Round($memory.PoolNonpagedBytes / 1MB)) MB, available $($memory.AvailableMBytes) MB"
  `).split(/\r?\n/).filter(Boolean);
}

/**
 * The eight processes that have used the most processor time on this Windows
 * machine, with their seconds and resident memory, and the memory still
 * available. A unit test that ran in half a second on every other run timed
 * out at 5 s on a Windows runner beside the files running with it
 * (with-hide/hide-private issue 354); `unit-failure-reporter.ts` prints this
 * when a unit test fails, so the next one says what else held the machine.
 */
export function windowsBusiestProcesses(): string[] {
  return powershell(`
    "busiest: " + ((Get-Process | Sort-Object CPU -Descending | Select-Object -First 8 | ForEach-Object {
      "$($_.ProcessName) $([math]::Round($_.CPU)) s $([math]::Round($_.WorkingSet64 / 1MB)) MB" }) -join ', ')
    "available memory: $((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB -as [int]) MB"
  `).split(/\r?\n/).filter(Boolean);
}

/** `pid` and its live descendants, as the fixtures' `hide-processes` lists them (`listWindowsTree`). */
export function windowsProcessTree(pid: number): WindowsProcess[] {
  return listWindowsTree(fixtureShimPath("hide-processes"), pid);
}

/**
 * Ends every `vctip.exe` and returns their pids once each has exited. MSVC's
 * compiler and linker start that telemetry helper and leave it running after
 * a build, still naming as its parent a linker that has exited; Windows
 * reuses that pid, and a pane shell that gets it has the helper for a child,
 * so Herdr 0.9.1, which counted a shell's children by parent pid alone, refused
 * `agent start` there for as long as the helper runs. Throws naming the
 * survivors after five seconds.
 */
export function endVctip(): number[] {
  const ended = powershell(`
    $found = @(Get-Process -Name vctip -ErrorAction SilentlyContinue)
    foreach ($process in $found) { Stop-Process -InputObject $process -Force -ErrorAction SilentlyContinue }
    if ($found.Count -gt 0) { Wait-Process -InputObject $found -Timeout 5 }
    ConvertTo-Json -Compress -InputObject @($found | ForEach-Object { $_.Id })
  `);
  return JSON.parse(ended) as number[];
}

/**
 * The longest a program's first start may take before the first test: a cold
 * runner took 46 s, and a start that outlasts this has stopped, not slowed.
 */
const FIRST_START_MS = 120_000;

/**
 * What a Windows run settles once, after its last compile and before its
 * first test, for both e2e entry points (`web/e2e/global-setup.ts`,
 * `desktop/e2e/global-setup.ts`); returns the lines to print.
 *
 * First it pays the job's first Windows PowerShell start, shaped like the
 * start Herdr made of an agent from a cmd.exe pane before #2069: `powershell.exe -NoLogo
 * -NoProfile -EncodedCommand` of `& '<name>'`, a program found by its bare
 * name on `PATH` (Herdr's `interactive_shell_command`). That first start reads
 * PowerShell from a cold runner disk: the desktop lane ran no PowerShell
 * before its first test, whose two `agent start`s then took 46 s against
 * their 30 s bound while every later start in the job took 0.35 s
 * (with-hide/hide-private#256). It pays the first start of the debug
 * `hided` both fixtures start (the desktop bundle links it) the same way
 * (docs/TESTING.md, Writing a Rust test, rule 8): the desktop lane's first
 * test, the job's first start of that new build, saw its start take 24 s,
 * past `hide connect`'s 10 s for a step, where a later start takes under a
 * second. `packageDir` is the running config's folder (`web` or `desktop`).
 * Then it ends the compilers' `vctip.exe` (`endVctip`).
 */
export async function prepareWindowsRun(packageDir: string): Promise<string[]> {
  const noop = fixtureShimPath("noop");
  const encoded = Buffer.from(`& '${path.basename(noop)}'`, "utf16le").toString("base64");
  const started = Date.now();
  const launched = await runBounded("powershell.exe", ["-NoLogo", "-NoProfile", "-EncodedCommand", encoded], {
    timeoutMs: FIRST_START_MS,
    outputBytes: 1024 * 1024,
    processTool: fixtureShimPath("hide-processes"),
    env: { ...process.env, PATH: [path.dirname(noop), process.env.PATH].filter(Boolean).join(path.delimiter) },
  });
  if (launched.status !== 0) throw new Error(`the first agent-shaped PowerShell launch exited ${launched.status}: ${launched.stderr || launched.stdout}`);
  const lines = [`paid the first agent-shaped PowerShell launch in ${((Date.now() - started) / 1000).toFixed(1)} s before the first test`];
  const hided = path.resolve(packageDir, "..", "target", "debug", fixtureExecutable("hided"));
  if (fs.existsSync(hided)) {
    const begun = Date.now();
    const first = await runBounded(hided, ["node", "--version"], { timeoutMs: FIRST_START_MS, outputBytes: 1024 * 1024, processTool: fixtureShimPath("hide-processes") });
    if (first.status !== 0) throw new Error(`the debug hided's first start exited ${first.status}: ${first.stderr || first.stdout}`);
    lines.push(`paid the debug hided's first start in ${((Date.now() - begun) / 1000).toFixed(1)} s before the first test`);
  } else lines.push(`no debug hided at ${hided} to start first`);
  const ended = endVctip();
  if (ended.length > 0) lines.push(`ended vctip.exe ${ended.join(", ")} before the first test`);
  return lines;
}

/**
 * How a pane's holder is ended on this system, for `endPaneHolders`. On
 * Windows its record's pid can already be another program's, so it is ended
 * by that pid and start time together; elsewhere the holder's own command
 * line tells it.
 */
export const holderEnding = process.platform === "win32" ? { endTree: (id: number, created: string) => endWindowsProcesses([{ id, created }]) } : {};

/** Ends `owned` and what they started, and given `root` what runs from under it, with the fixtures' `hide-processes` (`endWindowsTree`). */
export function endWindowsProcesses(owned: WindowsProcess[], root?: string): void {
  endWindowsTree(fixtureShimPath("hide-processes"), owned, root);
}
