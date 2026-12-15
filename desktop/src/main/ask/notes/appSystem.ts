// Which app a window is of, and that app's version, as the system says them:
// on macOS its bundle id and version, asked of AppKit through the system's
// own `osascript` (no permission: nothing of a window is read); on Windows
// its program's name, which the window list already gives, and its file's
// version, asked through the system's PowerShell. Asked once per running app:
// an app that updates starts again as another process.

import { SerialChild } from "../serial";

/** The part of a listed window that says whose it is. */
export type AppWindow = { app_name: string; pid: number };

/** `key` names the app for good; `name` is how it is shown. */
export type AppIdentity = { key: string; name: string };

type Asked = { id: string | null; version: string | null };

/** `osascript` measured about 40 ms, and a pick waits for it beside its window's read; PowerShell takes 1 to 2 s and no pick waits for it. */
const ASK_TIMEOUT_MS = { mac: 3_000, win: 6_000 } as const;
/** Running apps remembered at most; past it the one asked about first goes. */
const MAX_ASKED = 32;

const MAC_SCRIPT = `ObjC.import("AppKit");
function run(argv) {
  const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(Number(argv[0]));
  if (app.isNil()) return "";
  const bundle = app.bundleURL.isNil() ? null : $.NSBundle.bundleWithURL(app.bundleURL);
  const version = bundle && !bundle.isNil() ? ObjC.unwrap(bundle.objectForInfoDictionaryKey("CFBundleShortVersionString")) : null;
  return JSON.stringify({ id: ObjC.unwrap(app.bundleIdentifier) ?? null, version: version ?? null });
}`;

const winCommand = (pid: number): string => `$v = (Get-Process -Id ${pid}).MainModule.FileVersionInfo.ProductVersion; ConvertTo-Json -Compress @{ id = $null; version = $v }`;

/** The answer either system's command printed, or null for anything else. */
export function parseAsked(stdout: string): Asked | null {
  try {
    const value: unknown = JSON.parse(stdout.trim());
    if (typeof value !== "object" || value === null) return null;
    const { id, version } = value as { id?: unknown; version?: unknown };
    const text = (one: unknown) => (typeof one === "string" && one.trim() !== "" ? one.trim().slice(0, 256) : null);
    return { id: text(id), version: text(version) };
  } catch {
    return null;
  }
}

export class AppSystem {
  private readonly child = new SerialChild(undefined, 16);
  private readonly asked = new Map<string, Promise<Asked | null>>();

  constructor(
    private readonly platform: NodeJS.Platform,
    private readonly env: () => Record<string, string | undefined>,
  ) {}

  /** Which app `window` is of, or null when the system did not say. */
  async identity(window: AppWindow): Promise<AppIdentity | null> {
    const name = window.app_name.trim();
    if (this.platform === "win32") return name ? { key: name.toLowerCase(), name } : null;
    const asked = await this.ask(window);
    if (!asked) return null;
    // A program run outside a bundle has no id of its own: its name is all that tells it.
    return asked.id ? { key: asked.id, name: name || asked.id } : name ? { key: `name:${name}`, name } : null;
  }

  async version(window: AppWindow): Promise<string | null> {
    return (await this.ask(window))?.version ?? null;
  }

  stop(): Promise<void> {
    return this.child.stop();
  }

  private ask(window: AppWindow): Promise<Asked | null> {
    const process = `${window.pid}:${window.app_name}`;
    const known = this.asked.get(process);
    if (known) return known;
    const asked = this.run(window.pid).then((answer) => {
      // One that failed is asked again the next time.
      if (!answer) this.asked.delete(process);
      return answer;
    });
    this.asked.set(process, asked);
    if (this.asked.size > MAX_ASKED) this.asked.delete(this.asked.keys().next().value!);
    return asked;
  }

  private async run(pid: number): Promise<Asked | null> {
    if (!Number.isSafeInteger(pid) || pid <= 0) return null;
    const [file, args] =
      this.platform === "win32"
        ? (["powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", winCommand(pid)]] as const)
        : (["/usr/bin/osascript", ["-l", "JavaScript", "-e", MAC_SCRIPT, String(pid)]] as const);
    const result = await this.child.run(file, args, this.platform === "win32" ? ASK_TIMEOUT_MS.win : ASK_TIMEOUT_MS.mac, this.env).catch(() => null);
    return result?.code === 0 ? parseAsked(result.stdout) : null;
  }
}
