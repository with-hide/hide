// The click helper's own script, run by the system's PowerShell against a
// real window: what it answers, and so whether a click is ever posted, is
// Windows' to say (a function named as an alias once made it post nothing).

import { execFileSync } from "node:child_process";
import { describe, expect, it } from "vitest";
import { clickCommand, powershellArgs } from "./winMsaa";

describe.runIf(process.platform === "win32")("a click posted to a window of its own", () => {
  it("goes to a standard button, and to a window of another kind nowhere", () => {
    // One PowerShell for both: starting one and compiling in it is what takes the time.
    const api = `Add-Type -Namespace T -Name W -MemberDefinition '[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern System.IntPtr CreateWindowEx(int x, string c, string t, uint s, int a, int b, int w, int h, System.IntPtr p, System.IntPtr m, System.IntPtr i, System.IntPtr l);'`;
    const make = (name: string, kind: string) => `$${name} = [T.W]::CreateWindowEx(0, '${kind}', 't', 2147483648, 10, 10, 80, 40, 0, 0, 0, 0).ToInt64()`;
    const click = (name: string) => clickCommand("42", { x: 50, y: 30 }).replace(/ 42 50 30$/, ` $${name} 50 30`);
    // The helper ends its PowerShell where it posts nothing, so that window is last.
    const script = [api, make("button", "Button"), make("label", "Static"), click("button"), click("label")].join("; ");
    expect(execFileSync("powershell.exe", powershellArgs(script), { encoding: "utf8", windowsHide: true }).trim().split(/\r?\n/)).toEqual(["sent", "kind"]);
  }, 30_000);
});
