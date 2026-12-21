// Two private Hides paired by link on loopback, as two computers are (docs/ARCHITECTURE.md, The peer connection): the host
// shares a link from a window and lets the guest in, the guest adds it with `hide device add`. The web and the desktop suites
// both pair through this, so neither names the pairing wire a second time.

import { expect } from "@playwright/test";
import { spawn } from "node:child_process";
import { createSocket } from "node:dgram";
import { WebSocket } from "ws";
import { ownUntilWorkerExit } from "./worker-owned";

/**
 * What makes a fixture daemon a machine of its own named `machine` that pairs on loopback only: a direct peer address and a
 * relay no one answers. `port` 0 takes a new one at each start; one that is to be found again after a restart, with no relay
 * and no local search to say where it went, keeps the port it was paired at (`freePeerPort`).
 */
export const loopbackMachine = (machine: string, port = 0) => ({ HIDE_MACHINE_ID: machine, HIDE_PEER_DIRECT: `127.0.0.1:${port}` });

/** A loopback UDP port nothing holds now. */
export async function freePeerPort(): Promise<number> {
  const socket = createSocket("udp4");
  await new Promise<void>((resolve, reject) => { socket.once("error", reject); socket.bind(0, "127.0.0.1", resolve); });
  const { port } = socket.address();
  await new Promise<void>((resolve) => socket.close(() => resolve()));
  return port;
}

/** `guest`, the environment of the Hide whose `hide` is `cli`, opens the devices of `host` from here on: the same share and answer events and terminal confirmation as pairing's wire contract. */
export async function pairHides(host: { origin: string; token: string }, cli: string, guest: NodeJS.ProcessEnv): Promise<void> {
  const ws = new WebSocket(host.origin.replace(/^http/, "ws") + "/ws", { headers: { origin: host.origin } });
  type Frame = { type?: string; payload?: { link?: string; asks?: { id: string }[] } };
  const frames: Frame[] = [];
  ws.onmessage = (event) => { frames.push(JSON.parse(String(event.data))); };
  const send = (kind: string, payload: unknown) => ws.send(JSON.stringify({ schema_version: 2, kind, payload }));
  let end = async () => undefined as void;
  try {
    await expect.poll(() => ws.readyState).toBe(WebSocket.OPEN);
    ws.send(JSON.stringify({ token: host.token, schema_version: 2, client_kind: "web" }));
    await expect.poll(() => frames.some((f) => f.type === "snapshot")).toBe(true);
    send("pairing_share", { request_id: "e2e-share", language: "en" });
    await expect.poll(() => frames.some((f) => typeof f.payload?.link === "string")).toBe(true);
    const link = frames.find((f) => typeof f.payload?.link === "string")!.payload!.link!;
    const child = spawn(cli, ["device", "add", link], { env: guest, stdio: ["pipe", "pipe", "pipe"] });
    const owned = ownUntilWorkerExit(() => { child.kill("SIGTERM"); });
    const exited = new Promise<void>((resolve) => child.once("exit", () => resolve()));
    end = async () => {
      if (child.exitCode === null && child.signalCode === null) { child.kill("SIGTERM"); await exited; }
      owned.disown();
    };
    child.stdin.end("y\n");
    let output = "";
    child.stdout.on("data", (chunk) => { output += String(chunk); });
    child.stderr.on("data", (chunk) => { output += String(chunk); });
    await expect.poll(() => frames.some((f) => f.type === "pairing" && f.payload?.asks?.length), { timeout: 30_000 }).toBe(true); // wait-ok: the host publishes the pairing ask
    const ask = frames.find((f) => f.type === "pairing" && f.payload?.asks?.length)!.payload!.asks![0]!;
    send("pairing_answer", { request_id: "e2e-answer", ask: ask.id, allow: true });
    await expect.poll(() => child.exitCode, { message: "the guest accepts the pairing", timeout: 30_000 }).not.toBeNull(); // wait-ok: the pairing CLI exits after the answer
    expect(child.exitCode, output).toBe(0);
  } finally {
    await end();
    ws.terminate();
  }
}
