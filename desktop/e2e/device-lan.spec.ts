// Two candidates and an SSH node share this Mac's network. Reachability is
// insufficient: compare the server's peer port with the process that dialed it.
import { expect } from "@playwright/test";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { showDocuments } from "../../web/e2e/wire";
import { captureElectronWindow } from "./electron-window";
import { test } from "./fixture";
import { deviceLanFixture } from "./device-lan-fixture";
import { finishNative } from "./native-teardown";
import { hoverLink, pointOf, withProbe, type Probe } from "./terminal-probe";

test.describe.configure({ timeout: 180_000 }); // wait-ok: two private candidates install and connect through the isolated sshd
test.skip(!process.env.HIDE_E2E_SSH_PORT, "an isolated SSH server is required");
test.skip(process.platform !== "darwin", "this native provenance observer uses macOS lsof; the node contract runs on every system");

function dialOwner(address: string, port: number, peer: number): { pid: number; command: string } | null {
  const rows = execFileSync("/usr/sbin/lsof", ["-nP", `-iTCP@${address}:${port}`, "-sTCP:ESTABLISHED", "-Fpn"], { encoding: "utf8", timeout: 5_000 }); // wait-ok: the native observer exits with the candidate socket ownership
  let pid = 0;
  for (const row of rows.split("\n")) {
    if (row.startsWith("p")) pid = Number(row.slice(1));
    if (row.startsWith("n") && row.includes(`:${peer}->${address}:${port}`)) {
      return { pid, command: execFileSync("/bin/ps", ["-p", String(pid), "-o", "args="], { encoding: "utf8", timeout: 5_000 }).trim() }; // wait-ok: ps answers the process owning the live socket
    }
  }
  return null;
}

for (const place of ["own window", "paired screen"] as const) {
  test(`a device LAN request comes from its node's dial in the ${place}`, async () => {
    const fixture = await deviceLanFixture();
    const address = Object.values(os.networkInterfaces()).flat().find((nic) => nic?.family === "IPv4" && !nic.internal)?.address;
    const seen: { peer: number; owner: ReturnType<typeof dialOwner> }[] = [];
    const server = http.createServer((request, response) => {
      const peer = request.socket.remotePort!;
      seen.push({ peer, owner: dialOwner(address!, (server.address() as { port: number }).port, peer) });
      response.writeHead(200, { "content-type": "text/html" });
      response.end("<!doctype html><title>Device LAN</title><h1>Through the device</h1>");
    });
    const failures: unknown[] = [];
    try {
      expect(address, "the server needs a non-loopback address").toBeDefined();
      await new Promise<void>((resolve) => server.listen(0, address!, resolve));
      const { app, page } = await (place === "own window" ? fixture.ownWindow() : fixture.pairedWindow());
      await withProbe(page);
      const origin = `http://${address}:${(server.address() as { port: number }).port}`;
      for (const entrance of ["meta", "cli"] as const) {
        const url = `${origin}/${entrance}`;
        if (entrance === "meta") {
          // Encode the command so the first URL on screen is its output, not
          // the shell's echo of the command that prints it.
          const escaped = [...Buffer.from(`\n${url}\n`)].map((byte) => `\\${byte.toString(8).padStart(3, "0")}`).join("");
          await fixture.send(`printf '${escaped}'\r`);
          const pane = await page.evaluate(() => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneId()!);
          await expect.poll(() => page.evaluate((id) => (window as unknown as { __hideProbe: Probe }).__hideProbe.paneText(id), pane)).toContain(url);
          const point = await pointOf(page, pane, url, { offset: 7 });
          await hoverLink(page, pane, point);
          await page.keyboard.down("Meta");
          try { await page.mouse.click(point.x, point.y); }
          finally { await page.keyboard.up("Meta"); }
        } else {
          const opened = await fixture.open(url);
          expect(opened.status, opened.stdout).toBe(0);
        }
        await showDocuments(page);
        await expect.poll(() => app.evaluate(({ webContents }, url) => webContents.getAllWebContents().some((web) => web.getURL() === url && web.getTitle() === "Device LAN"), url), { message: `the LAN page loaded by ${entrance} in the ${place}` }).toBe(true);
      }
      const log = path.join(fixture.run.env.HIDE_STATE_DIR!, "Logs", "core.jsonl");
      const nodeDials = () => fs.readFileSync(log, "utf8").trim().split("\n").map((line) => JSON.parse(line) as { kind?: string; device?: string; local_port?: number }).filter((line) => line.kind === "screen_net.dialed" && line.device === fixture.machine);
      await expect.poll(() => seen.length).toBeGreaterThan(1);
      await expect.poll(() => seen.every((request) => nodeDials().some((dial) => dial.local_port === request.peer)), { message: "every server peer port is a dial logged by the device node" }).toBe(true);
      const toolbar = page.locator("[data-browser-toolbar]").last();
      const outside = toolbar.locator('[data-browser-open-default="true"]');
      const externalButton = await outside.count();
      if (process.env.HIDE_E2E_SCREENSHOT_DIR && place === "own window") {
        await toolbar.screenshot({ path: path.join(process.env.HIDE_E2E_SCREENSHOT_DIR, `toolbar-${externalButton ? "before" : "after"}.png`) });
      }
      expect(externalButton, "a device LAN page offers no way to open this computer's network").toBe(0);
      await captureElectronWindow(app, `device-lan-${place.replaceAll(" ", "-")}`, { origin, seen });
      const evidence = process.env.HIDE_E2E_SCREENSHOT_DIR;
      if (evidence) {
        const panel = await app.evaluate(async ({ webContents }, origin) => {
          const page = webContents.getAllWebContents().find((web) => web.getURL().startsWith(origin));
          if (!page) throw new Error("the candidate's LAN page is gone");
          return (await page.capturePage()).toPNG().toString("base64");
        }, origin);
        fs.writeFileSync(path.join(evidence, `panel-${place.replaceAll(" ", "-")}.png`), Buffer.from(panel, "base64"));
        const candidate = await app.evaluate(({ BrowserWindow }) => {
          const windows = BrowserWindow.getAllWindows();
          return { pid: process.pid, windows: windows.length, source: windows[0]!.getMediaSourceId() };
        });
        expect(candidate.windows, "only this candidate's one window is captured").toBe(1);
        execFileSync("/usr/sbin/screencapture", ["-x", "-o", "-l", candidate.source.split(":")[1]!, path.join(evidence, `native-${place.replaceAll(" ", "-")}.png`)], { timeout: 5_000 }); // wait-ok: the native observer exits with the candidate socket ownership
        fs.writeFileSync(path.join(evidence, `dial-${place.replaceAll(" ", "-")}.json`), JSON.stringify({ origin, seen, candidate, nodeDials: nodeDials() }, null, 2));
      }
      expect(seen.every((request) => request.owner?.command.includes(fixture.run.env.HIDE_HOST_HELPER_ROOT!) && /\bnode\b/.test(request.owner.command)), JSON.stringify(seen)).toBe(true);
    } catch (error) {
      failures.push(error);
    }
    await finishNative(failures, [["close the LAN server", async () => {
      server.closeAllConnections();
      await new Promise<void>((resolve) => server.close(() => resolve()));
    }], ["stop the device LAN fixture", fixture.stop]]);
  });
}
