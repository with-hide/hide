// Windows' visible window frames. agent-desktop lists a window's bounds as
// GetWindowRect gives them, with the invisible resize border (9 px left, right
// and bottom at 150%, report-round3-context); what a person sees, and what a
// window's own picture shows, is DWM's extended frame. Neither Electron nor
// agent-desktop exposes it, so the app asks the system's own PowerShell once
// per press for the listed windows (no new dependency), in parallel with the
// read and bounded by a deadline; only the bundle waits for it. A window it
// gave no frame for keeps the list's bounds, and the bundle says so.

import type { AdRect } from "./agentDesktop";
import { SerialChild } from "./serial";

/** Frames read past this keep the list's bounds; PowerShell's start and Add-Type measured about 1 to 2 s. */
export const FRAMES_DEADLINE_MS = 4_000;
/** Windows asked about at most per press: the pick offers no more (`ask/askHost.ts`). */
export const MAX_FRAMES = 24;

/**
 * Prints `{"<hwnd>":[x,y,width,height]}` for each window handle given, in
 * physical pixels: the process is made DPI aware first, as agent-desktop's
 * own reads are. DWMWA_EXTENDED_FRAME_BOUNDS is attribute 9.
 */
export const FRAME_FUNCTION = "function Get-HideFrame($r) { ,@($r.L, $r.T, ($r.R - $r.L), ($r.B - $r.T)) }";

export const FRAMES_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  // Each subtraction in its own parentheses: PowerShell binds the comma before `-`, so `$r.R - $r.L` inside a list subtracts from an array.
  FRAME_FUNCTION,
  "Add-Type -Namespace HideAsk -Name Dwm -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); [DllImport(\"dwmapi.dll\")] public static extern int DwmGetWindowAttribute(System.IntPtr h, int a, out RECT r, int s); public struct RECT { public int L, T, R, B; }'",
  "[HideAsk.Dwm]::SetProcessDPIAware() | Out-Null",
  "$out = @{}",
  "foreach ($h in $args) { $r = New-Object HideAsk.Dwm+RECT; if ([HideAsk.Dwm]::DwmGetWindowAttribute([System.IntPtr][long]$h, 9, [ref]$r, 16) -eq 0) { $out[[string]$h] = Get-HideFrame $r } }",
  "$out | ConvertTo-Json -Compress",
].join("; ");

/** The command PowerShell runs: the script as a block, called with the handles. */
export function framesCommand(handles: readonly string[]): string {
  if (!handles.every((handle) => /^\d+$/.test(handle))) throw new Error("a window handle is digits only");
  return `& { ${FRAMES_SCRIPT} } ${handles.join(" ")}`;
}

/** The window handle in agent-desktop's Windows id (`w-<hwnd>`). */
export function handleOf(id: string): string | null {
  return /^w-(\d+)$/.exec(id)?.[1] ?? null;
}

/** The frames PowerShell printed, by agent-desktop window id; frames that are not four whole numbers with a size are left out. */
export function parseFrames(stdout: string): Map<string, AdRect> {
  const frames = new Map<string, AdRect>();
  let value: unknown;
  try {
    value = JSON.parse(stdout.trim() || "{}");
  } catch {
    return frames;
  }
  if (typeof value !== "object" || value === null) return frames;
  for (const [handle, rect] of Object.entries(value)) {
    if (!Array.isArray(rect) || rect.length !== 4 || !rect.every((n) => Number.isInteger(n))) continue;
    const [x, y, width, height] = rect as number[];
    if (width! > 0 && height! > 0) frames.set(`w-${handle}`, { x: x!, y: y!, width: width!, height: height! });
  }
  return frames;
}

export class WindowFrames {
  private readonly child = new SerialChild();
  private readonly env: () => Record<string, string | undefined>;

  // A plain field, not a parameter property, so a check can import this file with Node's type stripping.
  constructor(env: () => Record<string, string | undefined>) {
    this.env = env;
  }

  /**
   * The visible frames of the windows agent-desktop names, or an empty map
   * when PowerShell gave none in time; a read still running for an earlier
   * pick is waited for (it was cancelled when that pick ended), never skipped.
   */
  async read(ids: readonly string[]): Promise<Map<string, AdRect>> {
    const handles = ids.map(handleOf).filter((handle): handle is string => handle !== null).slice(0, MAX_FRAMES);
    if (handles.length === 0) return new Map();
    // `-Command` passes no arguments to its text, so the script is a block called with the handles (digits only).
    const result = await this.child.run("powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", framesCommand(handles)], FRAMES_DEADLINE_MS, this.env).catch(() => null);
    return result && result.code === 0 && !result.truncated ? parseFrames(result.stdout) : new Map();
  }

  /** The pick ended: the read in flight, if any, ends. */
  cancel(): void {
    this.child.cancel();
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}
