// The real mouse, through the agent-desktop the app ships, run
// only for a screen step the operator allowed (`step.ts`). It has a child of its own, one at a time, so a stop ends the
// command in flight at once without touching the act host's reader; the act
// host's queue keeps the two from running together (`ActHost.exclusive`).
// Its state folder is its own and goes when the app quits.

import fs from "node:fs";
import { AgentDesktopError, parseSnapshot, parseWindows, readEnvelope, type AdRect, type AdSnapshot, type AdWindow } from "../agentDesktop";
import { Cancelled, SerialChild } from "../serial";
import { frontToBack, stackWindows, type MacStack } from "../stack";
import { BuiltPages, readWindowTree, treeArgs } from "../windowTree";
import type { PhysicalPoint } from "../act/contract";
import type { HeadedTool } from "./step";

/** agent-desktop's own deadline for one headed command, and the child's above it. */
const COMMAND_DEADLINE_MS = 4_000;
const CHILD_SLACK_MS = 2_000;
/** A window's tree can be large (`agentDesktop.ts`); past this it is refused, never cut. */
const OUTPUT_CAP_BYTES = 8 * 1024 * 1024;

const xy = (point: PhysicalPoint) => `--xy=${Math.round(point.x)},${Math.round(point.y)}`;

/** The commands that take agent-desktop's own `--timeout-ms`; the pointer and focus commands refuse it, and only the child's deadline bounds them. */
const TIMED: ReadonlySet<string> = new Set(["list-windows", "snapshot"]);

/** One headed call's arguments: agent-desktop's deadline right after the command word where the command takes one. */
export function headedArgs(args: readonly string[], deadlineMs: number): string[] {
  const [command, ...rest] = args;
  return TIMED.has(command!) ? [command!, "--timeout-ms", String(deadlineMs), ...rest] : [...args];
}

export class HeadedAgentDesktop implements HeadedTool {
  private readonly child = new SerialChild(OUTPUT_CAP_BYTES, 2);
  private readonly built = new BuiltPages();

  constructor(
    private readonly file: string,
    private readonly env: () => Record<string, string | undefined>,
    private readonly home: string,
    /** The order of the windows on the screen, which macOS's list does not give; null where the list has it (Windows). */
    private readonly stack: Pick<MacStack, "standing" | "cancel" | "stop"> | null,
    /** Where the displays stand, in the windows' own unit. */
    private readonly displays: () => readonly AdRect[],
    private readonly passThrough?: (window: AdWindow) => boolean,
  ) {}

  /** Front to back; with the order unread, whether a window stands over the point is unknown, and the call fails. */
  async windows(): Promise<AdWindow[]> {
    const { stack } = this;
    if (!stack) return stackWindows(parseWindows(await this.run(["list-windows"])), null, this.passThrough);
    const [windows, standing] = await Promise.all([this.run(["list-windows"]).then(parseWindows), stack.standing()]);
    if (!standing) throw new AgentDesktopError("read", "stack_unread");
    return frontToBack(windows, standing, this.displays());
  }

  /** As the act host read the window when it asked: the two reads are held against each other. */
  snapshot(windowId: string): Promise<AdSnapshot> {
    return readWindowTree(windowId, async (more, ms) => parseSnapshot(await this.run([...treeArgs(windowId), ...more], ms)), COMMAND_DEADLINE_MS, this.built);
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


  async value(ref: string): Promise<string | null> {
    const value = ((await this.run(["get", "--property", "value", "--timeout-ms", String(COMMAND_DEADLINE_MS), "--", ref])) as { value?: unknown } | null)?.value;
    return typeof value === "string" ? value : null;
  }

  async moveCursor(point: PhysicalPoint): Promise<void> {
    await this.run(["mouse-move", "--headed", xy(point)]);
  }

  /** Ends the command in flight and refuses the rest of this step. */
  cancel(): void {
    this.child.cancel();
    this.stack?.cancel();
  }

  /** On quit: ends any child and removes the state folder once it exited. */
  async stop(): Promise<void> {
    await Promise.all([this.child.stop(), this.stack?.stop()]);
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
