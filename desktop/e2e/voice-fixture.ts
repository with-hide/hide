// The voice specs' shared fixture (docs/ui-behavior/voice-input.md): a small Whisper model the candidate's daemon
// transcribes with (`HIDE_TEST_VOICE_MODEL`), so no 550 MB download, and a recording that stands in for the microphone
// through Chromium's fake device.

import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

/** whisper.cpp's multilingual tiny model, 5-bit, at the revision the engine pins its own model at (`hide-voice/src/model.rs`). */
const MODEL = {
  url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin",
  size: 32_152_673,
  sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
};

/** What makes a HOME a fixture's to the daemon (`hide_kit::layout::FIXTURE_HOME_MARKER`). */
const FIXTURE_HOME_MARKER = ".hide-e2e-device-home";

/** "Please check the settings page." spoken once, then two seconds of quiet, which the fake device plays in a loop. */
export const RECORDING = path.join(__dirname, "voice-english.wav");

/**
 * The model, checked by its digest before every use. CI fetches it in the lane's preparation, cached by its digest
 * (`HIDE_E2E_VOICE_MODELS`, .github/workflows/desktop-e2e.yml), and a fetch that failed there leaves it out: the test
 * then says so and skips rather than fail on a download. A run on a workstation fetches it once into the temporary folder.
 */
export async function testModel(): Promise<string | null> {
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

/** The daemon of the HOME `env` names reads `model` as its speech model: it does so only under a fixture HOME, one in the temporary folder that carries the marker. */
export function useTestModel(env: Record<string, string | undefined>, model: string): void {
  fs.writeFileSync(path.join(env.HOME!, FIXTURE_HOME_MARKER), "");
  env.HIDE_TEST_VOICE_MODEL = model;
}

/** The app's switches that make `recording` its microphone, played in a loop, with no consent asked. */
export function fakeMicrophone(recording: string): string[] {
  return [
    "--use-fake-ui-for-media-stream",
    "--use-fake-device-for-media-stream",
    `--use-file-for-fake-audio-capture=${recording}`,
    // On macOS the audio service's sandbox may not read the recording, and the fake device then plays silence (peak
    // 0 in PR #4142's macOS run, and in Electron 44 on a Mac): the test's app runs that service unsandboxed. A real
    // microphone needs no file, so the app itself keeps the sandbox.
    ...(process.platform === "darwin" ? ["--disable-features=AudioServiceSandbox"] : []),
  ];
}

/**
 * `recording` followed by `seconds` of quiet, written to the temporary folder: the fake device loops its file, so a
 * spec that must hear the words once in a round gives the loop that long before it speaks again. 16-bit PCM WAV only.
 */
export function quietAfter(recording: string, seconds: number): string {
  const wav = fs.readFileSync(recording);
  const data = wav.indexOf("data", 12, "ascii");
  if (wav.toString("ascii", 0, 4) !== "RIFF" || data < 0) throw new Error(`${recording} is not a PCM WAV file`);
  const rate = wav.readUInt32LE(24);
  const frame = wav.readUInt16LE(32);
  const quiet = Buffer.alloc(Math.round(rate * seconds) * frame);
  const body = wav.subarray(data + 8, data + 8 + wav.readUInt32LE(data + 4));
  const head = Buffer.from(wav.subarray(0, data + 8));
  head.writeUInt32LE(body.length + quiet.length, data + 4);
  head.writeUInt32LE(head.length - 8 + body.length + quiet.length, 4);
  const file = path.join(os.tmpdir(), `hide-e2e-${path.basename(recording, ".wav")}-quiet-${seconds}s-${process.pid}.wav`);
  fs.writeFileSync(file, Buffer.concat([head, body, quiet]));
  return file;
}
