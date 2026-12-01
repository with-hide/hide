// Isolated SSH and paired-candidate setup for the device network regression.
import { expect, type ElectronApplication } from "@playwright/test";
import { spawn } from "node:child_process";
import { WebSocket } from "ws";
import path from "node:path";
import { connectControl, useControl } from "../../web/e2e/hided-control.mjs";
import { enterWorkspace } from "../../web/e2e/wire";
import { ownUntilWorkerExit } from "../../web/e2e/worker-owned";
import { deviceBridges, deviceHome, proveDeviceHome, resetDeviceHome, writeSshConfig } from "./device-home";
import { connectHome, endChild, HIDE_CLI, isolate, launch, type Isolated } from "./fixture";
import { startSshPaneFixture } from "./ssh-pane-fixture";
import { finishNative } from "./native-teardown";

const quote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;

/** Makes `run` a machine named `machine` that pairs by link on loopback only: a direct peer address and a relay no one answers. */
export function onLoopback(run: Isolated, machine: string): Isolated {
  run.env.HIDE_MACHINE_ID = machine;
  run.env.HIDE_PEER_DIRECT = "127.0.0.1:0";
  run.env.HIDE_RELAY_URL = "ws://127.0.0.1:9/ws";
  return run;
}
export async function deviceLanFixture() {
  const local = await startSshPaneFixture();
  const remote = await startSshPaneFixture();
  const run = onLoopback(isolate(local, "device-lan"), "lan-host");
  const apps: ElectronApplication[] = [];
  const guests: Isolated[] = [];
  const home = deviceHome();
  const machine = "device-lan-fixture";
  run.env.HIDE_HOST_HELPER_ROOT = path.join(home, "helper");
  run.env.HIDE_HOST_CLI_DIR = path.join(home, "cli");
  const stop = async () => {
    const failures: unknown[] = [];
    for (const app of apps.reverse()) {
      try { await app.close(); } catch (error) { failures.push(error); }
    }
    for (const cleanup of [...guests.map((guest) => () => guest.cleanup()), () => run.cleanup(), () => remote.stop(), () => local.stop()]) {
      try { cleanup(); } catch (error) { failures.push(error); }
    }
    if (failures.length) throw new AggregateError(failures, "device LAN fixture cleanup failed");
  };
  try {
    writeSshConfig(run.env.HOME!, { "isolated-lan": machine });
    proveDeviceHome(run.env, "isolated-lan", home);
    resetDeviceHome(home);
    const daemon = await connectHome(run);
    await local.attach(run);
    const own = await launch(run.env);
    apps.push(own.app);
    await enterWorkspace(own.page, "fixture");
    await useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => {
      control.send("register_device", { label: "LAN device", ssh_alias: "isolated-lan", host_consent: true });
      await control.until((rest: { status?: { remote?: { target_id: string; state: string }[] } }) =>
        rest.status?.remote?.some((row) => row.target_id === machine && row.state === "connected"), "the LAN device connected", 120_000);
    });
    local.control.send("focus_device", { device_id: machine });
    await local.control.until((rest: { navigator?: { focused_device_id?: string } }) => rest.navigator?.focused_device_id === machine, "the device selected before its project opens");
    await remote.attach(run, machine);
    remote.control.send("focus_device", { device_id: machine });
    await remote.control.until((rest: { navigator?: { focused_device_id?: string } }) => rest.navigator?.focused_device_id === machine, "the device selected");
    const open = async (url: string) => remote.command(`HIDE_STATE_DIR=${quote(path.dirname(deviceBridges(home)))} ${quote(path.join(run.env.HIDE_HOST_CLI_DIR!, "hide"))} browser open ${quote(url)} --wait`, "lan-open");
    const ownWindow = async () => {
      return own;
    };
    const pairedWindow = async () => {
      const guest = onLoopback(isolate({}, "device-lan-guest"), "lan-guest");
      guests.push(guest);
      await connectHome(guest);
      await pairCandidates(daemon, guest);
      const result = await launch(guest.env);
      apps.push(result.app);
      await expect(result.page.locator('[data-rail-tile="lan-host"]')).toHaveAttribute("data-rail-connected", "true");
      await result.page.locator('[data-rail-tile="lan-host"]').click();
      await expect.poll(() => result.app.evaluate(({ webContents }) => webContents.getAllWebContents().map((web) => web.getURL()))).toContain("hide-remote://lan-host/");
      await expect.poll(() => result.app.context().pages().some((page) => page.url() === "hide-remote://lan-host/")).toBe(true);
      const screen = result.app.context().pages().find((page) => page.url() === "hide-remote://lan-host/")!;
      await enterWorkspace(screen, "fixture");
      return { ...result, page: screen };
    };
    return { run, home, machine, open, send: remote.send, ownWindow, pairedWindow, stop };
  } catch (error) {
    await finishNative([error], [["stop the device LAN fixture", stop]]);
    throw error;
  }
}

/** The same share/answer events and terminal confirmation as pairing's wire contract. */
export async function pairCandidates(host: { origin: string; token: string }, guest: Isolated): Promise<void> {
  const ws = new WebSocket(host.origin.replace(/^http/, "ws") + "/ws", { headers: { origin: host.origin } });
  type Frame = { type?: string; payload?: { link?: string; asks?: { id: string }[] } };
  const frames: Frame[] = [];
  ws.onmessage = (event) => { frames.push(JSON.parse(String(event.data))); };
  const send = (kind: string, payload: unknown) => ws.send(JSON.stringify({ schema_version: 2, kind, payload }));
  let adding: ReturnType<typeof spawn> | undefined;
  let owned: ReturnType<typeof ownUntilWorkerExit> | undefined;
  try {
    await expect.poll(() => ws.readyState).toBe(WebSocket.OPEN);
    ws.send(JSON.stringify({ token: host.token, schema_version: 2, client_kind: "web" }));
    await expect.poll(() => frames.some((f) => f.type === "snapshot")).toBe(true);
    send("pairing_share", { request_id: "lan-share", language: "en" });
    await expect.poll(() => frames.some((f) => typeof f.payload?.link === "string")).toBe(true);
    const link = frames.find((f) => typeof f.payload?.link === "string")!.payload!.link!;
    adding = spawn(HIDE_CLI, ["device", "add", link], { env: guest.env, stdio: ["pipe", "pipe", "pipe"] });
    const child = adding;
    owned = ownUntilWorkerExit(() => { child.kill("SIGTERM"); });
    adding.stdin!.end("y\n");
    let output = "";
    adding.stdout!.on("data", (chunk) => { output += String(chunk); });
    adding.stderr!.on("data", (chunk) => { output += String(chunk); });
    await expect.poll(() => frames.some((f) => f.type === "pairing" && f.payload?.asks?.length), { timeout: 30_000 }).toBe(true); // wait-ok: the host publishes the pairing ask
    const ask = frames.find((f) => f.type === "pairing" && f.payload?.asks?.length)!.payload!.asks![0]!;
    send("pairing_answer", { request_id: "lan-answer", ask: ask.id, allow: true });
    await expect.poll(() => adding!.exitCode, { message: "guest accepts the candidate's pairing", timeout: 30_000 }).toBe(0); // wait-ok: the pairing CLI exits after the answer
    expect(adding.exitCode, output).toBe(0);
  } finally {
    if (adding) await endChild(adding);
    owned?.disown();
    ws.terminate();
  }
}
