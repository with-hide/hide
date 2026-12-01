// `hide browser` from a device pane over the isolated SSH server: the device's
// CLI reaches hided's relay through its node's link and reads
// and drives the display the same way a local pane does, and fails with the
// Workspace commands' own reason when no desktop is attached (PRD
// hide-browser-cli B34, B40). Setup as in remote-workspace.spec.ts: the two
// SSH pane fixtures, daemon, helper install and desktop profile are private, and
// the device sessions get the private HOME desktop/e2e/device-home.ts proves.
import { expect } from "@playwright/test";
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";
import { startSshPaneFixture, type SshPaneFixture } from "./ssh-pane-fixture";
import { enterWorkspace, showExplorer } from "../../web/e2e/wire";
import { deviceBridges, deviceHome, proveDeviceHome, resetDeviceHome, writeSshConfig } from "./device-home";
import { endChild, HIDE_CLI, hostLog, isolate, launch, test, type Isolated } from "./fixture";

test.describe.configure({ timeout: 300_000 });
test.skip(!process.env.HIDE_E2E_SSH_PORT, "an isolated SSH server is required");

const PAGE = '<!doctype html><meta charset="utf-8"><title>Device page</title><button onclick="document.querySelector(\'output\').textContent=\'clicked from the device\'">Press</button><output></output>';

function quote(value: string): string { return `'${value.replaceAll("'", "'\\''")}'`; }
/** Runs the `hide` the kit linked on the device, in the device's pane. */
async function deviceCli(remote: SshPaneFixture, run: Isolated, bridge: string, args: string[], label: string): Promise<{ status: number; out: string }> {
  const cli = path.join(run.env.HIDE_HOST_CLI_DIR!, "hide");
  const result = await remote.command(`HIDE_STATE_DIR=${quote(path.dirname(bridge))} ${[cli, ...args].map(quote).join(" ")}`, label);
  return { status: result.status, out: result.stdout };
}
const lastJson = (out: string) => JSON.parse(out.trim().split("\n").at(-1) || "{}") as Record<string, unknown>;
const liveBridges = (bridge: string) => fs.existsSync(bridge) ? fs.readdirSync(bridge).filter((name) => fs.existsSync(path.join(bridge, name, "bootstrap.sock"))) : [];
const appliedFor = (log: string, device: string) => fs.readFileSync(log, "utf8").split("\n").some((line) => line.startsWith("{") && line.includes('"apply.completed"') && line.includes(`"${device}"`));

test("hide browser from a device pane reads and clicks its page, and fails like a Workspace command without a desktop", async () => {
  const local = await startSshPaneFixture();
  const remote = await startSshPaneFixture();
  const run = isolate(local, "ssh-browser");
  run.env.HIDE_HOST_HELPER_ROOT = path.join(run.root, "remote-helper");
  run.env.HIDE_HOST_CLI_DIR = path.join(run.root, "remote-bin");
  writeSshConfig(run.env.HOME!, { "isolated-workspace": "ssh-browser" });
  const deviceAccount = deviceHome();
  const bridge = deviceBridges(deviceAccount);
  proveDeviceHome(run.env, "isolated-workspace", deviceAccount);
  resetDeviceHome(deviceAccount);
  const daemonLog = path.join(run.root, "daemon.log");
  const daemonOutput = fs.openSync(daemonLog, "w");
  const daemon = spawn(path.join(path.dirname(HIDE_CLI), "hided"), [], { env: run.env, stdio: ["ignore", daemonOutput, daemonOutput] });
  fs.closeSync(daemonOutput);
  const server = http.createServer((_request, response) => { response.writeHead(200, { "content-type": "text/html; charset=utf-8" }); response.end(PAGE); });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const port = (server.address() as AddressInfo).port;
  let app: Awaited<ReturnType<typeof launch>>["app"] | undefined;
  try {
    await expect.poll(() => run.hide(["status", "--json"]).stdout.includes('"running":true'), { timeout: 30_000 }).toBe(true);
    await local.attach(run);
    ({ app } = await launch(run.env));
    const page = await app.firstWindow();
    await enterWorkspace(page, "fixture");
    const state = JSON.parse(fs.readFileSync(path.join(run.env.HIDE_STATE_DIR!, "hided.json"), "utf8")) as { port: number; token: string };
    await page.evaluate(async ({ port, token }) => {
      await new Promise<void>((resolve, reject) => {
        const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
        const timer = setTimeout(() => reject(new Error("device registration timed out")), 10_000);
        ws.onerror = () => { clearTimeout(timer); reject(new Error("device registration socket failed")); };
        ws.onopen = () => ws.send(JSON.stringify({ token, schema_version: 2 }));
        ws.onmessage = () => {
          ws.send(JSON.stringify({ schema_version: 2, kind: "register_device", payload: {
            label: "SSH browser fixture", ssh_alias: "isolated-workspace", host_consent: true,
          } }));
          clearTimeout(timer); ws.close(); resolve();
        };
      });
    }, { port: state.port, token: state.token });
    await expect.poll(() => liveBridges(bridge).length, { timeout: 60_000 }).toBe(1);
    await expect.poll(() => appliedFor(daemonLog, "ssh-browser"), { timeout: 120_000 }).toBe(true);
    await remote.attach(run, "ssh-browser");

    // While the operator is on this Mac's Workspace, a device agent's page
    // loads on no desk on screen, and the agent reads and drives it there
    // (PRD lane-desk-pair-view B31, B32).
    const behind = await deviceCli(remote, run, bridge, ["browser", "open", `http://localhost:${port}/behind.html`, "--wait"], "device-open-behind");
    expect(behind.status, behind.out).toBe(0);
    expect(lastJson(behind.out)).toMatchObject({ ok: true, value: { page: { state: "loaded" } } });
    const behindDisplay = (lastJson(behind.out).value as { view_id: string }).view_id;
    expect(hostLog(run.env).some((line) => line.event === "browser.loaded_off_screen")).toBe(true);
    const behindShot = await deviceCli(remote, run, bridge, ["browser", "snapshot", behindDisplay], "device-snapshot-behind");
    expect(behindShot.status, behindShot.out).toBe(0);
    const behindPress = /(@\d+) button "Press"/.exec(behindShot.out)?.[1];
    expect(behindPress, behindShot.out).toBeDefined();
    const behindClick = await deviceCli(remote, run, bridge, ["browser", "click", behindDisplay, behindPress!], "device-click-behind");
    expect(behindClick.status, behindClick.out).toBe(0);
    expect(String((lastJson(behindClick.out).value as { changed: unknown }).changed)).toContain("clicked from the device");
    expect(await page.locator("[data-workspace-screen]").getAttribute("data-workspace-screen")).not.toContain("ssh-browser");

    // The operator goes to the device, so its agent's page opens in front:
    // from a pane the operator is not in it would only join the list behind.
    await page.evaluate(async ({ port, token }) => {
      await new Promise<void>((resolve, reject) => {
        const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
        const timer = setTimeout(() => reject(new Error("device focus timed out")), 10_000);
        ws.onerror = () => { clearTimeout(timer); reject(new Error("device focus socket failed")); };
        ws.onopen = () => ws.send(JSON.stringify({ token, schema_version: 2 }));
        ws.onmessage = () => {
          ws.send(JSON.stringify({ schema_version: 2, kind: "focus_device", payload: { device_id: "ssh-browser" } }));
          clearTimeout(timer); ws.close(); resolve();
        };
      });
    }, { port: state.port, token: state.token });
    await expect.poll(() => page.locator("[data-workspace-screen]").getAttribute("data-workspace-screen"), { timeout: 20_000 }).toContain("ssh-browser");
    // An open from the operator's pane comes in front only while the lane is up (PRD lane-desk-pair-view B2).
    await showExplorer(page);
    const opened = await deviceCli(remote, run, bridge, ["browser", "open", `http://localhost:${port}/device.html`, "--wait"], "device-open");
    expect(opened.status, opened.out).toBe(0);
    const display = (lastJson(opened.out).value as { view_id: string }).view_id;
    // The device's agent learns from `checkout show` that it can drive the page.
    const info = lastJson((await deviceCli(remote, run, bridge, ["checkout", "show"], "device-info")).out);
    expect((info.value as { capabilities: string[] }).capabilities).toEqual(expect.arrayContaining(["browser.open", "browser.snapshot", "browser.click", "browser.fill"]));
    const snapshot = await deviceCli(remote, run, bridge, ["browser", "snapshot", display], "device-snapshot");
    expect(snapshot.status, snapshot.out).toBe(0);
    expect(snapshot.out).toMatch(/^# Device page\n# http:\/\/127\.0\.0\.1:\d+\/device\.html\n\n/);
    const press = /(@\d+) button "Press"/.exec(snapshot.out)?.[1];
    expect(press, snapshot.out).toBeDefined();
    const clicked = await deviceCli(remote, run, bridge, ["browser", "click", display, press!], "device-click");
    expect(clicked.status, clicked.out).toBe(0);
    expect(lastJson(clicked.out)).toMatchObject({ ok: true, value: { clicked: press } });
    expect(String((lastJson(clicked.out).value as { changed: unknown }).changed)).toContain("clicked from the device");

    await app.close();
    app = undefined;
    const view = lastJson((await deviceCli(remote, run, bridge, ["view", "list"], "device-view-list")).out);
    const browser = await deviceCli(remote, run, bridge, ["browser", "snapshot", display], "device-snapshot-detached");
    expect(browser.status).not.toBe(0);
    expect(view).toMatchObject({ ok: false, error: { code: "renderer_unavailable" } });
    const refused = view.error as { code: string; message: string };
    expect(lastJson(browser.out)).toMatchObject({ ok: false, error: { code: refused.code, message: refused.message } });
  } catch (error) {
    console.log(hostLog(run.env).map((line) => JSON.stringify(line)).join("\n"));
    console.log(fs.readFileSync(daemonLog, "utf8"));
    throw error;
  } finally {
    await app?.close().catch(() => undefined);
    await new Promise<void>((resolve) => server.close(() => resolve()));
    run.cleanup();
    await endChild(daemon).finally(() => { remote.stop(); local.stop(); });
  }
});
