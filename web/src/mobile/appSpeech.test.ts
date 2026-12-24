// @vitest-environment jsdom
// The phone's own voice in the page's speech shape (docs/ui-behavior/voice-input.md, On the phone): talk's reading
// (`readAloud`) runs over it as over `speechSynthesis`, one sentence after another, each in its language, and a stop drops
// the rest. The stand-in plugin answers each `speak` when the test says the voice finished.
import { afterEach, expect, it } from "vitest";
import { configureSpeech, readAloud, stopReading, voicesReady, type ReadEnd } from "../voice/speech";
import { nativeVoice } from "./appSpeech";

type Speaking = { words: string; language: string; end: (how: "done" | "stopped" | "failed") => void };

function plugin(languages: string[] = ["ko-KR", "en-US"]) {
  const spoken: Speaking[] = [];
  let stops = 0;
  let asked = 0;
  const voice = {
    speak: (words: string, language: string) =>
      new Promise<"done" | "stopped">((resolve, reject) => {
        spoken.push({ words, language, end: (how) => (how === "failed" ? reject(new Error("failed")) : resolve(how)) });
      }),
    stopSpeaking: async () => {
      stops += 1;
      spoken.at(-1)?.end("stopped");
    },
    voices: async () => {
      asked += 1;
      return languages;
    },
  };
  return { voice, spoken, stops: () => stops, asked: () => asked };
}

const flush = () => new Promise((done) => setTimeout(done, 0));

afterEach(() => configureSpeech({ host: null }));

it("reads an answer's sentences one after another in their languages, and ends once the last is read", async () => {
  const { voice, spoken } = plugin();
  configureSpeech(nativeVoice(voice));
  expect(await voicesReady()).toBe(true);
  const ends: ReadEnd[] = [];
  readAloud(["세 개예요.", "Open PR 4130 first."], (end) => void ends.push(end));
  expect(spoken.map((one) => [one.words, one.language])).toEqual([["세 개예요.", "ko-KR"]]);
  spoken[0]!.end("done");
  await flush();
  expect(spoken.map((one) => one.language)).toEqual(["ko-KR", "en-US"]);
  expect(ends).toEqual([]);
  spoken[1]!.end("done");
  await flush();
  expect(ends).toEqual(["done"]);
});

it("stops the sentence being read and drops the rest when the person speaks, and says a voice that failed", async () => {
  const { voice, spoken, stops } = plugin();
  configureSpeech(nativeVoice(voice));
  await voicesReady();
  readAloud(["하나.", "둘.", "셋."], () => undefined);
  stopReading();
  await flush();
  expect(stops()).toBe(1);
  expect(spoken.map((one) => one.words)).toEqual(["하나."]);
  const ends: [ReadEnd, string | undefined][] = [];
  readAloud(["넷."], (end, why) => void ends.push([end, why]));
  spoken.at(-1)!.end("failed");
  await flush();
  expect(ends).toEqual([["failed", "synthesis-failed"]]);
});

it("asks the phone for its voices only once talk wants them, so a person who never talks binds no voice service", async () => {
  const { voice, asked } = plugin();
  configureSpeech(nativeVoice(voice));
  await flush();
  expect(asked()).toBe(0);
  expect(await voicesReady()).toBe(true);
  expect(await voicesReady()).toBe(true);
  expect(asked()).toBe(1);
});

it("has no voice to read with on a phone that lists none", async () => {
  const { voice } = plugin([]);
  configureSpeech(nativeVoice(voice));
  expect(await voicesReady()).toBe(false);
});
