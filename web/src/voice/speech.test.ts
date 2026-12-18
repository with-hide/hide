// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { configureSpeech, readAloud, READ_START_MS, speechLanguage, speechParts, stopReading, voicesReady, SPEECH_MAX_CHARS, VOICES_WAIT_MS, type SpeechHost } from "./speech";

const WORDS = { code: "코드 생략", table: "표 생략", rest: "나머지는 화면에서 봐 주세요" };

describe("what an answer reads as", () => {
  it("reads the plain words sentence by sentence and says a code block or a table as one word", () => {
    const answer = [
      "## 정리",
      "**세 개**예요. `#4130`, `#4135`, `#4141`.",
      "",
      "```ts",
      "const a = 1;",
      "```",
      "| PR | 상태 |",
      "|---|---|",
      "| #4130 | 리뷰 |",
      "- [자세히](https://github.com/with-hide/hide/pull/4130) 보기",
      "파일은 `web/src/voice/talk.ts`에 있어요. 로그는 /Users/me/projects/hide/agents/runs/log.txt 에 있어요!",
      "@session(h1:p2 리뷰어)가 보고 있어요.",
    ].join("\n");
    expect(speechParts(answer, WORDS)).toEqual([
      "정리",
      "세 개예요.",
      "#4130, #4135, #4141.",
      "코드 생략",
      "표 생략",
      "자세히 보기",
      "파일은 talk.ts에 있어요.",
      "로그는 log.txt 에 있어요!",
      "리뷰어가 보고 있어요.",
    ]);
  });

  it("says a path's file and leaves dates, fractions, capitals and two joined words as they are", () => {
    const said = speechParts([
      "web/src/voice/talk.ts 를 고쳤어요.",
      "날짜는 2026/12/19 이고 비율은 1/2/3 이에요.",
      "2026/12/19에 끝나요.",
      "TCP/IP/UDP 와 and/or 는 그대로예요.",
      "C:\\Users\\me\\hide\\a.txt 에 있어요.",
      "@project(/Users/me/hide hide) 프로젝트예요.",
      "- [x] 끝난 일",
      "<b>굵게</b> 쓴 말",
    ].join("\n"), WORDS);
    expect(said).toEqual([
      "talk.ts 를 고쳤어요.",
      "날짜는 2026/12/19 이고 비율은 1/2/3 이에요.",
      "2026/12/19에 끝나요.",
      "TCP/IP/UDP 와 and/or 는 그대로예요.",
      "a.txt 에 있어요.",
      "hide 프로젝트예요.",
      "끝난 일",
      "굵게 쓴 말",
    ]);
  });

  it("says a table without its outer pipes as a table", () => {
    expect(speechParts("앞 문장이에요.\nPR | 상태\n---|---\n4130 | 리뷰\n뒤 문장이에요.", WORDS)).toEqual(["앞 문장이에요.", "표 생략", "뒤 문장이에요."]);
  });

  it("says a bare link by its host and long inline code by nothing", () => {
    expect(speechParts("See https://www.example.com/a/b?c=1 and `a_very_long_identifier_name_here()`.", WORDS)).toEqual(["See example.com and ."]);
  });

  it("stops at its cap and says the rest is on the screen", () => {
    const long = Array.from({ length: 600 }, (_, index) => `문장 ${index}번이에요.`).join(" ");
    const parts = speechParts(long, WORDS);
    expect(parts.at(-1)).toBe(WORDS.rest);
    expect(parts.slice(0, -1).join("").length).toBeLessThanOrEqual(SPEECH_MAX_CHARS);
  });

  it("reads in the language of the answer's letters", () => {
    expect(speechLanguage("세 개예요. #4130, #4135")).toBe("ko-KR");
    expect(speechLanguage("Three pull requests wait.")).toBe("en-US");
    expect(speechLanguage("プルリクエストは3件です。")).toBe("ja-JP");
    expect(speechLanguage("有三个拉取请求。")).toBe("zh-CN");
  });
});

/** A system voice that speaks at once when told, or fails, as the test says. */
function standIn(voices: SpeechSynthesisVoice[]) {
  const spoken: string[] = [];
  const sent: SpeechSynthesisUtterance[] = [];
  let cancels = 0;
  let queue: SpeechSynthesisUtterance[] = [];
  const host: SpeechHost & { next: (error?: string) => void } = {
    speak: (one) => {
      queue.push(one);
      sent.push(one);
    },
    cancel: () => {
      cancels += 1;
      const gone = queue;
      queue = [];
      for (const one of gone) one.onerror?.({ error: "canceled" } as SpeechSynthesisErrorEvent);
    },
    getVoices: () => voices,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    // The voice reads the next utterance through, or fails on it.
    next: (error) => {
      const one = queue.shift();
      if (!one) return;
      one.onstart?.({} as SpeechSynthesisEvent);
      spoken.push(one.text);
      if (error) one.onerror?.({ error } as SpeechSynthesisErrorEvent);
      else one.onend?.({} as SpeechSynthesisEvent);
    },
  };
  return { host, spoken, sent, cancelled: () => cancels };
}

const utterance = (text: string) => ({ text, lang: "", voice: null }) as unknown as SpeechSynthesisUtterance;

describe("reading aloud", () => {
  afterEach(() => {
    stopReading();
    configureSpeech({ host: null });
  });

  it("reads each sentence in order with a voice of its own language and says it is done once", () => {
    const korean = { lang: "ko-KR", name: "Yuna" } as SpeechSynthesisVoice;
    const english = { lang: "en-US", name: "Samantha" } as SpeechSynthesisVoice;
    const { host, spoken, sent } = standIn([english, korean]);
    configureSpeech({ host, utterance });
    const ends: string[] = [];
    // A Korean answer that names files: each sentence is read in its own letters' language, not the answer's majority.
    readAloud(["하나 고쳤어요.", "web/src/voice/talk.ts desk-composer.tsx"], (end) => ends.push(end));
    host.next();
    expect(ends).toEqual([]);
    host.next();
    expect(spoken).toEqual(["하나 고쳤어요.", "web/src/voice/talk.ts desk-composer.tsx"]);
    expect(sent.map((one) => [one.lang, one.voice?.name])).toEqual([["ko-KR", "Yuna"], ["en-US", "Samantha"]]);
    expect(ends).toEqual(["done"]);
  });

  it("says once per language that the system has no voice of it", () => {
    const { host } = standIn([{ lang: "en-US", name: "Samantha" } as SpeechSynthesisVoice]);
    configureSpeech({ host, utterance });
    const missing: string[] = [];
    readAloud(["하나.", "둘.", "Three."], () => undefined, (language) => missing.push(language));
    expect(missing).toEqual(["ko-KR"]);
  });

  it("cancels nothing when this page reads nothing, so another window's reading goes on", () => {
    const { host, cancelled } = standIn([{ lang: "en-US", name: "Samantha" } as SpeechSynthesisVoice]);
    configureSpeech({ host, utterance });
    stopReading();
    expect(cancelled()).toBe(0);
    readAloud(["One."], () => undefined);
    stopReading();
    expect(cancelled()).toBe(1);
  });

  it("says nothing more once stopped, and a failed voice ends the reading as failed", () => {
    const { host } = standIn([{ lang: "en-US", name: "Samantha" } as SpeechSynthesisVoice]);
    configureSpeech({ host, utterance });
    const ends: string[] = [];
    readAloud(["One.", "Two."], (end) => ends.push(end));
    host.next();
    stopReading();
    expect(ends).toEqual([]);
    readAloud(["Three."], (end, why) => ends.push(`${end}:${why}`));
    host.next("audio-hardware");
    expect(ends).toEqual(["failed:audio-hardware"]);
  });

  it("reads nothing on a page without a voice (Linux without one)", async () => {
    configureSpeech({ host: null });
    expect(await voicesReady()).toBe(false);
    const { host } = standIn([]);
    configureSpeech({ host });
    vi.useFakeTimers();
    try {
      const ready = voicesReady();
      vi.advanceTimersByTime(VOICES_WAIT_MS);
      expect(await ready).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("a speech engine that never answers", () => {
  afterEach(() => {
    configureSpeech({ host: null });
  });

  it("ends a reading that has not started within its wait as failed, so talk does not stay in 읽는 중", () => {
    vi.useFakeTimers();
    try {
      const { host } = standIn([{ lang: "en-US", name: "Samantha" } as SpeechSynthesisVoice]);
      configureSpeech({ host, utterance });
      const ends: string[] = [];
      readAloud(["One."], (end, why) => ends.push(`${end}:${why}`));
      vi.advanceTimersByTime(READ_START_MS);
      expect(ends).toEqual(["failed:no start"]);
    } finally {
      vi.useRealTimers();
    }
  });
});
