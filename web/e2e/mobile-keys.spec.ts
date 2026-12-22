// The keys over the phone's terminal (with-hide/hide issue 3978) cross the phone, the daemon and the pane's holder: what the
// program reads for each, a key tapped before the one ahead of it was answered, and their size on a real page at a phone's widths.
import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";
import { sendKeys, withControl } from "./daemon-actions";
import { setAgentState } from "./fixture-agents";
import { startLoopbackRelay, type LoopbackRelay } from "./loopback-relay";
import { pairPhone, phoneRow } from "./phone-pair";
import { screenshot } from "./wire";

/** `typed` is what an agent's program read since the terminal opened, Enter as a new line whichever way its terminal gives it. */
type Phone = { daemon: Daemon; phone: Page; relay: LoopbackRelay; pane: string; other: string; type: (text: string) => Promise<void>; typed: (pane?: 0 | 1) => string };

async function onTerminal(browser: Parameters<typeof pairPhone>[0], check: (fixture: Phone) => Promise<void>): Promise<void> {
  const fixture = await startFixture();
  let relay: LoopbackRelay | null = null;
  let daemon: Daemon | null = null;
  let context: Awaited<ReturnType<typeof pairPhone>>["context"] | null = null;
  try {
    relay = await startLoopbackRelay();
    const live = daemon = await startHided(fixture, "mobile-keys", undefined, relay.env);
    const paired = await pairPhone(browser, live, relay, { viewport: { width: 393, height: 852 } });
    context = paired.context;
    const [pane, other] = fixture.panes;
    await openTerminal(paired.phone, pane);
    const read = (at: 0 | 1) => fs.existsSync(fixture.inputLogs[at]) ? fs.readFileSync(fixture.inputLogs[at], "utf8") : "";
    const before = [read(0), read(1)].map((log) => log.length) as [number, number];
    await check({ daemon: live, phone: paired.phone, relay, pane, other, type: (text) => withControl(live, async (control) => sendKeys(control, pane, text)), typed: (at = 0) => read(at).slice(before[at]).replaceAll("\r", "\n") });
  } finally {
    await context?.close(); daemon?.stop(); fixture.stop(); await relay?.stop();
  }
}

async function openTerminal(phone: Page, pane: string): Promise<void> {
  await (await phoneRow(phone, pane)).tap();
  await phone.locator('[data-phone-view="terminal"]').tap();
  await expect(phone.locator("[data-phone-arrows]")).toBeVisible();
}

const key = (phone: Page, name: string) => phone.getByRole("button", { name, exact: true });

// @platform: a key reaches the program through the native pane holder.
test("the terminal's keys reach the program as those keys, and keys tapped ahead of the answers arrive once each in order", { tag: "@platform" }, async ({ browser }) => {
  await onTerminal(browser, async ({ phone, relay, typed, other }) => {
    let sent = "";
    for (const [name, bytes] of [["Tab", "\t"], ["Shift+Tab", "\x1b[Z"], ["Left arrow", "\x1b[D"], ["Right arrow", "\x1b[C"], ["Up arrow", "\x1b[A"], ["Down arrow", "\x1b[B"], ["Escape", "\x1b"]] as const) {
      await key(phone, name).tap();
      sent += bytes;
      await expect.poll(() => typed(), { message: name }).toBe(sent);
    }
    // ✥ types nothing: the next key is all the program reads.
    await key(phone, "Arrow keys").tap();
    await expect(key(phone, "Left arrow")).toBeHidden();
    await key(phone, "Arrow keys").tap();

    // The computer's answers do not come back: one key is on its way and the others wait behind it.
    const release = relay.holdAnswers();
    await key(phone, "Down arrow").tap();
    await key(phone, "Down arrow").tap();
    await key(phone, "Enter").tap();
    await expect.poll(() => typed()).toBe(`${sent}\x1b[B`);
    release();
    await expect.poll(() => typed()).toBe(`${sent}\x1b[B\x1b[B\n`);

    // Keys that wait go nowhere once another agent's terminal opens.
    const before = typed();
    const releaseAgain = relay.holdAnswers();
    await key(phone, "Left arrow").tap();
    await key(phone, "Right arrow").tap();
    await expect.poll(() => typed()).toBe(`${before}\x1b[D`);
    await phone.locator('[data-phone-back="true"]').tap();
    releaseAgain();
    await openTerminal(phone, other);
    await key(phone, "Tab").tap();
    await expect.poll(() => typed(1)).toBe("\t");
    expect(typed()).toBe(`${before}\x1b[D`);
  });
});

test("a held Ctrl or Alt goes with the next key, tapped or typed, and a key made on the phone stands on its rows", async ({ browser }) => {
  await onTerminal(browser, async ({ phone, typed }) => {
    const reply = phone.locator("[data-phone-reply]");
    await key(phone, "Ctrl").tap();
    await expect(reply).toBeFocused();
    await phone.keyboard.type("r");
    await expect.poll(() => typed()).toBe("\x12");
    await expect(reply).toHaveValue("");
    await key(phone, "Alt").tap();
    await screenshot(phone, "mobile-keys-held");
    await key(phone, "Left arrow").tap();
    await expect.poll(() => typed()).toBe("\x12\x1b[1;3D");

    // A key held opens the choice of keys; one made there is pressed as the others are.
    const box = (await key(phone, "Ctrl-C").boundingBox())!;
    const input = await phone.context().newCDPSession(phone);
    await input.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: box.x + box.width / 2, y: box.y + box.height / 2 }] });
    const chooser = phone.locator("[data-phone-key-chooser]");
    await expect(chooser).toBeVisible();
    await input.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await input.detach();
    await chooser.locator("[data-phone-make-key]").fill("o");
    await screenshot(phone, "mobile-keys-choose");
    await chooser.locator("[data-phone-make-add]").tap();
    await phone.keyboard.press("Escape");
    await expect(chooser).toHaveCount(0);
    await key(phone, "Ctrl+O").tap();
    // Holding Ctrl-C pressed nothing.
    await expect.poll(() => typed()).toBe("\x12\x1b[1;3D\x0f");
  });
});

test("■ goes ahead of the keys that wait, once and to the program it was pressed for", async ({ browser }) => {
  await onTerminal(browser, async ({ daemon, phone, relay, pane, typed }) => {
    await setAgentState(daemon, pane, "working");
    const stop = phone.locator("[data-phone-stop]");
    await expect(stop).toBeVisible();
    const before = typed();

    // Nine keys while the computer's answers do not come back: one reached the program, eight wait, and ■ still takes a press.
    const release = relay.holdAnswers();
    for (let tap = 0; tap < 9; tap += 1) await key(phone, tap === 0 ? "Left arrow" : "Right arrow").tap();
    await expect(key(phone, "Right arrow")).toBeDisabled();
    await expect.poll(() => typed()).toBe(`${before}\x1b[D`);
    await stop.tap();
    await expect(stop).toHaveAttribute("aria-pressed", "true");
    await screenshot(phone, "mobile-keys-stop-taken");
    await stop.tap();
    release();

    // The stand-in's own interrupt key, Escape, is next, and then only what is tapped after it.
    await expect.poll(() => typed()).toBe(`${before}\x1b[D\x1b`);
    await expect(key(phone, "Up arrow")).toBeEnabled();
    await key(phone, "Up arrow").tap();
    await expect.poll(() => typed()).toBe(`${before}\x1b[D\x1b\x1b[A`);
  });
});

test("the arrow row gives and takes its own room, keeps its state for every terminal and fits a narrow phone with larger text", async ({ browser }) => {
  await onTerminal(browser, async ({ phone, pane, other, type }) => {
    await type(`${Array.from({ length: 120 }, (_, at) => `output ${String(at).padStart(3, "0")}`).join("\n")}\nNEWEST`);
    const scroll = phone.locator("[data-phone-scrollback]");
    const line = (text: string) => scroll.locator("pre > span", { hasText: text }).first();
    await expect(line("NEWEST")).toBeInViewport();
    const toggle = key(phone, "Arrow keys");
    const height = async () => (await scroll.boundingBox())!.height;

    // Folding gives the terminal the row's room, and the newest line stays in sight both ways.
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    const open = await height();
    await screenshot(phone, "mobile-keys-open");
    await toggle.tap();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect.poll(height).toBe(open + 54);
    await expect(line("NEWEST")).toBeInViewport({ ratio: 1 });
    await screenshot(phone, "mobile-keys-closed");
    // The row comes back in the moment the terminal scrolled by itself, as it does for each line that arrives.
    await scroll.evaluate((element) => {
      element.scrollTop -= 10;
      document.querySelector<HTMLElement>("[data-phone-arrows]")!.click();
    });
    await expect.poll(height).toBe(open);
    await expect(line("NEWEST")).toBeInViewport({ ratio: 1 });

    // A reader of older output keeps their place.
    await scroll.evaluate((element) => { element.scrollTop = element.scrollHeight / 2; });
    const place = () => scroll.evaluate((element) => element.scrollTop);
    const read = await place();
    await toggle.tap();
    await expect.poll(height).toBe(open + 54);
    expect(await place()).toBe(read);

    // Folded stays folded in another agent's terminal and after a load of the page.
    await phone.locator('[data-phone-back="true"]').tap();
    await openTerminal(phone, other);
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await phone.reload();
    await openTerminal(phone, pane);
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(key(phone, "Left arrow")).toBeHidden();
    await toggle.tap();

    for (const width of [320, 360, 393]) {
      // The phone's own text, then 1.3 and 2 times as large.
      for (const scale of [1.25, 1.625, 2.5]) {
        await phone.setViewportSize({ width, height: 852 });
        await phone.evaluate((to) => document.documentElement.style.setProperty("--interface-scale", String(to)), scale);
        const keys = await phone.locator("[data-phone-key], [data-phone-arrows]").evaluateAll((all) => all.map((one) => {
          const box = one.getBoundingClientRect();
          return { name: one.getAttribute("aria-label"), width: box.width, height: box.height, left: box.left, right: box.right, top: box.top, cut: one.scrollWidth > one.clientWidth };
        }));
        expect(keys.map((one) => one.name)).toEqual(["Ctrl", "Alt", "Left arrow", "Up arrow", "Down arrow", "Right arrow", "Escape", "Tab", "Shift+Tab", "Ctrl-C", "Arrow keys", "Enter"]);
        const poor = keys.filter((one) => one.width < 44 || one.height < 44 || one.left < 0 || one.right > width || one.cut);
        expect(poor, `keys too small, off the page or cut at ${width} px, text ${scale}`).toEqual([]);
        if (scale === 1.25) {
          expect(new Set(keys.map((one) => one.top)).size, `rows at ${width} px`).toBe(2);
          await screenshot(phone, `mobile-keys-open-${width}`);
        }
      }
    }
  });
});
