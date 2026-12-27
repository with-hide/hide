// The phone app's own speech recognition and voice for dictation and talk mode (docs/ui-behavior/voice-input.md, On the
// phone): `HideSpeech` takes the engine's place in the voice controller (`onDevice.ts`) and the page's `speechSynthesis`
// place in talk's reading (`speech.ts`), which Android's web view does not have. Only an app that has the plugin
// (`appSpeechAvailable`); the hosted site and an older app draw no 🎤.

import { clientI18n } from "../i18n/translator";
import { installOwnVoice, recognitionLanguage, type Recognizer } from "../voice/onDevice";
import { configureSpeech, type SpeechHost, type UtteranceMaker } from "../voice/speech";
import { speech } from "./appBridge";
import { computerVoice } from "./computerVoice";
import { appPlatform, appSpeechAvailable } from "./appHost";

/** The phone's recognizer as the voice controller takes it. */
const recognizer = (system: Recognizer["system"]): Recognizer => ({
  system,
  both: (language) => speech.both(language),
  start: (session, language, talk, hears) => speech.start(session, language, talk, hears),
  stop: (session) => speech.stop(session),
  cancel: (session) => speech.cancel(session),
  listen: (callback) => speech.listen(callback),
});

/** An utterance the native voice reads: the page's `SpeechSynthesisUtterance` fields `readAloud` sets and listens to. */
type Utterance = { text: string; lang: string; voice: SpeechSynthesisVoice | null; onstart: (() => void) | null; onend: (() => void) | null; onerror: ((event: { error: string }) => void) | null };

/**
 * The phone's own voice in the shape of the page's `speechSynthesis` (`SpeechHost`), so talk reads an answer as it does on the
 * computer: its sentences one after another, each in its language; `cancel` stops the one being read and drops the rest.
 */
export function nativeVoice(voice: Pick<typeof speech, "speak" | "stopSpeaking" | "voices"> = speech): { host: SpeechHost; utterance: UtteranceMaker } {
  let voices: SpeechSynthesisVoice[] = [];
  const listeners = new Set<() => void>();
  let queue: Utterance[] = [];
  let reading: Utterance | null = null;
  // Asked once talk first wants them (`voicesReady`), so a person who never talks binds no voice service.
  let asked = false;
  const ask = () => {
    if (asked) return;
    asked = true;
    void voice.voices().then(
      (languages) => {
        voices = languages.map((lang) => ({ lang, name: lang, voiceURI: lang, default: false, localService: true }) as SpeechSynthesisVoice);
        listeners.forEach((listener) => listener());
      },
      () => listeners.forEach((listener) => listener()),
    );
  };
  const next = () => {
    const said = queue.shift() ?? null;
    reading = said;
    if (!said) return;
    said.onstart?.();
    voice.speak(said.text, said.lang).then(
      (end) => {
        if (reading !== said) return;
        if (end === "stopped") said.onerror?.({ error: "interrupted" });
        else said.onend?.();
        next();
      },
      () => {
        if (reading !== said) return;
        said.onerror?.({ error: "synthesis-failed" });
        next();
      },
    );
  };
  const host: SpeechHost = {
    speak(utterance) {
      queue.push(utterance as unknown as Utterance);
      if (!reading) next();
    },
    cancel() {
      queue = [];
      const was = reading;
      reading = null;
      if (was) void voice.stopSpeaking().catch(() => undefined);
    },
    getVoices: () => {
      ask();
      return voices;
    },
    addEventListener: (_type, listener) => void listeners.add(listener),
    removeEventListener: (_type, listener) => void listeners.delete(listener),
  };
  const utterance: UtteranceMaker = (text) => ({ text, lang: "", voice: null, onstart: null, onend: null, onerror: null }) as unknown as SpeechSynthesisUtterance;
  return { host, utterance };
}

/** Puts the app's recognizer and voice in place, once at start, in an app that has them. */
export function followAppSpeech(): void {
  const system = appPlatform();
  if (!system || !appSpeechAvailable()) return;
  installOwnVoice(recognizer(system), () => recognitionLanguage(clientI18n.language, navigator.languages ?? [navigator.language]), computerVoice);
  configureSpeech(nativeVoice());
}
