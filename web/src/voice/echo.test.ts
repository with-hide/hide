import { describe, expect, it } from "vitest";
import { isEcho } from "./echo";

// Cases modelled on what Whisper (tiny and the shipped model) writes when a laptop's microphone hears the system voice
// read an answer, and on what a person says over it or after it. `reading` is every sentence of the answer read.
const KOREAN = [
  "mission-166은 7단계 중 7단계 끝났고 설치까지 됐어요.",
  "mission-163은 #4135 CI 결과를 기다리는 중이에요.",
  "리뷰어는 두 명이 배정됐어요.",
  "윈도우 데스크톱 테스트는 내일 아침에 돌아요.",
  "남은 일은 문서 정리 하나예요.",
];
const ENGLISH = [
  "Three pull requests wait for review.",
  "Number 4130 is the oldest, opened two days ago.",
  "The release branch was cut this morning.",
  "Windows packaging passed on the second try.",
  "Nothing else blocks the merge queue.",
];
const READS = true;
const ENDED = false;

describe("talk mode's echo test", () => {
  it("drops the reading heard back, spelt as the engine spells it", () => {
    // An English name in Hangul and the spacing the engine chose.
    expect(isEcho("미션 166은 7단계 중 7단계 끝났고", KOREAN, READS)).toBe(true);
    // A phrase that runs across two sentences, punctuation gone.
    expect(isEcho("설치까지 됐어요 미션 163은 4135", KOREAN, READS)).toBe(true);
    expect(isEcho("three pull requests wait for review", ENGLISH, READS)).toBe(true);
    // A number written as words where the voice read digits leaves most of the phrase in place.
    expect(isEcho("Number forty one thirty is the oldest, opened two days ago", ENGLISH, READS)).toBe(true);
    // A short tail of a sentence, whole, while the voice reads.
    expect(isEcho("됐어요.", KOREAN, READS)).toBe(true);
  });

  it("drops the first sentence's echo written down while the fourth is read, as a processor without a GPU writes it late", () => {
    expect(isEcho("미션 166은 7단계 중 7단계 끝났고 설치까지 됐어요", KOREAN, READS)).toBe(true);
    expect(isEcho("three pull requests wait for review", ENGLISH, READS)).toBe(true);
  });

  it("drops five read sentences the engine joined into one phrase, in Korean and in English", () => {
    expect(isEcho(KOREAN.join(" ").replace(/[.#]/g, ""), KOREAN, READS)).toBe(true);
    expect(isEcho(ENGLISH.join(" ").replace(/[.,]/g, "").toLowerCase(), ENGLISH, READS)).toBe(true);
    // The last four, the first one's words lost under the person's breath.
    expect(isEcho(KOREAN.slice(1).join(" "), KOREAN, READS)).toBe(true);
  });

  it("drops a short phrase of the reading the engine spelt another way, and a mid-length one whose common words were left out", () => {
    expect(isEcho("세 개예요", ["3개예요."], READS)).toBe(true);
    expect(isEcho("3 pull requests wait for review", ENGLISH, READS)).toBe(true);
    expect(isEcho("it's the one to use for the first run", ["It is the one to use for the first run."], READS)).toBe(true);
  });

  it("keeps what the person says over the reading", () => {
    expect(isEcho("잠깐, 그거 말고 PR 목록 보여 줘", KOREAN, READS)).toBe(false);
    expect(isEcho("Stop, open the oldest one", ENGLISH, READS)).toBe(false);
    expect(isEcho("which one?", ENGLISH, READS)).toBe(false);
    // Questions made of the words every English sentence has.
    expect(isEcho("wait is it the right one", ENGLISH, READS)).toBe(false);
    expect(isEcho("what about the other branch", ENGLISH, READS)).toBe(false);
    expect(isEcho("no that is not what I asked for", ENGLISH, READS)).toBe(false);
    // Nothing but common words: the echo only when it stands whole in what is read, never by a share.
    expect(isEcho("what is it", ["It is what it is."], READS)).toBe(false);
    expect(isEcho("no", ["Yes, it is."], READS)).toBe(false);
  });

  it("drops the end of the answer the engine writes down after the voice stopped, a short answer whole included", () => {
    expect(isEcho("완료했어요", ["완료했어요."], ENDED)).toBe(true);
    expect(isEcho("네 알겠어요", ["네, 알겠어요."], ENDED)).toBe(true);
    expect(isEcho("Done.", ["Done"], ENDED)).toBe(true);
    expect(isEcho("열어 드릴까요", ["파일을 찾았어요.", "세 개예요.", "열어 드릴까요?"], ENDED)).toBe(true);
    expect(isEcho("I can open it for you", ["I found the file.", "I can open it for you."], ENDED)).toBe(true);
  });

  it("drops a short sentence that is not the answer's last when a processor without a GPU writes it down after the end", () => {
    expect(isEcho("네 맞아요", ["네, 맞아요.", "그 파일은 웹 폴더 아래 보이스 안에 있어요."], ENDED)).toBe(true);
    expect(isEcho("세 개예요", ["파일을 찾았어요.", "세 개예요.", "어느 걸 열어 드릴까요?"], ENDED)).toBe(true);
    expect(isEcho("Yes, it passed.", ["Yes, it passed.", "The run took twelve minutes and every lane was green."], ENDED)).toBe(true);
  });

  it("takes a short reply as the person's once the reading has ended unless it is the answer's end", () => {
    const choice = ["A안과 B안 중 어느 걸로 할까요?"];
    expect(isEcho("B안", choice, READS)).toBe(true);
    expect(isEcho("B안", choice, ENDED)).toBe(false);
    expect(isEcho("네", ["다 됐네요."], ENDED)).toBe(false);
    // A short question that reuses the answer's words, and a quoted choice.
    expect(isEcho("설치 됐어?", KOREAN, ENDED)).toBe(false);
    expect(isEcho("첫 번째 걸로", ["첫 번째 방법과 두 번째 방법 중 어느 걸로 할까요?"], ENDED)).toBe(false);
  });

  it("drops a phrase with no words in it, and keeps everything while nothing is read", () => {
    expect(isEcho("...", KOREAN, READS)).toBe(true);
    expect(isEcho("설치까지 됐어요", [], ENDED)).toBe(false);
  });
});
