// Dictation in the bot room's box (docs/ui-behavior/voice-input.md, mission-167): a recording stands in for the
// microphone through Chromium's fake device, and the candidate's daemon transcribes it with a small Whisper model given
// by `HIDE_TEST_VOICE_MODEL`, so one dictation runs end to end on this machine with no model download of 550 MB.
// 🎤 listens and shows the words as they are heard, ↵ puts them in the box without sending, and the chord with esc
// leaves the box as it was.

import { expect } from "@playwright/test";
import { chord } from "../../web/e2e/chords";
import { enterWorkspace } from "../../web/e2e/wire";
import { hostLog, launchShell, startStack, test } from "./fixture";
import { fakeMicrophone, RECORDING, testModel, useTestModel } from "./voice-fixture";

/**
 * What the page sends the engine, measured as it leaves: the audio frames' count and samples, their peak and RMS, the
 * share of silent frames, how much the loudness of the sounding frames varies (speech does, a tone holds), and their
 * zero crossings per sample (a 1 kHz tone at 16 kHz crosses about 0.125 times a sample, speech less and unevenly). Read
 * once the test ends, so a box that heard nothing says whether no sound, a tone or speech reached the engine.
 */
function measureSentAudio(): void {
  type Stats = { frames: number; samples: number; peak: number; squares: number; silent: number; voiced: number[]; crossings: number[] };
  const stats: Stats = { frames: 0, samples: 0, peak: 0, squares: 0, silent: 0, voiced: [], crossings: [] };
  (window as unknown as { hideE2eSentAudio: Stats }).hideE2eSentAudio = stats;
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (data) {
    if (data instanceof Uint8Array && data.byteLength > 4) {
      const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
      const length = view.getUint32(0, false);
      if (length < 200 && new TextDecoder().decode(data.subarray(4, 4 + length)).includes("voice_audio")) {
        const count = (data.byteLength - 4 - length) / 2;
        let squares = 0;
        let crossings = 0;
        let last = 0;
        for (let index = 0; index < count; index += 1) {
          const sample = view.getInt16(4 + length + index * 2, true) / 32768;
          squares += sample * sample;
          stats.peak = Math.max(stats.peak, Math.abs(sample));
          if (index > 0 && (sample >= 0) !== (last >= 0)) crossings += 1;
          last = sample;
        }
        const rms = Math.sqrt(squares / Math.max(1, count));
        stats.frames += 1;
        stats.samples += count;
        stats.squares += squares;
        if (rms < 0.005) stats.silent += 1;
        else if (stats.voiced.length < 400) {
          stats.voiced.push(Number(rms.toFixed(4)));
          stats.crossings.push(Number((crossings / Math.max(1, count)).toFixed(4)));
        }
      }
    }
    return send.call(this, data);
  };
}

/** The measured audio as one line for the job's log. */
async function sentAudio(page: import("@playwright/test").Page): Promise<string> {
  return page
    .evaluate(() => {
      const stats = (window as unknown as { hideE2eSentAudio?: { frames: number; samples: number; peak: number; squares: number; silent: number; voiced: number[]; crossings: number[] } }).hideE2eSentAudio;
      if (!stats) return "no audio measured";
      const mean = (values: number[]) => values.reduce((sum, value) => sum + value, 0) / Math.max(1, values.length);
      const level = mean(stats.voiced);
      const spread = Math.sqrt(mean(stats.voiced.map((value) => (value - level) ** 2))) / Math.max(level, 1e-9);
      return JSON.stringify({
        frames: stats.frames,
        seconds: Number((stats.samples / 16000).toFixed(1)),
        peak: Number(stats.peak.toFixed(3)),
        rms: Number(Math.sqrt(stats.squares / Math.max(1, stats.samples)).toFixed(4)),
        silentFrames: stats.silent,
        voicedFrames: stats.voiced.length,
        voicedLevelSpread: Number(spread.toFixed(2)),
        voicedCrossingsPerSample: Number(mean(stats.crossings).toFixed(4)),
      });
    })
    .catch((error: unknown) => `not read: ${String(error)}`);
}

test("dictates into the bot room's box: words as they are heard, then in the box at ↵, never sent; the chord and esc leave it as it was", { tag: "@platform" }, async () => {
  test.setTimeout(240_000);
  const model = await testModel();
  test.skip(model === null, "the lane could not fetch the speech model (its preparation step says why)");
  if (model === null) return;
  const stack = await startStack("voice-input", {
    agents: false,
    prepare: (_fixture, run) => useTestModel(run.env, model!),
  });
  try {
    const { app, page } = await launchShell(stack.run.env, { switches: fakeMicrophone(RECORDING) });
    try {
      await enterWorkspace(page, "fixture");
      await page.locator('[data-sidebar-bot="hide"]').click();
      // On macOS the desktop bridge exposes the on-device live-speech helper; Windows and Linux carry none.
      const hasLiveBridge = await page.evaluate(() => Boolean((window as { hideHost?: { liveSpeech?: unknown } }).hideHost?.liveSpeech));
      expect(hasLiveBridge).toBe(process.platform === "darwin");
      // The box by its words, which it keeps (hidden) while it listens; 🎤 gives way to the listening row then.
      const box = page.locator("[data-desk-composer]").filter({ has: page.locator("[data-desk-composer-input]") }).first();
      const field = box.locator("[data-desk-composer-input]");
      const mic = box.locator("[data-voice-button]");
      await expect(mic).toBeVisible();

      // Hovering 🎤 names it with its chord.
      await mic.hover();
      await expect(page.getByRole("tooltip")).toContainText(process.platform === "darwin" ? "⇧⌘S" : "Alt+Shift+S");

      // 🎤 listens; the words show as the engine hears each phrase.
      await page.evaluate(measureSentAudio);
      await mic.click();
      await expect(box.locator("[data-voice-bar='listening']")).toBeVisible({ timeout: 30_000 }); // wait-ok: the microphone opened and the engine's session started
      await expect(box.locator("[data-voice-words]")).toHaveText(/settings/i, { timeout: 60_000 }); // wait-ok: the engine loaded the model and transcribed the first phrase

      // ↵ ends it: the last phrase turns into text and the box holds the words, unsent.
      await page.keyboard.press("Enter");
      await expect(box.locator("[data-voice-bar]")).toHaveCount(0, { timeout: 30_000 }); // wait-ok: the engine's final for the last phrase
      await expect(field).toHaveText(/settings/i);
      await expect(page.locator("[data-desk-item='user']")).toHaveCount(0);
      const filled = await field.textContent();

      // The chord in the box listens again; esc ends it and nothing changes.
      await field.click();
      await page.keyboard.press(chord("voice_input", "electron"));
      await expect(box.locator("[data-voice-bar='listening']")).toBeVisible({ timeout: 30_000 }); // wait-ok: the microphone opened and the engine's session started
      await page.keyboard.press("Escape");
      await expect(box.locator("[data-voice-bar]")).toHaveCount(0);
      await expect(field).toHaveText(filled ?? "");

      // Log whichever live-speech path this runner proved: on macOS either live words (`ready`) or Whisper-only fallback
      // (`permission_not_determined`, `permission_denied`, `no_on_device_model`), never a missing helper binary.
      const liveEvents = hostLog(stack.run.env).filter((entry) => entry.event.startsWith("live_speech."));
      const summary = process.platform === "darwin"
        ? liveEvents.find((entry) => entry.event === "live_speech.ready")
          ? { platform: process.platform, path: "live_words", events: liveEvents }
          : { platform: process.platform, path: `fallback:${String(liveEvents.find((entry) => entry.event === "live_speech.unavailable")?.reason ?? "unknown")}`, events: liveEvents }
        : { platform: process.platform, path: "non-macos-whisper-only", events: liveEvents };
      console.log(`voice-input live-speech path: ${JSON.stringify(summary)}`);
      await test.info().attach("live-speech-path.json", { body: JSON.stringify(summary), contentType: "application/json" });
      if (process.platform === "darwin") {
        expect(liveEvents.some((entry) => entry.event === "live_speech.ready" || entry.event === "live_speech.unavailable")).toBe(true);
        expect(liveEvents.some((entry) => entry.reason === "helper_missing")).toBe(false);
      }
    } finally {
      // What reached the engine, on every run: the log tells a box that heard nothing apart from one sent no speech.
      const heard = await sentAudio(page);
      console.log(`voice-input sent audio: ${heard}`);
      await test.info().attach("sent-audio.json", { body: heard, contentType: "application/json" });
      await app.close().catch(() => undefined);
    }
  } finally {
    stack.stop();
  }
});
