// Settings › Devices' phones on an isolated engine and a debug hided (PRD
// settings-cleanup B58, B59; operator review 2026-11-23; mission-127): the
// group has no switch and no way to choose, opening the page makes no pairing
// code and starts no relay, the QR window Add device › Phone opens brings the
// relay up and shows one code, closing it ends both, and the phone pause
// switch lives on Notifications. The paired phone, push delivery and revoke
// are `mobile.spec.ts`'s.

import { expect, test } from "@playwright/test";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { startLoopbackRelay, type LoopbackRelay } from "./loopback-relay";
import { closePhoneQr, openPhoneGroup, openPhoneQr } from "./phone-settings";

test.describe.configure({ timeout: 120_000 });

test("the QR window alone brings the relay up and shows a code, and the phone pause switch lives on Notifications", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 800 });
  const engine = await startFixture();
  let relay: LoopbackRelay | null = null;
  let daemon: Daemon | null = null;
  try {
    relay = await startLoopbackRelay();
    daemon = await startHided(engine, "mobile-settings", undefined, relay.env);
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await expect(page.locator("[data-sidebar-overview]")).toBeVisible({ timeout: 20_000 });
    const group = await openPhoneGroup(page);

    // B58: opening the page made no code and, with no phone paired, starts no relay; the group offers no switch and no way to choose.
    await expect(page.locator("[data-mobile-pairing], [data-mobile-qr]")).toHaveCount(0);
    await expect(group.getByRole("switch")).toHaveCount(0);
    await expect(group.locator("[data-mobile-method-open]")).toHaveCount(0);
    await expect(group.locator('[data-mobile-empty="true"]')).toBeVisible();
    expect(relay.rooms()).toBe(0);

    // The QR window brings the relay up for its one code, with its countdown; closing it takes both away.
    const address = await openPhoneQr(page);
    expect(address).toMatch(/^https:\/\/app\.withhide\.dev\/#pair=/);
    expect(relay.rooms()).toBe(1);
    await expect(page.locator("[data-mobile-countdown]")).toHaveText(/Expires in [45]:\d\d · Works once/);
    await closePhoneQr(page);
    await expect(page.locator("[data-mobile-qr]")).toHaveCount(0);
    await expect.poll(() => relay!.rooms()).toBe(0);

    // Phone delivery pauses on the desktop; the phone owns whether it receives notifications.
    await expect(page.locator("[data-phone-push-rest]")).toHaveCount(0);
    await page.locator('[data-settings-tab="notifications"]').click();
    const rest = page.locator("[data-phone-push-rest]");
    await expect(rest).toHaveAttribute("aria-checked", "true");
    await expect(page.getByText("No phone notifications while you use your computer. After 10 minutes away, or when the screen locks, they go to your phone.", { exact: true })).toBeVisible();
    await expect(page.getByText("Choose whether to receive notifications in the phone app settings.", { exact: true })).toBeVisible();
    await rest.click();
    await expect(rest).toHaveAttribute("aria-checked", "false");
  } finally {
    daemon?.stop();
    engine.stop();
    await relay?.stop();
  }
});
