// What stands at one place of one window, as its app's accessibility tells
// it: the element there and every part it sits in, up to its window, for a
// click at a place the agent pointed at in a picture (`click --xy`). The
// question goes to the target app alone, never to whatever window is on top:
// on macOS the app's own element answers `AXUIElementCopyElementAtPosition`
// (a public call, run by the system's `osascript`), and on Windows MSAA's
// `accHitTest` is asked from the target window's own object down. Neither
// moves the pointer, the focus or the front window. Only places come back
// (a role and a rectangle per part), never a name or a value.
//
// `aimAt` lays that line over the window's read: the part the press goes to
// is the nearest control on it that does one thing wherever it is pressed
// (a button, a link, a row, a tab), never a part that only holds others.

import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import type { AdNode, AdRect } from "../agentDesktop";
import { hiddenByState, innerText } from "../roles";
import { holds } from "../rect";
import { SerialChild } from "../serial";
import { handleOf } from "../winFrames";
import type { PhysicalPoint } from "./contract";
import { PAGE_ROLES, nodesWhere, pathTo } from "./find";
import { isOwnControl, takesPress } from "./press";
import { IACCESSIBLE_CS, powershellArgs } from "./winMsaa";

/** One part at the place: its role as the system names it, for the log, and where it stands, in the act's unit. */
export type HitPart = { role: string; bounds: AdRect };

/**
 * The parts at a place, the one drawn there first and then each that holds
 * it; `window`, on macOS, the frame of the window the first sits in, which
 * must be the target's. `nothing`: the app has no part there; `failed`:
 * the system did not answer (logged).
 */
export type Hit = { parts: HitPart[]; window: AdRect | null } | "nothing" | "failed";

export type HitTester = {
  /** What stands at `point` in `window` (its id and its app's process), within `ms`. */
  at(window: { id: string; pid: number }, point: PhysicalPoint, ms: number): Promise<Hit>;
  stop(): Promise<void>;
};

/** How far apart two readers may place the same part, in the act's unit. */
const NEAR = 2;
/** Parts read up from the one at the place, at most. */
const MAX_PARTS = 64;

/** Whether two readers place the same part at `a` and `b`. */
export const near = (a: AdRect, b: AdRect): boolean => Math.abs(a.x - b.x) <= NEAR && Math.abs(a.y - b.y) <= NEAR && Math.abs(a.width - b.width) <= NEAR && Math.abs(a.height - b.height) <= NEAR;

/** Whether `frame` is the window's own frame as listed, within what two readers may differ by. */
export const sameWindow = (frame: AdRect, listed: AdRect): boolean => near(frame, listed);

/**
 * Where a press at a place goes in the read `tree`: `control`, the nearest
 * control on the line of parts the app says stands there, pressed as a ref
 * is; or only the place (`control: false`), the deepest part of that line
 * the read holds, when no control is on it; `unmatched` when the read holds
 * none of it, `ambiguous` when two parts that hold no one another both do.
 * A part that only says it can be clicked counts only when its middle does
 * what the place does: it holds words and nothing worded or pressable off
 * the way down to the place, never a canvas whose drawn parts its middle may
 * miss; a control counts when it holds no other of its own kind (a section
 * of rows is not the row). Where the app's answer stops at a part the read
 * sees inside, the read's own parts at the place go on down, while one
 * part alone holds it at each level.
 */
export type Aim = { node: AdNode; control: boolean } | "unmatched" | "ambiguous";

/** Whether a part holds words of its own or inside it: drawn content (a canvas, a picture with no name) holds none. */
const saysWords = (node: AdNode): boolean => /[\p{L}\p{N}]/u.test(`${node.name ?? ""} ${node.value ?? ""} ${innerText(node)}`);

/** Whether a part says words of its own (its name or its value), apart from those inside it. */
const ownWords = (node: AdNode): boolean => /[\p{L}\p{N}]/u.test(`${node.name ?? ""} ${node.value ?? ""}`);

/** A box that says and holds nothing and takes no press: it tells nothing of what stands at a place. */
const empty = (node: AdNode): boolean => (node.children ?? []).length === 0 && !saysWords(node) && !takesPress(node);

export function aimAt(tree: AdNode, parts: readonly HitPart[], point: PhysicalPoint): Aim {
  const leaf = parts[0];
  if (!leaf) return "unmatched";
  const stands = (node: AdNode): boolean => node.bounds !== undefined && !hiddenByState(node.states) && holds(node.bounds, point);
  const onLine = nodesWhere(tree, (node) => stands(node) && parts.some((part) => near(part.bounds, node.bounds!)));
  if (onLine.length === 0) return "unmatched";
  const lines = new Map(onLine.map((node) => [node, pathTo(tree, node)!]));
  const deepest = onLine.filter((node) => !onLine.some((other) => other !== node && lines.get(other)!.includes(node)));
  // An empty box of the same place as the part meant says nothing of the place, and is no second candidate.
  const meant = deepest.length > 1 ? deepest.filter((node) => !empty(node)) : deepest;
  if (meant.length !== 1) return "ambiguous";
  let found = meant[0]!;
  // Where the app's answer stops at a part the read sees inside (a browser's page, whose hit test Windows' MSAA does not take further), the read's own parts at the place go on down, an empty box passed over; two that both hold the place are not told apart.
  if (near(leaf.bounds, found.bounds!)) {
    // Two parts side by side at the place tell nothing of which is drawn over the other: that is not guessed.
    for (;;) {
      const within = (found.children ?? []).filter((child) => stands(child) && !empty(child));
      if (within.length > 1) return "ambiguous";
      if (within.length === 0) break;
      found = within[0]!;
    }
  }
  const line = pathTo(tree, found)!;
  for (const node of [...line].reverse()) {
    if (node !== found && PAGE_ROLES.has(node.role)) break;
    if (!takesPress(node) || hiddenByState(node.states)) continue;
    if (isOwnControl(node)) {
      // A control holding others of its kind (a section of rows) is not what the place is.
      if (nodesWhere(node, (other) => other !== node && other.role === node.role && !hiddenByState(other.states)).length > 0) break;
      return { node, control: true };
    }
    // A part that only says it can be clicked is pressed at its middle: only when that does what the place does, as a row of words does, holding nothing worded or pressable off the way down to the place; never a canvas or a picture, whose drawn parts its middle may miss.
    const elsewhere = nodesWhere(node, (other) => other !== node && !line.includes(other) && !hiddenByState(other.states) && (takesPress(other) || ownWords(other)));
    if (saysWords(node) && elsewhere.length === 0) return { node, control: true };
  }
  return { node: found, control: false };
}

/**
 * The macOS question, for `osascript -l JavaScript`: the part at the place
 * and each that holds it, up to its window. A place and a size are read from
 * their AX value's own description (`x:… y:…`, `w:… h:…`).
 */
const MAC_SCRIPT = `ObjC.import("ApplicationServices");
ObjC.bindFunction("AXUIElementCreateApplication", ["id", ["int"]]);
ObjC.bindFunction("AXUIElementCopyElementAtPosition", ["int", ["id", "float", "float", "id *"]]);
ObjC.bindFunction("AXUIElementCopyAttributeValue", ["int", ["id", "id", "id *"]]);
function run(argv) {
  const [pid, x, y, most] = argv.map(Number);
  const out = Ref();
  const at = $.AXUIElementCopyElementAtPosition($.AXUIElementCreateApplication(pid), x, y, out);
  if (at !== 0) return JSON.stringify({ error: at });
  const value = (element, name) => { const ref = Ref(); return $.AXUIElementCopyAttributeValue(element, $(name), ref) === 0 ? ref[0] : null; };
  const said = (object) => (object === null || object === undefined ? "" : object.description.js);
  const numbers = (text, a, b) => { const m = new RegExp(a + ":(-?[0-9.]+) " + b + ":(-?[0-9.]+)").exec(text); return m ? [Number(m[1]), Number(m[2])] : null; };
  const place = (element) => { const p = numbers(said(value(element, "AXPosition")), "x", "y"); const s = numbers(said(value(element, "AXSize")), "w", "h"); return p && s ? [p[0], p[1], s[0], s[1]] : null; };
  const parts = [];
  let element = out[0];
  let window = null;
  for (let i = 0; element && i < most; i += 1) {
    const role = said(value(element, "AXRole"));
    if (role === "AXApplication") break;
    parts.push([role, place(element)]);
    if (role === "AXWindow") { window = place(element); break; }
    element = value(element, "AXParent");
  }
  return JSON.stringify({ parts, window });
}`;

/** The Windows question, for PowerShell: MSAA's `accHitTest` from the window's own object down to the part at the place. */
const WIN_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  "$code = @'",
  "using System;",
  "using System.Collections.Generic;",
  "using System.Runtime.InteropServices;",
  "namespace HideAct {",
  ...IACCESSIBLE_CS,
  "  public static class Hit {",
  "    [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();",
  "    [DllImport(\"oleacc.dll\")] static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object acc);",
  "    static string Part(IAccessible acc, object child) {",
  "      int l = 0, t = 0, w = 0, h = 0; object role = null;",
  "      try { role = acc.get_accRole(child); } catch {}",
  "      try { acc.accLocation(out l, out t, out w, out h, child); } catch { return null; }",
  "      return \"[\\\"\" + (role == null ? \"\" : role.ToString()) + \"\\\",[\" + l + \",\" + t + \",\" + w + \",\" + h + \"]]\";",
  "    }",
  "    public static string At(long hwnd, int x, int y, int most) {",
  "      SetProcessDPIAware();",
  "      Guid iid = new Guid(\"618736e0-3c3d-11cf-810c-00aa00389b71\");",
  "      object rootObj;",
  "      if (AccessibleObjectFromWindow(new IntPtr(hwnd), 0xFFFFFFFCu, ref iid, out rootObj) != 0) return \"failed\";",
  "      IAccessible acc = rootObj as IAccessible;",
  "      if (acc == null) return \"failed\";",
  "      var parts = new List<string>();",
  "      object here = acc.accHitTest(x, y);",
  "      if (here == null) return \"nothing\";",
  "      parts.Add(Part(acc, 0));",
  "      for (int i = 0; i < most; i++) {",
  "        IAccessible next = here as IAccessible;",
  "        if (next != null) { if (Object.ReferenceEquals(next, acc)) break; acc = next; parts.Add(Part(acc, 0)); here = acc.accHitTest(x, y); if (here == null) break; continue; }",
  "        if (here is int && (int)here != 0) parts.Add(Part(acc, here));",
  "        break;",
  "      }",
  "      parts.RemoveAll(p => p == null);",
  "      parts.Reverse();",
  "      return \"{\\\"parts\\\":[\" + String.Join(\",\", parts) + \"],\\\"window\\\":null}\";",
  "    }",
  "  }",
  "}",
  "'@",
  // Compiled once into the profile's helper folder, then loaded: compiling took 0.4 to 0.6 s of every hit test (Windows 11, PowerShell 5.1).
  "$dll = $env:HIDE_HIT_DLL",
  "if (-not (Test-Path -LiteralPath $dll)) { $part = \"$dll.$PID.part\"; Add-Type -TypeDefinition $code -Language CSharp -OutputAssembly $part -OutputType Library; Move-Item -LiteralPath $part -Destination $dll -Force }",
  "if (-not ('HideAct.Hit' -as [type])) { Add-Type -LiteralPath $dll }",
  "Write-Output ([HideAct.Hit]::At([long]$args[0], [int]$args[1], [int]$args[2], [int]$args[3]))",
].join("\n");

/** A helper's answer as a `Hit`, or `failed` for one that is not. */
export function parseHit(stdout: string): Hit {
  const said = stdout.trim();
  if (said === "nothing") return "nothing";
  let value: unknown;
  try {
    value = JSON.parse(said);
  } catch {
    return "failed";
  }
  if (typeof value !== "object" || value === null || !Array.isArray((value as { parts?: unknown }).parts)) return "failed";
  const rect = (raw: unknown): AdRect | null =>
    Array.isArray(raw) && raw.length === 4 && raw.every((n) => typeof n === "number" && Number.isFinite(n)) && raw[2] > 0 && raw[3] > 0 ? { x: raw[0], y: raw[1], width: raw[2], height: raw[3] } : null;
  const parts: HitPart[] = [];
  for (const raw of (value as { parts: unknown[] }).parts) {
    if (!Array.isArray(raw) || raw.length !== 2) return "failed";
    const bounds = rect(raw[1]);
    // A part with no place of its own is passed over; it holds no part that has one less than its parent does.
    if (bounds) parts.push({ role: String(raw[0]), bounds });
  }
  if (parts.length === 0) return "nothing";
  const window = (value as { window?: unknown }).window;
  return { parts, window: window === null || window === undefined ? null : rect(window) };
}

/** The macOS tester: the app's own element is asked by the system's `osascript`, one at a time. */
export class MacHitTester implements HitTester {
  private readonly child = new SerialChild();

  constructor(private readonly failed: (fields: { code: number | null; timed_out: boolean }) => void) {}

  async at(window: { id: string; pid: number }, point: PhysicalPoint, ms: number): Promise<Hit> {
    const result = await this.child.run("/usr/bin/osascript", ["-l", "JavaScript", "-e", MAC_SCRIPT, String(window.pid), String(point.x), String(point.y), String(MAX_PARTS)], ms, () => ({ PATH: "/usr/bin:/bin" })).catch(() => null);
    const hit = result?.code === 0 && !result.timedOut ? parseHit(result.stdout) : "failed";
    if (hit === "failed") this.failed({ code: result?.code ?? null, timed_out: result?.timedOut ?? false });
    return hit;
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}

/** The Windows tester: MSAA from the target window's own object down, by the system's PowerShell. */
/** The Windows helper's command for the window of handle `handle` and the place `point`. */
export function hitCommandFor(handle: string, point: PhysicalPoint): string {
  if (!/^\d+$/.test(handle)) throw new Error("a window handle is digits only");
  return `& {\n${WIN_SCRIPT}\n} ${handle} ${Math.round(point.x)} ${Math.round(point.y)} ${MAX_PARTS}`;
}

/** Where the Windows helper is kept compiled: named by its script, so a changed script compiles anew. */
export const hitHelperFile = (dir: string): string => path.join(dir, `hit-${createHash("sha256").update(WIN_SCRIPT).digest("hex").slice(0, 16)}.dll`);

export class WinHitTester implements HitTester {
  private readonly child = new SerialChild();

  constructor(
    /** The profile's helper folder, where the compiled helper is kept. */
    private readonly helperDir: string,
    private readonly env: () => Record<string, string | undefined>,
    private readonly failed: (fields: { code: number | null; timed_out: boolean }) => void,
  ) {}

  async at(window: { id: string; pid: number }, point: PhysicalPoint, ms: number): Promise<Hit> {
    const handle = handleOf(window.id);
    if (!handle) return "failed";
    const command = hitCommandFor(handle, point);
    fs.mkdirSync(this.helperDir, { recursive: true });
    const result = await this.child.run("powershell.exe", powershellArgs(command), ms, () => ({ ...this.env(), HIDE_HIT_DLL: hitHelperFile(this.helperDir) }), false).catch(() => null);
    const hit = result?.code === 0 && !result.timedOut ? parseHit(result.stdout) : "failed";
    if (hit === "failed") this.failed({ code: result?.code ?? null, timed_out: result?.timedOut ?? false });
    return hit;
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}
