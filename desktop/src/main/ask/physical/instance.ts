// Which run of an app a process is: its process number and when the system
// started it, so a number another app took after the first one quit is told
// apart (`Takeover`'s leave for the real mouse is for one run of one app).
// Read from the system's own tools, one at a time: `ps` on macOS, PowerShell
// on Windows. Null when it could not be read: then no leave is given or used.

import { SerialChild } from "../serial";

/** How long the start of one process is waited for. */
const INSTANCE_MS = 3_000;

/** A process's start as the system tells it, or null. */
export function parseStart(stdout: string): string | null {
  const said = stdout.trim();
  return said === "" || said.length > 64 ? null : said;
}

export class ProcessInstances {
  private readonly child = new SerialChild();

  constructor(
    private readonly platform: NodeJS.Platform,
    private readonly env: () => Record<string, string | undefined>,
  ) {}

  /** `pid` with when it started (`<pid>@<start>`), or null when it is not running or could not be read. */
  async of(pid: number): Promise<string | null> {
    if (!Number.isSafeInteger(pid) || pid <= 0) return null;
    const [file, args] =
      this.platform === "win32"
        ? ["powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", `(Get-Process -Id ${pid} -ErrorAction Stop).StartTime.ToFileTimeUtc()`]]
        : ["/bin/ps", ["-o", "lstart=", "-p", String(pid)]];
    const result = await this.child.run(file, args, INSTANCE_MS, this.platform === "win32" ? this.env : () => ({ PATH: "/usr/bin:/bin" }), false).catch(() => null);
    const start = result?.code === 0 && !result.timedOut ? parseStart(result.stdout) : null;
    return start === null ? null : `${pid}@${start}`;
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}
