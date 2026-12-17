// Writing into a box that does not tell what it holds (`BoxRead.adds`), by
// what the box itself counts, in one of three ways (`AppendWay`): only when
// it is empty (`empty`), so a draft a person wrote is never touched without
// their say; after its last character (`end`), so whatever was in it stays;
// or over all of it (`all`), when the operator said to replace it. The
// selection is set to that place and the words are inserted there. Neither
// way presses a key or touches the operator's focus, pointer or front
// window; each asks the target app alone.
//
// - macOS: the box is the app's own element at its middle
//   (`AXUIElementCopyElementAtPosition`), a text area, field or combo box of
//   the box's frame in a window of the target window's frame (another window
//   of the app over it is not it); its `AXNumberOfCharacters` is what it
//   holds, `AXSelectedTextRange` is set to the place and read back, then
//   `AXSelectedText` is set to the words, which takes that selection's place.
//   Public calls, run by the system's `osascript`, as `hit.ts` asks.
// - Windows: the box is the window of an edit control (`Edit`, `RichEdit…`)
//   at its middle, found from the target window down; `WM_GETTEXTLENGTH` is
//   what it holds, `EM_SETSEL` sets the selection (a position past the end is
//   held to the end) and is read back, then `EM_REPLACESEL` inserts the
//   words, all as messages to that window alone.
//
// What the box counts before and after comes back, never what it holds.

import type { AdRect } from "../agentDesktop";
import { SerialChild } from "../serial";
import { handleOf } from "../winFrames";
import { powershellArgs, WIN_ACT_DEADLINE_MS } from "./winMsaa";

/** Where the words go: only into an empty box, after its last character, or over all it holds. */
export type AppendWay = "empty" | "end" | "all";

/**
 * What a write did: the words went in, with how many characters the box
 * counted before and after and how many were written (UTF-16 units, as both
 * systems count); the box holds characters and the way was `empty`, so
 * nothing was written (`filled`, with how many); nothing was written for
 * another reason (`not_run`: no such box there, it takes no text, or the
 * place could not be told); or it may have run (`unknown`), and is never
 * tried again.
 */
export type Appended =
  | { outcome: "added"; before: number; after: number; units: number }
  | { outcome: "filled"; count: number }
  | { outcome: "not_run"; why: string }
  | { outcome: "unknown"; why: string };

export type BoxAppender = {
  /** Writes `text` the `way` said into the box of `bounds` in `window` (its frame too), within `ms`. */
  append(window: { id: string; pid: number; bounds: AdRect }, bounds: AdRect, text: string, way: AppendWay, ms: number): Promise<Appended>;
  stop(): Promise<void>;
};

/** How far the box found may stand from the one read, in the act's unit, as the MSAA write allows. */
const TOLERANCE = 4;

/** A helper's answer as an `Appended`; anything else from a helper that ran is `unknown`, since it may have written. */
export function parseAppended(stdout: string): Appended {
  let said: unknown;
  try {
    said = JSON.parse(stdout.trim());
  } catch {
    return { outcome: "unknown", why: "answer" };
  }
  if (typeof said !== "object" || said === null) return { outcome: "unknown", why: "answer" };
  const value = said as { added?: unknown; filled?: unknown; not_run?: unknown; unknown?: unknown };
  if (Array.isArray(value.added) && value.added.length === 3 && value.added.every((n) => Number.isInteger(n) && n >= 0)) {
    const [before, after, units] = value.added as number[];
    return { outcome: "added", before: before!, after: after!, units: units! };
  }
  if (Number.isInteger(value.filled) && (value.filled as number) > 0) return { outcome: "filled", count: value.filled as number };
  if (typeof value.not_run === "string") return { outcome: "not_run", why: value.not_run };
  if (typeof value.unknown === "string") return { outcome: "unknown", why: value.unknown };
  return { outcome: "unknown", why: "answer" };
}

/** Whether a write is seen in the box's own count: exactly the words more than before, or, over all of it, exactly the words. */
export const addedWhole = (added: Appended, way: AppendWay): boolean => added.outcome === "added" && added.after === (way === "all" ? 0 : added.before) + added.units;

/**
 * The macOS helper, for `osascript -l JavaScript`: argv is the app's pid,
 * the box's frame, the tolerance, the target window's frame and the way;
 * the words come base64 in `HIDE_APPEND_TEXT`. AX errors
 * that say the attribute or its value was not taken (unsupported, illegal,
 * not implemented, no value) wrote nothing; any other one may have.
 */
const MAC_SCRIPT = `ObjC.import("ApplicationServices");
ObjC.import("Foundation");
ObjC.bindFunction("AXUIElementCreateApplication", ["id", ["int"]]);
ObjC.bindFunction("AXUIElementSetMessagingTimeout", ["int", ["id", "float"]]);
ObjC.bindFunction("AXUIElementCopyElementAtPosition", ["int", ["id", "float", "float", "id *"]]);
ObjC.bindFunction("AXUIElementCopyAttributeValue", ["int", ["id", "id", "id *"]]);
ObjC.bindFunction("AXUIElementSetAttributeValue", ["int", ["id", "id", "id"]]);
ObjC.bindFunction("AXValueCreate", ["id", ["int", "void*"]]);
const TAKEN_NOT = [-25201, -25205, -25208, -25212];
function run(argv) {
  const [pid, x, y, w, h, tol, wx, wy, ww, wh] = argv.slice(0, 10).map(Number);
  const way = argv[10];
  const said = (o) => (o === null || o === undefined ? "" : o.description.js);
  const get = (e, n) => { const r = Ref(); return $.AXUIElementCopyAttributeValue(e, $(n), r) === 0 ? r[0] : null; };
  const numbers = (text, a, b) => { const m = new RegExp(a + ":(-?[0-9.]+) " + b + ":(-?[0-9.]+)").exec(text); return m ? [Number(m[1]), Number(m[2])] : null; };
  const count = (e) => { const n = Number(said(get(e, "AXNumberOfCharacters"))); return Number.isInteger(n) && n >= 0 && said(get(e, "AXNumberOfCharacters")) !== "" ? n : null; };
  const range = (location, length) => {
    const le = (n) => { const out = []; for (let i = 0; i < 8; i += 1) { out.push(n % 256); n = Math.floor(n / 256); } return out; };
    const data = $(String.fromCharCode(...le(location), ...le(length))).dataUsingEncoding($.NSISOLatin1StringEncoding);
    return $.AXValueCreate(4, data.bytes);
  };
  const b64 = $.NSProcessInfo.processInfo.environment.objectForKey("HIDE_APPEND_TEXT");
  const words = $.NSString.alloc.initWithDataEncoding($.NSData.alloc.initWithBase64EncodedStringOptions(b64, 0), $.NSUTF8StringEncoding);
  if (!words || (words.length === 0 && way !== "all")) return JSON.stringify({ not_run: "text" });
  const app = $.AXUIElementCreateApplication(pid);
  $.AXUIElementSetMessagingTimeout(app, 2);
  const out = Ref();
  if ($.AXUIElementCopyElementAtPosition(app, x + w / 2, y + h / 2, out) !== 0 || !out[0]) return JSON.stringify({ not_run: "nowhere" });
  const box = out[0];
  $.AXUIElementSetMessagingTimeout(box, 2);
  const role = said(get(box, "AXRole"));
  if (!["AXTextArea", "AXTextField", "AXComboBox"].includes(role) || said(get(box, "AXSubrole")) === "AXSecureTextField") return JSON.stringify({ not_run: "kind" });
  const at = numbers(said(get(box, "AXPosition")), "x", "y");
  const size = numbers(said(get(box, "AXSize")), "w", "h");
  if (!at || !size || Math.abs(at[0] - x) > tol || Math.abs(at[1] - y) > tol || Math.abs(size[0] - w) > tol || Math.abs(size[1] - h) > tol) return JSON.stringify({ not_run: "frame" });
  const win = get(box, "AXWindow");
  const wat = win && numbers(said(get(win, "AXPosition")), "x", "y");
  const wsize = win && numbers(said(get(win, "AXSize")), "w", "h");
  if (!wat || !wsize || Math.abs(wat[0] - wx) > tol || Math.abs(wat[1] - wy) > tol || Math.abs(wsize[0] - ww) > tol || Math.abs(wsize[1] - wh) > tol) return JSON.stringify({ not_run: "window" });
  const before = count(box);
  if (before === null) return JSON.stringify({ not_run: "count" });
  if (way === "empty" && before > 0) return JSON.stringify({ filled: before });
  const [from, length] = way === "all" ? [0, before] : [before, 0];
  if ($.AXUIElementSetAttributeValue(box, $("AXSelectedTextRange"), range(from, length)) !== 0) return JSON.stringify({ not_run: "caret" });
  const caret = numbers(said(get(box, "AXSelectedTextRange")), "location", "length");
  if (!caret || caret[0] !== from || caret[1] !== length || count(box) !== before) return JSON.stringify({ not_run: "caret" });
  const wrote = $.AXUIElementSetAttributeValue(box, $("AXSelectedText"), words);
  if (wrote !== 0) return JSON.stringify(TAKEN_NOT.includes(wrote) ? { not_run: "write " + wrote } : { unknown: "write " + wrote });
  const after = count(box);
  return JSON.stringify(after === null ? { unknown: "count" } : { added: [before, after, words.length] });
}`;

/** The macOS appender: the system's `osascript`, one at a time. */
export class MacAppender implements BoxAppender {
  private readonly child = new SerialChild();

  constructor(private readonly failed: (fields: { code: number | null; timed_out: boolean }) => void) {}

  async append(window: { id: string; pid: number; bounds: AdRect }, bounds: AdRect, text: string, way: AppendWay, ms: number): Promise<Appended> {
    const args = [...[window.pid, bounds.x, bounds.y, bounds.width, bounds.height, TOLERANCE, window.bounds.x, window.bounds.y, window.bounds.width, window.bounds.height].map(String), way];
    const encoded = Buffer.from(text, "utf8").toString("base64");
    const result = await this.child.run("/usr/bin/osascript", ["-l", "JavaScript", "-e", MAC_SCRIPT, ...args], ms, () => ({ PATH: "/usr/bin:/bin", HIDE_APPEND_TEXT: encoded }), false).catch(() => null);
    return answered(result, this.failed);
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}

/** A helper run's answer: one that never started wrote nothing; one that ended any other way than with its answer may have. */
function answered(result: { code: number | null; timedOut: boolean; stdout: string } | null, failed: (fields: { code: number | null; timed_out: boolean }) => void): Appended {
  if (!result) return { outcome: "not_run", why: "no_start" };
  if (result.code === 0 && !result.timedOut) return parseAppended(result.stdout);
  failed({ code: result.code, timed_out: result.timedOut });
  return { outcome: "unknown", why: result.timedOut ? "timed_out" : "exit" };
}

/**
 * The Windows helper, for PowerShell: argv is the target window's handle,
 * the box's middle in physical pixels and the way; the words come base64 in
 * `HIDE_APPEND_TEXT`. Each message goes with a bound, so a hung app answers
 * `unknown` rather than holding the act.
 */
const WIN_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  "Add-Type -Namespace HideAct -Name Append -MemberDefinition '[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; } [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); [DllImport(\"user32.dll\")] public static extern bool ScreenToClient(System.IntPtr h, ref POINT p); [DllImport(\"user32.dll\")] public static extern System.IntPtr ChildWindowFromPointEx(System.IntPtr h, POINT p, uint f); [DllImport(\"user32.dll\", CharSet=CharSet.Unicode)] public static extern int GetClassName(System.IntPtr h, System.Text.StringBuilder s, int n); [DllImport(\"user32.dll\")] public static extern bool IsWindow(System.IntPtr h); [DllImport(\"user32.dll\")] public static extern bool IsWindowEnabled(System.IntPtr h); [DllImport(\"user32.dll\")] public static extern int GetWindowLong(System.IntPtr h, int i); [DllImport(\"user32.dll\", CharSet=CharSet.Unicode, EntryPoint=\"SendMessageTimeoutW\")] public static extern System.IntPtr SendMessageTimeout(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l, uint f, uint t, out System.IntPtr r); [DllImport(\"user32.dll\", CharSet=CharSet.Unicode, EntryPoint=\"SendMessageTimeoutW\")] public static extern System.IntPtr SendText(System.IntPtr h, uint m, System.IntPtr w, string l, uint f, uint t, out System.IntPtr r);'",
  "[HideAct.Append]::SetProcessDPIAware() | Out-Null",
  "function answer($o) { Write-Output (ConvertTo-Json $o -Compress); exit }",
  "function ask($h, $m, $w) { $r = [System.IntPtr]::Zero; if ([HideAct.Append]::SendMessageTimeout($h, $m, [System.IntPtr]$w, [System.IntPtr]::Zero, 2, 2000, [ref]$r) -eq [System.IntPtr]::Zero) { return $null }; return [long]$r }",
  "$top = [System.IntPtr][long]$args[0]",
  "if (-not [HideAct.Append]::IsWindow($top)) { answer @{ not_run = 'nowhere' } }",
  "$here = $top",
  "for ($i = 0; $i -lt 16; $i++) { $p = New-Object HideAct.Append+POINT; $p.X = [int]$args[1]; $p.Y = [int]$args[2]; [HideAct.Append]::ScreenToClient($here, [ref]$p) | Out-Null; $next = [HideAct.Append]::ChildWindowFromPointEx($here, $p, 7); if ($next -eq [System.IntPtr]::Zero -or $next -eq $here) { break }; $here = $next }",
  "$s = New-Object System.Text.StringBuilder 128; [HideAct.Append]::GetClassName($here, $s, 128) | Out-Null",
  "if ($s.ToString() -notmatch '^(Edit|RichEdit\\w*|RICHEDIT\\w*)$') { answer @{ not_run = 'kind' } }",
  // ES_READONLY, or a disabled window: it takes no text.
  "if ((-not [HideAct.Append]::IsWindowEnabled($here)) -or (([HideAct.Append]::GetWindowLong($here, -16) -band 0x800) -ne 0)) { answer @{ not_run = 'readonly' } }",
  "$text = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($env:HIDE_APPEND_TEXT))",
  "$way = [string]$args[3]",
  "if (($text.Length -eq 0) -and ($way -ne 'all')) { answer @{ not_run = 'text' } }",
  "$before = ask $here 0x000E 0",
  "if ($null -eq $before) { answer @{ not_run = 'count' } }",
  "if (($way -eq 'empty') -and ($before -gt 0)) { answer @{ filled = [long]$before } }",
  "if ($way -eq 'all') { $from = 0; $to = $before } else { $from = $before; $to = $before }",
  // Counted in UTF-16 units, as the words are (the ANSI call counts a Korean character twice). A position past the end is held to the end; WM_GETTEXTLENGTH never counts less than there is.
  "$r = [System.IntPtr]::Zero; if ([HideAct.Append]::SendMessageTimeout($here, 0x00B1, [System.IntPtr]$from, [System.IntPtr]$to, 2, 2000, [ref]$r) -eq [System.IntPtr]::Zero) { answer @{ not_run = 'caret' } }",
  "$sel = ask $here 0x00B0 0",
  // Empty at the end, or from the start to the end over all of it (a position past the end held to the end, so only its start and its emptiness are told).
  "if ($null -eq $sel) { answer @{ not_run = 'caret' } }",
  "$low = $sel -band 0xFFFF; $empty = $low -eq (($sel -shr 16) -band 0xFFFF)",
  "if ((($way -eq 'all') -and (($low -ne 0) -or ($empty -ne ($before -eq 0)))) -or (($way -ne 'all') -and (-not $empty))) { answer @{ not_run = 'caret' } }",
  "if ((ask $here 0x000E 0) -ne $before) { answer @{ not_run = 'caret' } }",
  "$r = [System.IntPtr]::Zero; if ([HideAct.Append]::SendText($here, 0x00C2, [System.IntPtr]1, $text, 2, 2000, [ref]$r) -eq [System.IntPtr]::Zero) { answer @{ unknown = 'write' } }",
  "$after = ask $here 0x000E 0",
  "if ($null -eq $after) { answer @{ unknown = 'count' } }",
  "answer @{ added = @([long]$before, [long]$after, [long]$text.Length) }",
].join("\n");

export function appendCommand(handle: string, bounds: AdRect, way: AppendWay): string {
  if (!/^\d+$/.test(handle)) throw new Error("a window handle is digits only");
  return `& {\n${WIN_SCRIPT}\n} ${handle} ${Math.round(bounds.x + bounds.width / 2)} ${Math.round(bounds.y + bounds.height / 2)} ${way}`;
}

/** The Windows appender: the system's PowerShell, one at a time. */
export class WinAppender implements BoxAppender {
  private readonly child = new SerialChild();

  constructor(
    private readonly env: () => Record<string, string | undefined>,
    private readonly failed: (fields: { code: number | null; timed_out: boolean }) => void,
  ) {}

  async append(window: { id: string; pid: number; bounds: AdRect }, bounds: AdRect, text: string, way: AppendWay, ms: number): Promise<Appended> {
    const handle = handleOf(window.id);
    if (!handle) return { outcome: "not_run", why: "nowhere" };
    const encoded = Buffer.from(text, "utf8").toString("base64");
    const result = await this.child.run("powershell.exe", powershellArgs(appendCommand(handle, bounds, way)), Math.max(0, Math.min(WIN_ACT_DEADLINE_MS, ms)), () => ({ ...this.env(), HIDE_APPEND_TEXT: encoded }), false).catch(() => null);
    return answered(result, this.failed);
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}
