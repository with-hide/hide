// Talk mode in the bot room's box (docs/ui-behavior/voice-input.md, Talk mode, mission-167): one round on a candidate
// app with a fake microphone, its daemon transcribing with the small test model and Hide Bot answering through the
// stand-in seat the web specs use (`web/e2e/bot-seat.ts`). The waveform turns talk on; the recording's words go as a
// message marked 🎤 once the person stops; the answer is read with the system's voice, read from the page's own
// `speechSynthesis`; and the box listens again. A runner with no voice proves the no-voice path instead and says so in
// its log. esc ends the talk, and the dictation chord pressed twice turns it on again.

import { expect, type Page } from "@playwright/test";
import { botSeatReady, installBotSeat, seedDeskStore } from "../../web/e2e/bot-seat";
import { enterWorkspace } from "../../web/e2e/wire";
import { launchShell, nodeOf, startStack, test } from "./fixture";
import { fakeMicrophone, quietAfter, RECORDING, testModel, useTestModel } from "./voice-fixture";
import { TALK_OFFERED } from "../../web/src/voice/talkOffer";

// Talk mode is hidden in the product until its speed is good enough (operator decision 2026-12-20): the built app offers
// no talk, so this flow has nothing to press until `TALK_OFFERED` is on again; the composer's and the phone's unit tests
// keep talk itself covered meanwhile.
test.skip(!TALK_OFFERED, "talk mode is hidden (TALK_OFFERED off, operator 2026-12-20)");

/** What the spec reads from the page as the talk runs. */
type Watched = { phases: string[]; starts: number; cancels: number; spoken: string[]; speech: string[] };

/**
 * Records, from the page: each state the talk bar shows in turn, the engine sessions the window starts and cancels, and
 * what the system voice is asked to read and how each utterance goes (`start`, `end`, `error:<why>`).
 */
function watchTalk(): void {
  const watched: Watched = { phases: [], starts: 0, cancels: 0, spoken: [], speech: [] };
  (window as unknown as { hideE2eTalk: Watched }).hideE2eTalk = watched;
  const note = () => {
    const bar = document.querySelector<HTMLElement>("[data-talk-bar]")?.dataset.talkBar ?? "off";
    if (watched.phases.at(-1) !== bar) watched.phases.push(bar);
  };
  new MutationObserver(note).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["data-talk-bar"] });
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    if (typeof data === "string") {
      if (data.includes('"kind":"voice_start"')) watched.starts += 1;
      if (data.includes('"kind":"voice_cancel"')) watched.cancels += 1;
    }
    return send.call(this, data);
  };
  const speak = speechSynthesis.speak.bind(speechSynthesis);
  speechSynthesis.speak = (utterance) => {
    watched.spoken.push(utterance.text);
    utterance.addEventListener("start", () => watched.speech.push(`start:${utterance.text}`));
    utterance.addEventListener("end", () => watched.speech.push(`end:${utterance.text}`));
    utterance.addEventListener("error", (event) => watched.speech.push(`error:${event.error}`));
    speak(utterance);
  };
}

const watched = (page: Page) => page.evaluate(() => (window as unknown as { hideE2eTalk: Watched }).hideE2eTalk);

test("talks in the bot room: the waveform listens, the words go marked 🎤 at the pause, the answer is read with the system voice, and it listens again until esc", { tag: "@platform" }, async () => {
  test.setTimeout(300_000);
  const model = await testModel();
  test.skip(model === null, "the lane could not fetch the speech model (its preparation step says why)");
  if (model === null) return;
  // The words once, then a minute and a half of quiet, so the fake device's loop does not speak again in the round.
  const recording = quietAfter(RECORDING, 90);
  const stack = await startStack("voice-talk", {
    agents: false,
    prepare: (fixture, run) => {
      useTestModel(run.env, model);
      installBotSeat(fixture, run.env.HOME!);
      seedDeskStore(run.env.HIDE_STATE_DIR!);
    },
  });
  let log = "not run";
  try {
    await botSeatReady(stack.daemon, { node: nodeOf(stack.run.env as Record<string, string>) });
    const { app, page } = await launchShell(stack.run.env, { switches: fakeMicrophone(recording) });
    try {
      await enterWorkspace(page, "fixture");
      await page.locator('[data-sidebar-bot="hide"]').click();
      const room = page.locator('[data-desk-find-scope="room"]');
      const box = room.locator("[data-desk-composer]").first();
      const field = box.locator("[data-desk-composer-input]");
      await expect(box.locator("[data-talk-button]")).toBeVisible();

      // 🎤's hint says that its chord pressed twice is talk mode.
      await box.locator("[data-voice-button]").hover();
      await expect(page.getByRole("tooltip")).toContainText(`${process.platform === "darwin" ? "⇧⌘S" : "Alt+Shift+S"} · `);
      await page.mouse.move(0, 0);

      await page.evaluate(watchTalk);
      await box.locator("[data-talk-button]").click();
      await expect(box.locator("[data-talk-bar='listening']")).toBeVisible({ timeout: 30_000 }); // wait-ok: the microphone opened and the engine's session started

      // The person stops: the words go at once, as a message marked spoken.
      const spoken = room.locator("[data-desk-item='user']").filter({ has: page.locator("[data-desk-spoken]") });
      await expect(spoken).toContainText(/settings/i, { timeout: 90_000 }); // wait-ok: the model loaded, the phrase was transcribed, the pause ended the turn and the core took it
      await expect(room.locator('[data-desk-item="reply"][data-desk-reply="done"]').last()).toContainText("Done", { timeout: 60_000 }); // wait-ok: the seat's process starts and answers one turn

      // The answer is read with the system voice; a runner whose voice cannot speak (no audio device) proves the failure
      // path instead, and one with no voice the no-voice path, each said in its log.
      const voices = await page.evaluate(() => speechSynthesis.getVoices().map((one) => `${one.name} (${one.lang})`));
      if (voices.length > 0) {
        await expect.poll(async () => (await watched(page)).speech.some((one) => one === "start:Done" || one.startsWith("error:")), { timeout: 30_000 }).toBe(true); // wait-ok: the system voice starts the answer or fails
        const failed = (await watched(page)).speech.find((one) => one.startsWith("error:"));
        if (failed) console.log(`voice-talk: this runner lists ${voices.length} voices but its voice failed (${failed}); it proves the failure path: the answer shows, the failure goes to the log, it listens again`);
        else await expect.poll(async () => (await watched(page)).speech, { timeout: 30_000 }).toContain("end:Done"); // wait-ok: the system voice reads the answer through
      } else {
        console.log("voice-talk: this runner lists no system voice; it proves the no-voice path: the answer shows, nothing is read");
        await expect(box.locator("[data-talk-no-voice]")).toBeVisible({ timeout: 10_000 }); // wait-ok: the page waits up to 1.5 s for voices
      }

      // And it listens again, on a new engine session for the next turn.
      await expect(box.locator("[data-talk-bar='listening']")).toBeVisible({ timeout: 30_000 }); // wait-ok: the reading ends
      const round = await watched(page);
      // 답하는 중 holds from the core taking the turn until the answer is read (or shown, with no voice): no 듣는 중 between.
      const order = voices.length > 0 ? /listening converting answering reading listening/ : /listening converting answering listening/;
      expect(round.phases.filter((one) => one !== "off").join(" ")).toMatch(order);
      expect(round.spoken).toEqual(voices.length > 0 ? ["Done"] : []);
      expect(round.starts).toBe(2);

      // esc ends the talk: the box comes back as it was, the reading and the engine's session end.
      await page.keyboard.press("Escape");
      await expect(box.locator("[data-talk-bar]")).toHaveCount(0);
      await expect(field).toBeVisible();
      await expect(field).toHaveText("");
      expect(await page.evaluate(() => speechSynthesis.speaking)).toBe(false);
      expect((await watched(page)).cancels).toBe(1);

      // The dictation chord pressed twice turns talk on again; esc ends it. Both presses go in one step of the page, so a
      // slow runner cannot stretch them past the pair's 450 ms.
      await field.click();
      await page.evaluate((mac) => {
        const target = document.activeElement ?? document.body;
        for (let press = 0; press < 2; press += 1) target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, code: "KeyS", key: "S", shiftKey: true, metaKey: mac, altKey: !mac }));
      }, process.platform === "darwin");
      await expect(box.locator("[data-talk-bar='listening']")).toBeVisible({ timeout: 30_000 }); // wait-ok: the microphone opened and the engine's session started
      await expect(box.locator("[data-voice-bar]")).toHaveCount(0);
      await page.keyboard.press("Escape");
      await expect(box.locator("[data-talk-bar]")).toHaveCount(0);
      log = JSON.stringify({ voices, ...(await watched(page)) });
    } finally {
      // What the round did, on every run: the job's log shows the spec ran its talk and which path it proved.
      if (log === "not run") log = JSON.stringify(await watched(page).catch((error: unknown) => `not read: ${String(error)}`));
      console.log(`voice-talk round: ${log}`);
      await test.info().attach("talk-round.json", { body: log, contentType: "application/json" });
      await app.close().catch(() => undefined);
    }
  } finally {
    stack.stop();
  }
});
