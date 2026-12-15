import { describe, expect, it, vi } from "vitest";
import { Cancelled, NotStarted, SerialChild } from "./serial";

// Node itself is the child, so the test is the same on every system.
const node = process.execPath;
const sleeper = (ms: number) => ["-e", `setTimeout(() => process.stdout.write("done"), ${ms})`];
const env = () => ({ ...(process.env.SystemRoot ? { SystemRoot: process.env.SystemRoot } : {}) });

describe("a serial child", () => {
  it("runs one child at a time, in order", async () => {
    const child = new SerialChild();
    const order: string[] = [];
    await Promise.all([child.run(node, sleeper(150), 5_000, env).then(() => order.push("first")), child.run(node, sleeper(10), 5_000, env).then(() => order.push("second"))]);
    expect(order).toEqual(["first", "second"]);
  });

  it("runs a held turn's children one after the other, and nothing queued meanwhile between them", async () => {
    const child = new SerialChild();
    const order: string[] = [];
    let queued: Promise<unknown> | null = null;
    const held = child.hold(async (run) => {
      await run(node, sleeper(50), 5_000, env);
      order.push("check");
      // A read asked for while the turn is held waits for all of it.
      queued = child.run(node, sleeper(10), 5_000, env).then(() => order.push("read"));
      await run(node, sleeper(150), 5_000, env);
      order.push("write");
    });
    await held;
    await queued;
    expect(order).toEqual(["check", "write", "read"]);
  });

  it("starts a run with only what is left of its time, and never one whose time ran out while it waited", async () => {
    const child = new SerialChild();
    const first = child.run(node, sleeper(600), 5_000, env);
    // Asked with 400 ms to go, behind a child that takes 600: its turn comes too late, and nothing starts.
    const late = child.run(node, sleeper(10), 5_000, env, false, Date.now() + 400);
    // Asked with 3 s to go: it runs with what is left, under its own cap.
    const inTime = child.run(node, sleeper(10), 5_000, env, false, Date.now() + 3_000);
    expect((await first).stdout).toBe("done");
    await expect(late).rejects.toBeInstanceOf(NotStarted);
    expect((await inTime).stdout).toBe("done");
  });

  it("refuses a run queued before a cancel, checked again once the child before it exited, and runs one queued after", async () => {
    const child = new SerialChild();
    const running = child.run(node, sleeper(2_000), 5_000, env);
    const queued = child.run(node, sleeper(10), 5_000, env);
    await vi.waitFor(() => expect(child.busy).toBe(true));
    child.cancel();
    const after = child.run(node, sleeper(10), 5_000, env);
    expect((await running).signal).toBe("SIGKILL");
    await expect(queued).rejects.toBeInstanceOf(Cancelled);
    expect((await after).stdout).toBe("done");
  });

  it("answers a stop once the last child has exited, and starts nothing after", async () => {
    const child = new SerialChild();
    const running = child.run(node, sleeper(2_000), 5_000, env);
    await vi.waitFor(() => expect(child.busy).toBe(true));
    await child.stop();
    expect((await running).signal).toBe("SIGKILL");
    await expect(child.run(node, sleeper(10), 5_000, env)).rejects.toBeInstanceOf(Cancelled);
  });

  it("refuses a run whose turn comes after a cancel, even when the cancel came before any child started", async () => {
    const child = new SerialChild();
    const early = child.run(node, sleeper(10), 5_000, env);
    child.cancel();
    await expect(early).rejects.toBeInstanceOf(Cancelled);
  });
});
