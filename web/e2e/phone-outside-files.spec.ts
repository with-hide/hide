// What an agent opens reads on the phone with no Hide window open (mission-177), whether the window closed since or none ever
// was: a paired phone is someone to see it. First, a file outside every project opened in the window: the desktop
// window grants the file and shows its tab, the operator closes the app, and the phone's 볼 것 opens the file from this
// computer's daemon, which kept where it lies. A file the operator clicked in the agent's terminal is the window's alone and
// says the app is closed, and one that went away or sits behind a swapped link says why with nothing of what is there now. Only this flow crosses the
// agent's `hide`, the window's grant, the core's View, the daemon and the phone; what each kind of change answers is
// `hided/src/outside_files.rs`'s own tests.

import { expect, test, type Page } from "@playwright/test";
import { randomBytes } from "node:crypto";
import fs from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import os from "node:os";
import path from "node:path";
import { agentPane } from "./agent-pane";
import { startCaller, startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { connectControl, useControl } from "./hided-control.mjs";
import { startLoopbackRelay, type LoopbackRelay } from "./loopback-relay";
import { pairPhone, phoneRow } from "./phone-pair";

test.describe.configure({ timeout: 120_000 }); // wait-ok: pairing a phone and a native agent start precede three opens and four reads.
test.use({ actionTimeout: 15_000 });

/** The gateway a desktop window registers, answering for its files alone: it grants every file it is asked to open. */
async function desktopGateway(daemon: Daemon): Promise<{ reads: string[]; close: () => Promise<void> }> {
  const reads: string[] = [];
  const server: Server = createServer((request, response) => {
    let body = "";
    request.on("data", (chunk) => { body += String(chunk); });
    request.on("end", () => {
      if (request.url === "/external-open") {
        const { path: asked } = JSON.parse(body) as { path: string };
        response.setHeader("Content-Type", "application/json");
        response.end(JSON.stringify({ grant: { id: randomBytes(16).toString("hex"), name: path.posix.basename(asked), kind: "text" } }));
        return;
      }
      if (request.url === "/external-read") reads.push(body);
      response.writeHead(404).end();
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const registration = JSON.stringify({
    owner_pid: process.pid,
    endpoint: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    token: randomBytes(24).toString("hex"),
  });
  const say = async (method: "POST" | "DELETE") => {
    const answer = await fetch(`${daemon.origin}/browser-control`, { method, headers: { authorization: `Bearer ${daemon.token}`, "content-type": "application/json" }, body: registration });
    expect(answer.ok).toBe(true);
  };
  await say("POST");
  return {
    reads,
    close: async () => {
      await say("DELETE");
      await new Promise((resolve) => server.close(resolve));
    },
  };
}

/** Opens the file named `name` from the phone's 볼 것 list and goes back to the list once `check` holds. */
async function onPhone(phone: Page, name: string, check: () => Promise<void>): Promise<void> {
  await phone.locator("[data-phone-look]", { hasText: name }).tap();
  await check();
  await phone.locator('[data-phone-back="looks"]').tap();
  await expect(phone.locator("[data-phone-look]").first()).toBeVisible();
}

// @platform: an agent's open of a file, and the daemon's read of it, go by the system's own paths.
test("a file outside every project that the agent opened reads on the phone after the Hide window closed", { tag: "@platform" }, async ({ browser }) => {
  const scratch = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hide-phone-outside-")));
  const put = (name: string, text: string) => {
    const file = path.join(scratch, name);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
    return file;
  };
  const engine = await startFixture({ agents: false });
  let relay: LoopbackRelay | null = null;
  let daemon: Daemon | null = null;
  let context: Awaited<ReturnType<typeof pairPhone>>["context"] | null = null;
  try {
    relay = await startLoopbackRelay();
    daemon = await startHided(engine, "phone-outside-files", undefined, relay.env);
    const paired = await pairPhone(browser, daemon, relay);
    context = paired.context;
    const phone = paired.phone;
    const pane = engine.panes[0];
    const agent = await agentPane(engine, daemon.stateDir, pane);

    // The desktop window is open: the agent opens three files outside the project, and the operator clicks a fourth in its terminal.
    const gateway = await desktopGateway(daemon);
    await useControl(await connectControl({ ...daemon, clientKind: "desktop" }), async (window) => {
      for (const file of [put("report.txt", "as the agent opened it"), put("gone.txt", "here for now"), put("linked/notes.txt", "the agent's notes")]) {
        const opened = await agent(["file", "open", file]);
        expect(opened.status, opened.out).toBe(0);
      }
      window.send("external_open", { grant: randomBytes(16).toString("hex"), name: "clicked.txt", kind: "text", pane_id: pane, opener_pane: pane });
    });
    // The operator closes the app: no window is left, and the files change on the disk.
    await gateway.close();
    put("report.txt", "written after the window closed");
    fs.rmSync(path.join(scratch, "gone.txt"));
    fs.renameSync(path.join(scratch, "linked"), path.join(scratch, "moved"));
    put("secret/notes.txt", "SECRET behind the link");
    fs.symlinkSync(path.join(scratch, "secret"), path.join(scratch, "linked"), "junction");

    await (await phoneRow(phone, pane)).tap();
    await phone.locator('[data-phone-view="looks"]').tap();
    await expect(phone.locator("[data-phone-look]")).toHaveCount(4);
    await onPhone(phone, "report.txt", () => expect(phone.locator('[data-phone-look-state="text"]')).toContainText("written after the window closed"));
    await onPhone(phone, "gone.txt", () => expect(phone.locator('[data-phone-look-state="not_found"]')).toBeVisible());
    await onPhone(phone, "notes.txt", async () => {
      await expect(phone.locator('[data-phone-look-state="file_replaced"]')).toBeVisible();
      await expect(phone.getByText("SECRET")).toHaveCount(0);
    });
    await onPhone(phone, "clicked.txt", () => expect(phone.locator('[data-phone-look-state="no_window"]')).toBeVisible());
    expect(gateway.reads, "the window was asked for no file").toEqual([]);
  } finally {
    await context?.close();
    daemon?.stop();
    engine.stop();
    await relay?.stop();
    fs.rmSync(scratch, { recursive: true, force: true });
  }
});

test("with no Hide window open, what the agent opens comes onto the phone as it opens", async ({ browser }) => {
  const scratch = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "hide-phone-no-window-")));
  const engine = await startCaller();
  let relay: LoopbackRelay | null = null;
  let daemon: Daemon | null = null;
  let context: Awaited<ReturnType<typeof pairPhone>>["context"] | null = null;
  try {
    relay = await startLoopbackRelay();
    daemon = await startHided(engine, "phone-no-window", undefined, relay.env);
    const paired = await pairPhone(browser, daemon, relay);
    context = paired.context;
    const phone = paired.phone;
    const { pane } = engine;
    const agent = engine.runAs(pane);
    const health = async () => ((await (await fetch(`${daemon!.origin}/health`)).json()) as { renderers: number }).renderers;
    await expect.poll(health, "the pairing's window is gone").toBe(0);
    await (await phoneRow(phone, pane)).tap();

    const project = path.join(engine.root, "fixture");
    fs.writeFileSync(path.join(project, "plan.txt"), "the plan of the project");
    fs.writeFileSync(path.join(project, "page.html"), "<!doctype html><title>Page</title><p>the project's page</p>");
    fs.writeFileSync(path.join(scratch, "mockup.html"), "<!doctype html><title>Mockup</title><p>the mockup beside no project</p>");
    const open = async (...args: string[]) => {
      const opened = await agent(args);
      expect(opened.status, opened.out).toBe(0);
    };
    await open("file", "open", path.join(project, "plan.txt"));
    await phone.locator('[data-phone-view="looks"]').tap();
    await expect(phone.locator("[data-phone-look]")).toHaveCount(1);
    // The list is on the phone's screen, and each open comes onto it.
    await open("browser", "open", path.join(project, "page.html"));
    await expect(phone.locator("[data-phone-look]", { hasText: "page.html" })).toBeVisible();
    await open("diff", "open", path.join(project, "plan.txt"));
    await expect(phone.locator("[data-phone-look]")).toHaveCount(3);
    // The project's other new file stands before it in the change, and the file the agent opened is the one unfolded.
    await phone.locator('[data-phone-look]:has-text("plan.txt")').filter({ hasNotText: "Document" }).tap();
    const changed = phone.locator("[data-phone-look-file]");
    await expect(changed.first()).toHaveAttribute("data-phone-look-file", "page.html");
    await expect(changed.filter({ has: phone.locator('[aria-expanded="true"]') })).toHaveCount(1);
    await expect(phone.locator('[data-phone-look-file="plan.txt"] [data-phone-look-line="added"]')).toContainText("the plan of the project");
    await expect(phone.locator("[data-phone-viewing] h1")).toHaveText("Changed code · plan.txt");
    await phone.locator('[data-phone-back="looks"]').tap();
    await open("browser", "open", path.join(scratch, "mockup.html"));
    await expect(phone.locator("[data-phone-look]", { hasText: "mockup.html" })).toBeVisible();
    await phone.locator("[data-phone-look]", { hasText: "mockup.html" }).tap();
    await expect(phone.frameLocator("[data-phone-look-state] iframe").getByText("the mockup beside no project")).toBeVisible();
    expect(await health(), "no window opened for any of it").toBe(0);
  } finally {
    await context?.close();
    daemon?.stop();
    engine.stop();
    await relay?.stop();
    fs.rmSync(scratch, { recursive: true, force: true });
  }
});
