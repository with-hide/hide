import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { expect, it } from "vitest";
import { HeadedAgentDesktop, headedArgs } from "./headed";

// agent-desktop 1.4.1 refuses `--timeout-ms` on focus-window, mouse-click, mouse-wheel and mouse-move (a live
// candidate's every headed call failed with it): only the commands that take it get it.
it("passes agent-desktop's own deadline only to the commands that take one", () => {
  expect(headedArgs(["list-windows"], 4000)).toEqual(["list-windows", "--timeout-ms", "4000"]);
  expect(headedArgs(["snapshot", "--headed"], 4000)).toEqual(["snapshot", "--timeout-ms", "4000", "--headed"]);
  for (const command of ["focus-window", "mouse-click", "mouse-wheel", "mouse-move"]) {
    expect(headedArgs([command, "--headed", "--xy=1,2"], 4000)).toEqual([command, "--headed", "--xy=1,2"]);
  }
});

// Which window stands over the point is told by the order alone; macOS's list gives none.
it.skipIf(process.platform === "win32")("lists the windows front to back by the screen's own order, and fails when that order cannot be read", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "headed-"));
  try {
    const file = path.join(dir, "agent-desktop");
    const windows = ["w-1", "w-2"].map((id) => ({ id, title: "", app_name: "A", pid: 1, is_focused: id === "w-1", bounds: { x: 0, y: 0, width: 9, height: 9 } }));
    fs.writeFileSync(file, `#!/bin/sh\nprintf '%s' '${JSON.stringify({ ok: true, data: windows })}'\n`, { mode: 0o755 });
    // Windows lists the resident overlay ahead of the target. A second Hide window still covers it.
    const windowsTool = new HeadedAgentDesktop(file, () => ({ PATH: process.env.PATH }), path.join(dir, "home"), null, () => [], (window) => window.id === "w-2");
    expect((await windowsTool.windows()).map((window) => window.id)).toEqual(["w-1"]);
    const over = (order: number[] | null) => new HeadedAgentDesktop(file, () => ({ PATH: process.env.PATH }), path.join(dir, "home"), { standing: async () => order?.map((number) => ({ number, layer: 0, pid: 1, bounds: { x: 0, y: 0, width: 9, height: 9 } })) ?? null, cancel: () => undefined, stop: async () => undefined }, () => []);
    expect((await over([2, 1]).windows()).map((window) => window.id)).toEqual(["w-2", "w-1"]);
    await expect(over(null).windows()).rejects.toMatchObject({ code: "stack_unread" });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
