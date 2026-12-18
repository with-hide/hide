// Dictation in the bot room's box (docs/ui-behavior/voice-input.md, mission-167): a recording stands in for the
// microphone through Chromium's fake device, and the candidate's daemon transcribes it with a small Whisper model given
// by `HIDE_TEST_VOICE_MODEL`, so one dictation runs end to end on this machine with no model download of 550 MB.
// 🎤 listens and shows the words as they are heard, ↵ puts them in the box without sending, and the chord with esc
// leaves the box as it was.

import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { expect } from "@playwright/test";
import { chord } from "../../web/e2e/chords";
import { enterWorkspace } from "../../web/e2e/wire";
import { launchShell, startStack, test } from "./fixture";

/** whisper.cpp's multilingual tiny model, 5-bit, at the revision the engine pins its own model at (`hide-voice/src/model.rs`). */
const MODEL = {
  url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin",
  size: 32_152_673,
  sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
};

/** What makes a HOME a fixture's to the daemon (`hide_kit::layout::FIXTURE_HOME_MARKER`). */
const FIXTURE_HOME_MARKER = ".hide-e2e-device-home";

/** "Please check the settings page." spoken once, then two seconds of quiet, which the fake device plays in a loop. */
const RECORDING = path.join(__dirname, "voice-english.wav");

/**
 * The model, checked by its digest before every use. CI fetches it in the lane's preparation, cached by its digest
 * (`HIDE_E2E_VOICE_MODELS`, .github/workflows/desktop-e2e.yml), and a fetch that failed there leaves it out: the test
 * then says so and skips rather than fail on a download. A run on a workstation fetches it once into the temporary folder.
 */
async function testModel(): Promise<string | null> {
  const name = path.basename(new URL(MODEL.url).pathname);
  const whole = (file: string) => {
    if (!fs.existsSync(file)) return false;
    const bytes = fs.readFileSync(file);
    return bytes.length === MODEL.size && createHash("sha256").update(bytes).digest("hex") === MODEL.sha256;
  };
  const prepared = process.env.HIDE_E2E_VOICE_MODELS;
  if (prepared) {
    const file = path.join(prepared, name);
    if (whole(file)) return file;
    if (fs.existsSync(file)) throw new Error(`${file} is not the pinned test model`);
    return null;
  }
  const dir = path.join(os.tmpdir(), "hide-e2e-models");
  const file = path.join(dir, name);
  if (whole(file)) return file;
  const response = await fetch(MODEL.url, { signal: AbortSignal.timeout(120_000) });
  if (!response.ok) throw new Error(`the test model answered ${response.status}`);
  fs.mkdirSync(dir, { recursive: true });
  const part = `${file}.${process.pid}.part`;
  fs.writeFileSync(part, Buffer.from(await response.arrayBuffer()));
  if (!whole(part)) throw new Error("the test model is not the pinned file");
  fs.renameSync(part, file);
  return file;
}

test("dictates into the bot room's box: words as they are heard, then in the box at ↵, never sent; the chord and esc leave it as it was", { tag: "@platform" }, async () => {
  test.setTimeout(240_000);
  const model = await testModel();
  test.skip(model === null, "the lane could not fetch the speech model (its preparation step says why)");
  if (model === null) return;
  const stack = await startStack("voice-input", {
    agents: false,
    // The daemon reads the test model only under a fixture HOME: one in the temporary folder that carries the marker.
    prepare: (_fixture, run) => {
      fs.writeFileSync(path.join(run.env.HOME!, FIXTURE_HOME_MARKER), "");
      run.env.HIDE_TEST_VOICE_MODEL = model!;
    },
  });
  try {
    const { app, page } = await launchShell(stack.run.env, {
      switches: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", `--use-file-for-fake-audio-capture=${RECORDING}`],
    });
    try {
      await enterWorkspace(page, "fixture");
      await page.locator('[data-sidebar-bot="hide"]').click();
      // The box by its words, which it keeps (hidden) while it listens; 🎤 gives way to the listening row then.
      const box = page.locator("[data-desk-composer]").filter({ has: page.locator("[data-desk-composer-input]") }).first();
      const field = box.locator("[data-desk-composer-input]");
      const mic = box.locator("[data-voice-button]");
      await expect(mic).toBeVisible();

      // Hovering 🎤 names it with its chord.
      await mic.hover();
      await expect(page.getByRole("tooltip")).toContainText(process.platform === "darwin" ? "⇧⌘S" : "Alt+Shift+S");

      // 🎤 listens; the words show as the engine hears each phrase.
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
    } finally {
      await app.close().catch(() => undefined);
    }
  } finally {
    stack.stop();
  }
});
