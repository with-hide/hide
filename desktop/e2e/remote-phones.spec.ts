// Another computer's Settings › Devices › Phones works on its screen in this
// window as on its own (UI_BEHAVIOR.md, Settings › Devices' phones; D-70,
// D-76; mission-127): two candidates paired by link on this Mac, the guest's
// window showing the host's screen. That screen opens the host's QR from Add
// device with no computer to add, which brings the host's relay up, and the
// host's code ends once the screen leaves the page. An e2e because the flow
// crosses the window, the screen's page, the peer link and the host's Mobile,
// which no unit test sees together.
import { expect, type ElectronApplication } from "@playwright/test";
import { WebSocket } from "ws";
import { startLoopbackRelay, type LoopbackRelay } from "../../web/e2e/loopback-relay";
import { onLoopback, pairCandidates } from "./device-lan-fixture";
import { connectHome, isolate, launch, screenshot, shellPage, test } from "./fixture";
import { finishNative } from "./native-teardown";

test.describe.configure({ timeout: 120_000 }); // wait-ok: two candidates start, pair and load a screen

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

test("another computer's screen shows its QR, and the code ends when it leaves the page", async () => {
  const relay: LoopbackRelay = await startLoopbackRelay();
  const host = onLoopback(isolate({}, "phones-host"), "phones-host");
  host.env.HIDE_RELAY_URL = relay.url;
  const guest = onLoopback(isolate({}, "phones-guest"), "phones-guest");
  guest.env.HIDE_DESKTOP_SYSTEM_LANGUAGE = "ko-KR";
  let app: ElectronApplication | null = null;
  let mobile: Awaited<ReturnType<typeof hostMobile>> | null = null;
  const failures: unknown[] = [];
  try {
    const hostDaemon = await connectHome(host);
    await connectHome(guest);
    await pairCandidates(hostDaemon, guest);
    mobile = await hostMobile(hostDaemon);
    ({ app } = await launch(guest.env));
    // The window draws its shell, the core lists the paired machine in the
    // rail, and the machine connects: three steps, each waited for on its own,
    // so a failure names the one that did not happen. One five-second wait
    // for a connected tile started while the window was still loading the
    // shell (with-hide/hide#3501).
    const window = await shellPage(app);
    const tile = window.locator('[data-rail-tile="phones-host"]');
    await expect(tile).toBeVisible();
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://phones-host/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://phones-host/")!;
    await screen.locator("[data-open-settings]").click();
    await screen.locator('[data-settings-tab="devices"]').click();
    const group = screen.locator('[data-mobile-tab="true"]');
    await expect(group).toBeVisible();

    // The host's group from its screen: no switch and no way to choose.
    await expect(group.getByRole("switch")).toHaveCount(0);
    await expect(group.locator("[data-mobile-method-open]")).toHaveCount(0);
    await screenshot(screen, "remote-phones-group-ko");

    // Add device there is a phone's: the QR window, with no computer to add.
    await screen.locator('[data-device-add-open="true"]').click();
    await expect(screen.locator("[data-add-device-dialog], [data-add-choose]")).toHaveCount(0);
    const qr = screen.locator("[data-mobile-qr]");
    await expect(qr).toBeVisible({ timeout: 20_000 }); // wait-ok: the host's relay comes up for the code and the frame crosses the link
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
    ["stop the relay", () => relay.stop()],
  ]);
});
