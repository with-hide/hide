// The real mouse and keyboard, through the agent-desktop the app ships, run
// only for a screen step the operator allowed (`step.ts`, mission-156
// takeover). It has a child of its own, one at a time, so a stop ends the
// command in flight at once without touching the act host's reader; the act
// host's queue keeps the two from running together (`ActHost.exclusive`).
// Its state folder is its own and goes when the app quits.

import fs from "node:fs";
import { parseSnapshot, parseWindows, readEnvelope, type AdSnapshot, type AdWindow } from "../agentDesktop";
import { Cancelled, SerialChild } from "../serial";
import type { PhysicalPoint } from "../act/contract";
import type { HeadedTool } from "./step";

/** agent-desktop's own deadline for one headed command, and the child's above it. */
const COMMAND_DEADLINE_MS = 4_000;
const CHILD_SLACK_MS = 2_000;
/** A window's tree can be large (`agentDesktop.ts`); past this it is refused, never cut. */
const OUTPUT_CAP_BYTES = 8 * 1024 * 1024;
/** How deep a step reads a window to find the field it types into. */
const SNAPSHOT_DEPTH = 60;

const xy = (point: PhysicalPoint) => `--xy=${Math.round(point.x)},${Math.round(point.y)}`;

/** The commands that take agent-desktop's own `--timeout-ms`; the pointer, key and focus commands refuse it, and only the child's deadline bounds them. */
const TIMED: ReadonlySet<string> = new Set(["list-windows", "snapshot", "type"]);

/** One headed call's arguments: agent-desktop's deadline right after the command word where the command takes one. */
export function headedArgs(args: readonly string[], deadlineMs: number): string[] {
  const [command, ...rest] = args;
  return TIMED.has(command!) ? [command!, "--timeout-ms", String(deadlineMs), ...rest] : [...args];
}

export class HeadedAgentDesktop implements HeadedTool {
  private readonly child = new SerialChild(OUTPUT_CAP_BYTES, 2);

  constructor(
    private readonly file: string,
    private readonly env: () => Record<string, string | undefined>,
    private readonly home: string,
  ) {}

  windows(): Promise<AdWindow[]> {
    return this.run(["list-windows"]).then(parseWindows);
  }

  snapshot(windowId: string): Promise<AdSnapshot> {
    return this.run(["snapshot", "--window-id", windowId, "--include-bounds", "--max-depth", String(SNAPSHOT_DEPTH)]).then(parseSnapshot);
  }

  async focusWindow(windowId: string): Promise<void> {
    await this.run(["focus-window", "--headed", "--window-id", windowId]);
  }

  async click(point: PhysicalPoint): Promise<void> {
    await this.run(["mouse-click", "--headed", xy(point)]);
  }

  async wheel(point: PhysicalPoint, dx: number, dy: number): Promise<void> {
    await this.run(["mouse-wheel", "--headed", `--x=${Math.round(point.x)}`, `--y=${Math.round(point.y)}`, `--dx=${dx}`, `--dy=${dy}`]);
  }

  async type(ref: string, text: string): Promise<void> {
    await this.run(["type", "--headed", "--", ref, text], COMMAND_DEADLINE_MS + 30 * [...text].length);
  }

  async press(key: string, windowId: string): Promise<void> {
    await this.run(["press", "--headed", "--window-id", windowId, "--", key]);
  }

  async moveCursor(point: PhysicalPoint): Promise<void> {
    await this.run(["mouse-move", "--headed", xy(point)]);
  }

  /** Ends the command in flight and refuses the rest of this step. */
  cancel(): void {
    this.child.cancel();
  }

  /** On quit: ends any child and removes the state folder once it exited. */
  async stop(): Promise<void> {
    await this.child.stop();
    fs.rmSync(this.home, { recursive: true, force: true });
  }

  private async run(args: string[], deadlineMs = COMMAND_DEADLINE_MS): Promise<unknown> {
    try {
      return readEnvelope(await this.child.run(this.file, headedArgs(args, deadlineMs), deadlineMs + CHILD_SLACK_MS, () => ({ ...this.env(), AGENT_DESKTOP_HOME: this.home })));
    } catch (error) {
      if (error instanceof Cancelled) throw new Error("stopped");
      throw error;
    }
  }
}
