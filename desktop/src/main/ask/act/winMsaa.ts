// Windows background fallbacks for apps that ignore or steal focus on UIA:
//   1. MSAA `IAccessible.set_accValue` for writing an edit box (KakaoTalk,
//      (0/934 foreground/focus/pointer changes).
//   2. `PostMessage(hwnd, WM_MOUSEWHEEL / WM_MOUSEHWHEEL)` for scrolling a
//      window that exposes no UIA ScrollPattern or scrollbar.
//
// Both run through the system PowerShell via `SerialChild` -> `spawn.ts` with a
// tight deadline. The script goes as `-EncodedCommand` (UTF-16LE, base64) and
// the text as a base64 environment variable, so no command line quoting or
// code page touches either: a `-Command` string lost the C# helper's quotes
// on the way (seen on a Windows 11 laptop, 2026-12-15). Nothing here runs
// outside Windows.

import type { AdRect } from "../agentDesktop";
import { SerialChild } from "../serial";
import { handleOf } from "../winFrames";
import type { ActDirection } from "./contract";

export const WIN_ACT_DEADLINE_MS = 4_000;

/** Bounds tolerance in physical pixels when matching the MSAA edit control. */
const BOUNDS_TOLERANCE_PX = 4;

/** MSAA's `IAccessible` as C# declares it, inside `namespace HideAct { … }`: shared by every helper that reads it. */
export const IACCESSIBLE_CS: readonly string[] = [
  "  [ComImport, Guid(\"618736e0-3c3d-11cf-810c-00aa00389b71\"), InterfaceType(ComInterfaceType.InterfaceIsDual)]",
  "  public interface IAccessible {",
  "    [DispId(-5000)] object accParent { get; }",
  "    [DispId(-5001)] int accChildCount { get; }",
  "    [DispId(-5002)] object get_accChild(object varChild);",
  "    [DispId(-5003)] string get_accName(object varChild);",
  "    [DispId(-5004)] string get_accValue(object varChild);",
  "    [DispId(-5005)] string get_accDescription(object varChild);",
  "    [DispId(-5006)] object get_accRole(object varChild);",
  "    [DispId(-5007)] object get_accState(object varChild);",
  "    [DispId(-5008)] string get_accHelp(object varChild);",
  "    [DispId(-5009)] int get_accHelpTopic(out string pszHelpFile, object varChild);",
  "    [DispId(-5010)] string get_accKeyboardShortcut(object varChild);",
  "    [DispId(-5011)] object accFocus { get; }",
  "    [DispId(-5012)] object accSelection { get; }",
  "    [DispId(-5013)] string get_accDefaultAction(object varChild);",
  "    [DispId(-5014)] void accSelect(int flagsSelect, object varChild);",
  "    [DispId(-5015)] void accLocation(out int pxLeft, out int pyTop, out int pcxWidth, out int pcyHeight, object varChild);",
  "    [DispId(-5016)] object accNavigate(int navDir, object varStart);",
  "    [DispId(-5017)] object accHitTest(int xLeft, int yTop);",
  "    [DispId(-5018)] void accDoDefaultAction(object varChild);",
  "    [DispId(-5003)] void set_accName(object varChild, string szName);",
  "    [DispId(-5004)] void set_accValue(object varChild, string szValue);",
  "  }",
];

/**
 * C# helper compiled once inside PowerShell to locate the unique editable MSAA
 * element (`ROLE_SYSTEM_TEXT = 0x2A`) matching the target rectangle and write
 * `accValue` without changing foreground window, focus, or pointer.
 */
const MSAA_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  "$code = @'",
  "using System;",
  "using System.Collections.Generic;",
  "using System.Runtime.InteropServices;",
  "using System.Text;",
  "namespace HideAct {",
  ...IACCESSIBLE_CS,
  "  public static class Msaa {",
  "    [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();",
  "    [DllImport(\"oleacc.dll\")] static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object acc);",
  "    [DllImport(\"oleacc.dll\")] static extern int AccessibleChildren(IAccessible container, int start, int count, [Out] object[] children, out int obtained);",
  "    const int ROLE_TEXT = 0x2A;",
  "    const int STATE_READONLY = 0x40;",
  "    const int STATE_INVISIBLE = 0x8000;",
  "    const int STATE_UNAVAILABLE = 0x1;",
  "    public static string SetValue(long hwndVal, int x, int y, int w, int h, int tol, string text) {",
  "      SetProcessDPIAware();",
  "      Guid iid = new Guid(\"618736e0-3c3d-11cf-810c-00aa00389b71\");",
  "      object rootObj;",
  "      if (AccessibleObjectFromWindow(new IntPtr(hwndVal), 0xFFFFFFFCu, ref iid, out rootObj) != 0) return \"no_root\";",
  "      IAccessible root = rootObj as IAccessible;",
  "      if (root == null) return \"no_root\";",
  "      var matches = new List<Tuple<IAccessible, object>>();",
  "      var stack = new Stack<Tuple<IAccessible, int>>();",
  "      stack.Push(Tuple.Create(root, 0));",
  "      int visited = 0;",
  "      while (stack.Count > 0 && visited < 400) {",
  "        var item = stack.Pop();",
  "        var acc = item.Item1; int depth = item.Item2;",
  "        visited++;",
  "        Check(acc, 0, x, y, w, h, tol, matches);",
  "        if (depth >= 12) continue;",
  "        int count = 0;",
  "        try { count = acc.accChildCount; } catch { continue; }",
  "        if (count <= 0 || count > 200) continue;",
  "        object[] kids = new object[count];",
  "        int got = 0;",
  "        if (AccessibleChildren(acc, 0, count, kids, out got) != 0) continue;",
  "        for (int i = 0; i < got; i++) {",
  "          IAccessible childAcc = kids[i] as IAccessible;",
  "          if (childAcc != null) stack.Push(Tuple.Create(childAcc, depth + 1));",
  "          else if (kids[i] is int && (int)kids[i] > 0) Check(acc, kids[i], x, y, w, h, tol, matches);",
  "        }",
  "      }",
  "      if (matches.Count != 1) return matches.Count == 0 ? \"no_match\" : \"ambiguous\";",
  "      object now; try { now = matches[0].Item1.get_accState(matches[0].Item2); } catch { return \"refused\"; }",
  "      if (!(now is int)) return \"refused\";",
  "      if (((int)now & (STATE_READONLY | STATE_INVISIBLE | STATE_UNAVAILABLE)) != 0) return \"refused\";",
  "      try { matches[0].Item1.set_accValue(matches[0].Item2, text); return \"ok\"; } catch { return \"write_failed\"; }",
  "    }",
  "    static void Check(IAccessible acc, object childId, int x, int y, int w, int h, int tol, List<Tuple<IAccessible, object>> matches) {",
  "      try {",
  "        object roleObj = acc.get_accRole(childId);",
  "        if (!(roleObj is int) || (int)roleObj != ROLE_TEXT) return;",
  "        object stateObj = acc.get_accState(childId);",
  "        if (!(stateObj is int)) return;",
  "        int state = (int)stateObj;",
  "        if ((state & (STATE_READONLY | STATE_INVISIBLE | STATE_UNAVAILABLE)) != 0) return;",
  "        int lx, ly, lw, lh;",
  "        acc.accLocation(out lx, out ly, out lw, out lh, childId);",
  "        if (Math.Abs(lx - x) <= tol && Math.Abs(ly - y) <= tol && Math.Abs(lw - w) <= tol && Math.Abs(lh - h) <= tol) matches.Add(Tuple.Create(acc, childId));",
  "      } catch {}",
  "    }",
  "  }",
  "}",
  "'@",
  "Add-Type -TypeDefinition $code -Language CSharp",
  "$text = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($env:HIDE_ACT_VALUE_B64))",
  "$res = [HideAct.Msaa]::SetValue([long]$args[0], [int]$args[1], [int]$args[2], [int]$args[3], [int]$args[4], [int]$args[5], $text)",
  "Write-Output $res",
].join("\n");

const WHEEL_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  "Add-Type -Namespace HideAct -Name Wheel -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); [DllImport(\"user32.dll\")] public static extern bool PostMessage(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l);'",
  "[HideAct.Wheel]::SetProcessDPIAware() | Out-Null",
  "$hwnd = [System.IntPtr][long]$args[0]",
  "$msg = [uint32]$args[1]",
  "$delta = [int]$args[2]",
  "$x = [int]$args[3]",
  "$y = [int]$args[4]",
  "$wParam = [System.IntPtr][long](($delta -band 0xFFFF) -shl 16)",
  "$lParam = [System.IntPtr][long]((($y -band 0xFFFF) -shl 16) -bor ($x -band 0xFFFF))",
  "$ok = [HideAct.Wheel]::PostMessage($hwnd, $msg, $wParam, $lParam)",
  "if ($ok) { Write-Output 'ok' } else { Write-Output 'failed' }",
].join("; ");

/**
 * A left click posted to the deepest window of `hwnd` at a screen point,
 * only where its kind took one in the measured table (Chromium's page,
 * a standard button): mouse move, down and up in that window's own
 * coordinates, never to its parent too; the pointer and the front window
 * are not touched. Any other kind (WPF and UWP among them) gets nothing.
 */
// PowerShell finds an alias before a function of the same name (`cls` clears the screen), so no function here takes one's name.
const CLICK_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  "Add-Type -Namespace HideAct -Name Click -MemberDefinition '[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; } [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); [DllImport(\"user32.dll\")] public static extern bool ScreenToClient(System.IntPtr h, ref POINT p); [DllImport(\"user32.dll\")] public static extern System.IntPtr ChildWindowFromPointEx(System.IntPtr h, POINT p, uint f); [DllImport(\"user32.dll\", CharSet=CharSet.Unicode)] public static extern int GetClassName(System.IntPtr h, System.Text.StringBuilder s, int n); [DllImport(\"user32.dll\")] public static extern bool PostMessage(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l); [DllImport(\"user32.dll\")] public static extern bool IsWindow(System.IntPtr h);'",
  "[HideAct.Click]::SetProcessDPIAware() | Out-Null",
  "$top = [System.IntPtr][long]$args[0]",
  "if (-not [HideAct.Click]::IsWindow($top)) { Write-Output 'nowhere'; exit }",
  "function kindOf($h) { $s = New-Object System.Text.StringBuilder 128; [HideAct.Click]::GetClassName($h, $s, 128) | Out-Null; $s.ToString() }",
  "$here = $top",
  "for ($i = 0; $i -lt 16; $i++) { $p = New-Object HideAct.Click+POINT; $p.X = [int]$args[1]; $p.Y = [int]$args[2]; [HideAct.Click]::ScreenToClient($here, [ref]$p) | Out-Null; $next = [HideAct.Click]::ChildWindowFromPointEx($here, $p, 7); if ($next -eq [System.IntPtr]::Zero -or $next -eq $here) { break }; $here = $next }",
  "$topKind = kindOf $top; $kind = kindOf $here",
  "$taken = ($kind -eq 'Button') -or ($kind -eq 'Chrome_RenderWidgetHostHWND') -or (($here -eq $top) -and ($topKind -like 'Chrome_WidgetWin_*'))",
  "if (-not $taken) { Write-Output 'kind'; exit }",
  "$p = New-Object HideAct.Click+POINT; $p.X = [int]$args[1]; $p.Y = [int]$args[2]; [HideAct.Click]::ScreenToClient($here, [ref]$p) | Out-Null",
  "$l = [System.IntPtr][long]((($p.Y -band 0xFFFF) -shl 16) -bor ($p.X -band 0xFFFF))",
  "$ok = [HideAct.Click]::PostMessage($here, 0x0200, [System.IntPtr]::Zero, $l) -and [HideAct.Click]::PostMessage($here, 0x0201, [System.IntPtr]1, $l) -and [HideAct.Click]::PostMessage($here, 0x0202, [System.IntPtr]::Zero, $l)",
  "if ($ok) { Write-Output 'sent' } else { Write-Output 'failed' }",
].join("; ");

const WM_MOUSEWHEEL = 0x020a;
const WM_MOUSEHWHEEL = 0x020e;

/**
 * An MSAA write's answer: written, no editable element at that place, more
 * than one, not writable by its state read again right before the write
 * (`refused`, nothing written), or the helper failed
 * (logged).
 */
export type MsaaOutcome = "ok" | "no_match" | "ambiguous" | "refused" | "failed";

/** What a failed helper run leaves in the log: its exit, whether it timed out, and how much it wrote to stderr, never the text. */
type FallbackLog = (fields: { helper: "msaa" | "wheel" | "click"; code: number | null; timed_out: boolean; stderr_bytes: number; answer: string }) => void;

/** A click posted to a window's own message queue: sent, or why none was (`kind`: not a window kind known to take one; `nowhere`: no window of it at the point). */
export type PostedClick = "sent" | "kind" | "nowhere" | "failed";

export type WinBackgroundFallback = {
  postClick(windowId: string, point: { x: number; y: number }): Promise<PostedClick>;
  /** Within `ms`, the act's time left, never more than `WIN_ACT_DEADLINE_MS`. */
  setMsaaValue(windowId: string, bounds: AdRect, value: string, ms: number): Promise<MsaaOutcome>;
  postWheel(windowId: string, point: { x: number; y: number }, direction: ActDirection, amount: number): Promise<boolean>;
  stop(): Promise<void>;
};

/** PowerShell's arguments for `script`: no profile, no prompt, and the script encoded so the command line carries no quote. */
export function powershellArgs(script: string): string[] {
  return ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", Buffer.from(script, "utf16le").toString("base64")];
}

export function msaaCommand(handle: string, bounds: AdRect): string {
  if (!/^\d+$/.test(handle)) throw new Error("a window handle is digits only");
  const args = [handle, Math.round(bounds.x), Math.round(bounds.y), Math.round(bounds.width), Math.round(bounds.height), BOUNDS_TOLERANCE_PX];
  return `& {\n${MSAA_SCRIPT}\n} ${args.join(" ")}`;
}

export function wheelCommand(handle: string, point: { x: number; y: number }, direction: ActDirection, amount: number): string {
  if (!/^\d+$/.test(handle)) throw new Error("a window handle is digits only");
  const horizontal = direction === "left" || direction === "right";
  const msg = horizontal ? WM_MOUSEHWHEEL : WM_MOUSEWHEEL;
  // Positive WM_MOUSEWHEEL scrolls up; positive WM_MOUSEHWHEEL scrolls right.
  const sign = horizontal ? (direction === "right" ? 1 : -1) : (direction === "up" ? 1 : -1);
  const delta = sign * 120 * Math.max(1, Math.min(amount, 20));
  return `& { ${WHEEL_SCRIPT} } ${handle} ${msg} ${delta} ${Math.round(point.x)} ${Math.round(point.y)}`;
}

export function clickCommand(handle: string, point: { x: number; y: number }): string {
  if (!/^\d+$/.test(handle)) throw new Error("a window handle is digits only");
  return `& { ${CLICK_SCRIPT} } ${handle} ${Math.round(point.x)} ${Math.round(point.y)}`;
}

export class WinMsaaFallback implements WinBackgroundFallback {
  private readonly child = new SerialChild();
  private readonly env: () => Record<string, string | undefined>;
  private readonly failed: FallbackLog;

  constructor(env: () => Record<string, string | undefined>, failed: FallbackLog) {
    this.env = env;
    this.failed = failed;
  }

  /** Logs a helper run that did not answer as expected (principle 10): the detail stays in the log, the act gets its outcome. */
  private note(helper: "msaa" | "wheel" | "click", result: { code: number | null; timedOut: boolean; stdout: string; stderr: string } | null): void {
    this.failed({
      helper,
      code: result?.code ?? null,
      timed_out: result?.timedOut ?? false,
      stderr_bytes: result ? Buffer.byteLength(result.stderr) : 0,
      answer: result ? result.stdout.trim().slice(0, 32) : "no_start",
    });
  }

  async setMsaaValue(windowId: string, bounds: AdRect, value: string, ms: number): Promise<MsaaOutcome> {
    const handle = handleOf(windowId);
    if (!handle) return "failed";
    const encoded = Buffer.from(value, "utf8").toString("base64");
    const result = await this.child
      .run(
        "powershell.exe",
        powershellArgs(msaaCommand(handle, bounds)),
        Math.max(0, Math.min(WIN_ACT_DEADLINE_MS, ms)),
        () => ({ ...this.env(), HIDE_ACT_VALUE_B64: encoded }),
        false,
      )
      .catch(() => null);
    const out = result && result.code === 0 && !result.timedOut ? result.stdout.trim() : "";
    if (out === "ok" || out === "no_match" || out === "ambiguous" || out === "refused") return out;
    this.note("msaa", result);
    return "failed";
  }

  async postClick(windowId: string, point: { x: number; y: number }): Promise<PostedClick> {
    const handle = handleOf(windowId);
    if (!handle) return "nowhere";
    const result = await this.child.run("powershell.exe", powershellArgs(clickCommand(handle, point)), WIN_ACT_DEADLINE_MS, this.env, false).catch(() => null);
    const out = result && result.code === 0 && !result.timedOut ? result.stdout.trim() : "";
    if (out === "sent" || out === "kind" || out === "nowhere") return out;
    this.note("click", result);
    return "failed";
  }

  async postWheel(windowId: string, point: { x: number; y: number }, direction: ActDirection, amount: number): Promise<boolean> {
    const handle = handleOf(windowId);
    if (!handle) return false;
    const result = await this.child
      .run(
        "powershell.exe",
        powershellArgs(wheelCommand(handle, point, direction, amount)),
        WIN_ACT_DEADLINE_MS,
        this.env,
        false,
      )
      .catch(() => null);
    if (result && result.code === 0 && !result.timedOut && result.stdout.trim() === "ok") return true;
    this.note("wheel", result);
    return false;
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}
