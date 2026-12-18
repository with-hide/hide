import { describe, expect, it } from "vitest";
import { isEcho } from "./echo";

// Cases modelled on what Whisper (tiny and the shipped model) writes when a laptop's microphone hears the system voice
// read an answer, and on what a person says over it. The sentences read are the two the reading stood at.
const KOREAN = ["mission-166은 7단계 중 7단계 끝났고 설치까지 됐어요.", "mission-163은 #4135 CI 결과를 기다리는 중이에요."];
const ENGLISH = ["Three pull requests wait for review.", "Number 4130 is the oldest, opened two days ago."];

describe("talk mode's echo test", () => {
  it("drops the reading heard back, spelt as the engine spells it", () => {
    // An English name in Hangul and the spacing the engine chose.
    expect(isEcho("미션 166은 7단계 중 7단계 끝났고", KOREAN)).toBe(true);
    // A phrase that runs across the two sentences, punctuation gone.
    expect(isEcho("설치까지 됐어요 미션 163은 4135", KOREAN)).toBe(true);
    expect(isEcho("CI 결과를 기다리는 중이에요", KOREAN)).toBe(true);
    expect(isEcho("three pull requests wait for review", ENGLISH)).toBe(true);
    // A number written as words where the voice read digits leaves most of the phrase in place.
    expect(isEcho("Number forty one thirty is the oldest, opened two days ago", ENGLISH)).toBe(true);
    // A short tail of the sentence, whole.
    expect(isEcho("됐어요.", KOREAN)).toBe(true);
  });

  it("keeps what the person says over the reading", () => {
    expect(isEcho("잠깐, 그거 말고 PR 목록 보여 줘", KOREAN)).toBe(false);
    expect(isEcho("Stop, open the oldest one", ENGLISH)).toBe(false);
    // A short question that reuses the answer's words is the person's.
    expect(isEcho("설치 됐어?", KOREAN)).toBe(false);
    expect(isEcho("which one?", ENGLISH)).toBe(false);
  });

  it("drops a phrase with no words in it, and keeps everything while nothing is read", () => {
    expect(isEcho("...", KOREAN)).toBe(true);
    expect(isEcho("설치까지 됐어요", [])).toBe(false);
  });
});
