// Another computer's Settings › Devices › Phones works on its screen in this
// window as on its own (UI_BEHAVIOR.md, Settings › Devices' phones; D-70,
// D-76): two candidates paired by link on this Mac, the guest's window
// showing the host's screen. That screen turns the host's phones on, opens
// the QR from Add device with no computer to add, and the host's code ends
// once the screen leaves the page. An e2e because the flow crosses the
// window, the screen's page, the peer link and the host's Mobile, which no
// unit test sees together.
import { expect, type ElectronApplication } from "@playwright/test";
import { WebSocket } from "ws";
import { FakeTailscale } from "../../web/e2e/fake-tailscale";
import { pairCandidates } from "./device-lan-fixture";
import { connectHome, isolate, launch, screenshot, test, type Isolated } from "./fixture";
import { finishNative } from "./native-teardown";

test.describe.configure({ timeout: 120_000 }); // wait-ok: two candidates start, pair and load a screen

/** A candidate that pairs by link on loopback only. */
function candidate(label: string, machine: string): Isolated {
  const run = isolate({}, label);
  run.env.HIDE_MACHINE_ID = machine;
  run.env.HIDE_PEER_DIRECT = "127.0.0.1:0";
  run.env.HIDE_RELAY_URL = "ws://127.0.0.1:9/ws";
  return run;
}

/** The host's `mobile` frames, as a window of the host that never opens Settings › Devices receives them. */
async function hostMobile(host: { origin: string; token: string }): Promise<{ qr: () => string | null | undefined; close: () => void }> {
  const ws = new WebSocket(host.origin.replace(/^http/, "ws") + "/ws", { headers: { origin: host.origin } });
  let last: { qr?: string | null } | undefined;
  ws.onmessage = (event) => {
    const frame = JSON.parse(String(event.data)) as { type?: string; payload?: { qr?: string | null } };
    if (frame.type === "mobile") last = frame.payload;
  };
  await expect.poll(() => ws.readyState).toBe(WebSocket.OPEN);
  ws.send(JSON.stringify({ token: host.token, schema_version: 2, client_kind: "web" }));
  await expect.poll(() => last !== undefined).toBe(true);
  return { qr: () => last?.qr, close: () => ws.terminate() };
}

test("another computer's screen turns its phones on and shows the QR, and the code ends when it leaves the page", async () => {
  const tailscale = new FakeTailscale();
  tailscale.install();
  tailscale.ready();
  const host = candidate("phones-host", "phones-host");
  host.env.HIDE_TAILSCALE_BIN = tailscale.bin;
  const guest = candidate("phones-guest", "phones-guest");
  guest.env.HIDE_DESKTOP_SYSTEM_LANGUAGE = "ko-KR";
  let app: ElectronApplication | null = null;
  let mobile: Awaited<ReturnType<typeof hostMobile>> | null = null;
  const failures: unknown[] = [];
  try {
    const hostDaemon = await connectHome(host);
    await connectHome(guest);
    await pairCandidates(hostDaemon, guest);
    mobile = await hostMobile(hostDaemon);
    const launched = await launch(guest.env);
    app = launched.app;
    const tile = launched.page.locator('[data-rail-tile="phones-host"]');
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://phones-host/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://phones-host/")!;
    await screen.locator("[data-open-settings]").click();
    await screen.locator('[data-settings-tab="devices"]').click();
    const group = screen.locator('[data-mobile-tab="true"]');
    await expect(group).toBeVisible();

    // The host's way and switch, from its screen.
    await screen.locator("[data-mobile-method-open]").click();
    const way = screen.locator("[data-mobile-method-dialog]");
    await way.locator("[data-mobile-advanced] summary").click();
    await way.getByRole("switch").click();
    await expect(screen.locator('[data-mobile-method-dialog="tailscale"]')).toBeVisible();
    await screen.keyboard.press("Escape");
    await screen.locator('[data-mobile-switch="true"]').click();
    await expect(group).toHaveAttribute("data-mobile-exposure", "exposed", { timeout: 20_000 }); // wait-ok: the host's Mobile checks the fake Tailscale and serves
    await screenshot(screen, "remote-phones-group-ko");

    // Add device there is a phone's: the QR window, with no computer to add.
    await screen.locator('[data-device-add-open="true"]').click();
    await expect(screen.locator("[data-add-device-dialog], [data-add-choose]")).toHaveCount(0);
    const qr = screen.locator("[data-mobile-qr]");
    await expect(qr).toBeVisible({ timeout: 20_000 }); // wait-ok: the host makes the code and sends its frame over the link
    // The code shown there is the host's one code, the one its own windows show.
    await expect.poll(() => typeof mobile!.qr()).toBe("string");
    await expect(qr).toHaveAttribute("data-mobile-qr", mobile.qr()!);
    await screenshot(screen, "remote-phones-qr-ko");

    // The screen leaves Settings › Devices: the host's code ends with it.
    await screen.keyboard.press("Escape");
    await screen.locator('[data-settings-tab="general"]').click();
    await expect.poll(() => mobile!.qr(), { timeout: 20_000 }).toBeNull(); // wait-ok: the screen's leaving crosses the link to the host's Mobile
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the host's socket", () => mobile?.close()],
    ["close the window", async () => { await app?.close(); }],
    ["clean the guest", () => guest.cleanup()],
    ["clean the host", () => host.cleanup()],
    ["remove the fake Tailscale", () => tailscale.remove()],
  ]);
});
