// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { useUiStore } from "../../ui";
import { TooltipProvider } from "../ui/tooltip";
import { DeskComposer } from "./desk-composer";

// docs/ui-behavior/voice-input.md: 🎤 and its chord listen in the box, the words show phrase by phrase, and the end puts
// them at the caret without sending; esc leaves the box as it was. The microphone is a fake the test feeds.
const mic = vi.hoisted(() => ({ frame: null as null | ((frame: Int16Array, level: number) => void) }));
vi.mock("../../voice/microphone", async (actual) => ({
  ...(await actual<typeof import("../../voice/microphone")>()),
  microphoneSupported: () => true,
  openMicrophone: async (onFrame: (frame: Int16Array, level: number) => void) => {
    mic.frame = onFrame;
    return { finish: async () => undefined, close: () => undefined };
  },
}));

import type { LiveSpeechBridge, LiveSpeechEvent } from "../../host";
import { configureLiveSpeech, configureVoice, receiveVoiceFrame, useVoiceStore } from "../../voice/dictation";

const sent: string[] = [];
let session = "";

async function mountBox(initial: string, caret: number, onSend = vi.fn()) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  function Box() {
    const [value, setValue] = useState(initial);
    return <DeskComposer value={value} label="box" placeholder="" voice="room" onChange={(next) => setValue(next)} onSend={onSend} />;
  }
  await act(async () => root.render(<TooltipProvider><Box /></TooltipProvider>));
  const field = container.querySelector<HTMLTextAreaElement>("textarea")!;
  await act(async () => {
    field.focus();
    field.setSelectionRange(caret, caret);
    field.dispatchEvent(new Event("select", { bubbles: true }));
  });
  const key = (target: HTMLElement, init: KeyboardEventInit) => act(async () => {
    target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
    await new Promise((done) => setTimeout(done, 0));
  });
  const frame = () => container.querySelector<HTMLElement>("[data-desk-composer-frame]")!;
  return { container, field, key, frame, onSend };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
  // jsdom lays nothing out: the words just filled are measured as no rects.
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  useUiStore.setState({ screen: { kind: "desk" }, escapeLayers: [], escapeStops: [], overlay: "none", pendingClose: null });
  sent.length = 0;
  configureVoice({
    events: {
      voiceModelRead: () => (sent.push("voice_model_read"), true),
      voiceModelWarm: () => (sent.push("voice_model_warm"), true),
      voiceModelDownload: () => (sent.push("voice_model_download"), true),
      voiceModelDownloadCancel: () => void sent.push("voice_model_download_cancel"),
      voiceStart: (id) => ((session = id), sent.push("voice_start"), true),
      voiceStop: () => void sent.push("voice_stop"),
      voiceCancel: () => void sent.push("voice_cancel"),
    },
    sendAudio: () => void sent.push("audio"),
  });
  receiveVoiceFrame({ type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } });
  onTestFinished(() => {
    configureLiveSpeech(undefined);
    configureVoice(null);
    vi.unstubAllGlobals();
  });
});

it("draws 🎤 in a box given a voice key, with its name and chord on hover, and none in a box without", async () => {
  const { container } = await mountBox("", 0);
  const button = container.querySelector<HTMLElement>("[data-voice-button]")!;
  expect(button.getAttribute("aria-label")).toBe("Dictate");
  const plain = document.createElement("div");
  document.body.append(plain);
  const root = createRoot(plain);
  await act(async () => root.render(<TooltipProvider><DeskComposer value="" label="other" placeholder="" onChange={() => undefined} onSend={() => undefined} /></TooltipProvider>));
  expect(plain.querySelector("[data-voice-button]")).toBeNull();
  await act(async () => root.unmount());
  plain.remove();
});

it("listens on ⇧⌘S, shows each phrase, and on ↵ puts the words at the caret, spaced from the words around them, never sending", async () => {
  const box = await mountBox("어제 머지된PR", 6, vi.fn());
  await box.key(box.field, { code: "KeyS", key: "S", metaKey: true, shiftKey: true });
  expect(sent).toEqual(["voice_model_warm", "voice_start"]);
  expect(box.field.closest(".hidden")).not.toBeNull();
  await act(async () => mic.frame!(Int16Array.of(1), 0.3));
  await act(async () => receiveVoiceFrame({ type: "voice_phrase", payload: { session, index: 0, text: "윈도우에서 확인 안 된" } }));
  expect(box.container.querySelector("[data-voice-words]")!.textContent).toBe("윈도우에서 확인 안 된");
  expect(box.container.querySelector("[data-voice-bar='listening']")).not.toBeNull();
  await box.key(box.frame(), { key: "Enter" });
  expect(sent).toEqual(["voice_model_warm", "voice_start", "audio", "voice_stop"]);
  expect(box.container.querySelector("[data-voice-bar='finishing']")!.textContent).toContain("Turning the last words into text");
  await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session, text: "윈도우에서 확인 안 된", capped: false } }));
  expect(box.field.value).toBe("어제 머지된 윈도우에서 확인 안 된 PR");
  expect(box.field.closest(".hidden")).toBeNull();
  expect(document.activeElement).toBe(box.field);
  expect(box.field.selectionStart).toBe("어제 머지된 윈도우에서 확인 안 된".length);
  expect(box.onSend).not.toHaveBeenCalled();
});

// keyboard.ts runs no chord while an input method composes, and the box's chord follows the same rule: the key is the
// input method's, so a Hangul syllable being composed is left whole, and the chord after the composition listens.
it("leaves ⇧⌘S to the input method while it composes a syllable, Safari's keyCode 229 too, and listens on the chord after", async () => {
  const box = await mountBox("한", 1);
  for (const composing of [{ isComposing: true }, { keyCode: 229 }]) {
    const press = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, code: "KeyS", key: "S", metaKey: true, shiftKey: true, ...composing });
    await act(async () => void box.field.dispatchEvent(press));
    expect(press.keyCode === 229 || press.isComposing, "the press reads as composing").toBe(true);
    expect(press.defaultPrevented, "the input method keeps the key").toBe(false);
  }
  expect(sent).toEqual(["voice_model_warm"]);
  expect(useVoiceStore.getState().session).toBeNull();
  expect(box.field.value).toBe("한");
  expect(box.field.closest(".hidden")).toBeNull();
  await box.key(box.field, { code: "KeyS", key: "S", metaKey: true, shiftKey: true });
  expect(sent).toEqual(["voice_model_warm", "voice_start"]);
});

it("cancels on esc and leaves the box as it was", async () => {
  const box = await mountBox("그대로", 3);
  await act(async () => box.container.querySelector<HTMLElement>("[data-voice-button]")!.click());
  await act(async () => new Promise((done) => setTimeout(done, 0)));
  expect(useVoiceStore.getState().session?.phase).toBe("listening");
  await box.key(box.frame(), { key: "Escape" });
  expect(sent).toEqual(["voice_model_warm", "voice_start", "voice_cancel"]);
  expect(useVoiceStore.getState().session).toBeNull();
  expect(box.field.value).toBe("그대로");
});

it("says how to get the model under the box on a press before it is there, and shows its download under 🎤", async () => {
  receiveVoiceFrame({ type: "voice_model", payload: { state: "missing", percent: null, reason: null, size_bytes: 574_041_195 } });
  const box = await mountBox("", 0);
  await act(async () => box.container.querySelector<HTMLElement>("[data-voice-button]")!.click());
  const line = box.container.querySelector<HTMLElement>("[data-voice-line='model']")!;
  expect(line.textContent).toBe("To dictate, download the speech model (about 550 MB) to this computer.Download");
  await act(async () => line.querySelector<HTMLElement>("[data-voice-download-press]")!.click());
  expect(sent).toEqual(["voice_model_warm", "voice_model_download"]);
  await act(async () => receiveVoiceFrame({ type: "voice_model", payload: { state: "downloading", percent: 42, reason: null, size_bytes: 574_041_195 } }));
  expect(box.container.querySelector("[data-voice-line='model']")!.textContent).toBe("Downloading the speech model 42%·Cancel");
  expect(box.container.querySelector("[data-voice-download]")!.getAttribute("aria-valuenow")).toBe("42");
  // The box stays usable while it downloads, and `취소` beside the percent stops the download.
  expect(box.field.closest(".hidden")).toBeNull();
  await act(async () => box.container.querySelector<HTMLElement>("[data-voice-download-cancel]")!.click());
  expect(sent).toEqual(["voice_model_warm", "voice_model_download", "voice_model_download_cancel"]);
  // A cancelled download is missing again: the first press's line comes back.
  await act(async () => receiveVoiceFrame({ type: "voice_model", payload: { state: "missing", percent: null, reason: null, size_bytes: 574_041_195 } }));
  expect(box.container.querySelector("[data-voice-line='model'] [data-voice-download-press]")).not.toBeNull();
});

it("says the dictation is getting ready under the box while the model loads for the first session", async () => {
  receiveVoiceFrame({ type: "voice_model", payload: { state: "loading", percent: null, reason: null, size_bytes: 574_041_195 } });
  const box = await mountBox("", 0);
  await act(async () => box.container.querySelector<HTMLElement>("[data-voice-button]")!.click());
  await act(async () => new Promise((done) => setTimeout(done, 0)));
  expect(box.container.querySelector("[data-voice-bar='listening']")).not.toBeNull();
  expect(box.container.querySelector("[data-voice-line='loading']")!.textContent).toBe("Getting dictation ready · only the first time");
  await act(async () => receiveVoiceFrame({ type: "voice_model", payload: { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 } }));
  expect(box.container.querySelector("[data-voice-line]")).toBeNull();
});

it("keeps the box's own warning over the model's download line, and the download line over a quiet hint", async () => {
  receiveVoiceFrame({ type: "voice_model", payload: { state: "downloading", percent: 10, reason: null, size_bytes: 574_041_195 } });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
  });
  const draw = (notice: string | null) => root.render(
    <TooltipProvider><DeskComposer value="" label="box" placeholder="" voice="room" notice={notice} hint="Pick an agent" onChange={() => undefined} onSend={() => undefined} /></TooltipProvider>,
  );
  await act(async () => draw(null));
  await act(async () => container.querySelector<HTMLElement>("[data-voice-button]")!.click());
  expect(container.querySelector("[data-voice-line='model']")).not.toBeNull();
  expect(container.querySelector("[data-desk-composer-hint]")).toBeNull();
  await act(async () => draw("Couldn't send: the bot is not running"));
  expect(container.querySelector("[data-desk-composer-notice]")!.textContent).toBe("Couldn't send: the bot is not running");
  expect(container.querySelector("[data-voice-line]")).toBeNull();
});

it("shows on-device live words in grey (subtle-foreground) in place of dots, turns them black on Whisper confirm, and fills Whisper's text", async () => {
  let emit: ((event: LiveSpeechEvent) => void) | null = null;
  const bridge: LiveSpeechBridge = {
    start: () => undefined,
    audio: () => undefined,
    confirm: () => undefined,
    reset: () => undefined,
    stop: () => undefined,
    onEvent: (listener) => {
      emit = listener;
      return () => { emit = null; };
    },
  };
  configureLiveSpeech(bridge, () => "ko-KR");
  const box = await mountBox("", 0);
  await box.key(box.field, { code: "KeyS", key: "S", metaKey: true, shiftKey: true });
  // Before any live word arrives, the breathing dots show.
  expect(box.container.querySelector("[data-voice-speaking]")).not.toBeNull();

  // Live partial arrives: grey text replaces dots.
  await act(async () => emit!({ kind: "partial", session, text: "어제 머지된", epoch: 0 }));
  expect(box.container.querySelector("[data-voice-speaking]")).toBeNull();
  const liveSpan = box.container.querySelector<HTMLElement>("[data-voice-live]")!;
  expect(liveSpan.textContent).toBe("어제 머지된");
  expect(liveSpan.className).toContain("text-subtle-foreground");

  // Whisper confirms phrase 0, then live continues phrase 1 in grey beside confirmed black text.
  await act(async () => receiveVoiceFrame({ type: "voice_phrase", payload: { session, index: 0, text: "어제 머지된 PR 중에", start_ms: 0, end_ms: 1200 } }));
  expect(box.container.querySelector("[data-voice-live]")).toBeNull();
  expect(box.container.querySelector("[data-voice-words]")!.textContent).toBe("어제 머지된 PR 중에");

  await act(async () => emit!({ kind: "partial", session, text: "윈도우에서 아직 확인 안 된", epoch: 1 }));
  const words = box.container.querySelector<HTMLElement>("[data-voice-words]")!;
  expect(words.textContent).toBe("어제 머지된 PR 중에 윈도우에서 아직 확인 안 된");
  expect(words.querySelector("[data-voice-live]")!.textContent).toBe("윈도우에서 아직 확인 안 된");

  // Enter fills with Whisper's final text only.
  await box.key(box.frame(), { key: "Enter" });
  await act(async () => receiveVoiceFrame({ type: "voice_final", payload: { session, text: "어제 머지된 PR 중에 윈도우에서 확인 안 된 거", capped: false } }));
  expect(box.field.value).toBe("어제 머지된 PR 중에 윈도우에서 확인 안 된 거");
});

it("prewarms macOS live speech and the engine when a voice-capable box takes focus, and not while unfocused or on boxes without voice", async () => {
  const prewarms: string[] = [];
  configureLiveSpeech({
    prewarm: (lang) => void prewarms.push(lang),
    start: () => undefined,
    audio: () => undefined,
    confirm: () => undefined,
    reset: () => undefined,
    stop: () => undefined,
    onEvent: () => () => undefined,
  }, () => "ko-KR");

  // A box without voice never triggers prewarm even when focused.
  const plainContainer = document.createElement("div");
  document.body.append(plainContainer);
  const plainRoot = createRoot(plainContainer);
  onTestFinished(async () => {
    await act(async () => plainRoot.unmount());
    plainContainer.remove();
  });
  await act(async () => plainRoot.render(<TooltipProvider><DeskComposer value="" label="plain" placeholder="" onChange={() => undefined} onSend={() => undefined} /></TooltipProvider>));
  await act(async () => plainContainer.querySelector<HTMLTextAreaElement>("[data-desk-composer-input]")!.focus());
  expect(prewarms).toEqual([]);
  expect(sent).toEqual([]);

  // Mounting a voice box unfocused does not prewarm; focusing it warms live speech once and asks the engine to warm.
  const voiceContainer = document.createElement("div");
  document.body.append(voiceContainer);
  const voiceRoot = createRoot(voiceContainer);
  onTestFinished(async () => {
    await act(async () => voiceRoot.unmount());
    voiceContainer.remove();
  });
  await act(async () => voiceRoot.render(<TooltipProvider><DeskComposer value="" label="voice" placeholder="" voice="room" onChange={() => undefined} onSend={() => undefined} /></TooltipProvider>));
  expect(prewarms).toEqual([]);
  expect(sent).toEqual([]);
  const field = voiceContainer.querySelector<HTMLTextAreaElement>("[data-desk-composer-input]")!;
  const mic = voiceContainer.querySelector<HTMLButtonElement>("[data-voice-button]")!;
  await act(async () => field.focus());
  expect(prewarms).toEqual(["ko-KR"]);
  expect(sent).toEqual(["voice_model_warm"]);
  // Moving focus between controls inside the same composer (including textarea <-> frame) does not re-send warm.
  await act(async () => mic.focus());
  expect(sent).toEqual(["voice_model_warm"]);
  // Leaving and re-entering the box sends another warm message so the engine restarts its idle clock or loads if unloaded.
  await act(async () => {
    mic.blur();
    field.focus();
  });
  expect(prewarms).toEqual(["ko-KR"]);
  expect(sent).toEqual(["voice_model_warm", "voice_model_warm"]);
});

it("shows one quiet muted line (not warning) when macOS speech recognition is denied while Whisper keeps listening", async () => {
  let emit: ((event: LiveSpeechEvent) => void) | null = null;
  configureLiveSpeech({
    start: () => undefined,
    audio: () => undefined,
    confirm: () => undefined,
    reset: () => undefined,
    stop: () => undefined,
    onEvent: (listener) => ((emit = listener), () => { emit = null; }),
  }, () => "ko-KR");
  const box = await mountBox("", 0);
  await box.key(box.field, { code: "KeyS", key: "S", metaKey: true, shiftKey: true });
  await act(async () => emit!({ kind: "unavailable", session, reason: "permission_denied" }));
  const line = box.container.querySelector<HTMLElement>("[data-voice-line='live_denied']")!;
  expect(line.className).toContain("text-muted-foreground");
  expect(line.className).not.toContain("text-warning");
  expect(box.container.querySelector("[data-voice-bar='listening']")).not.toBeNull();
});
