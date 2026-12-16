import { describe, expect, it } from "vitest";
import { CHAPTER_WORDS } from "../practice/words";
import { catalogs, english } from "./catalogs";

// Operator, 2026-12-16: the feature is shown as Hide & Peek in every language; only the line beside the name is translated.
// Code, files and events keep "Ask with a hotkey".
const NAME = "Hide & Peek";
const OLD_WORDS = ["Ask with a hotkey", "Ask with {{chord}}", "단축키로 묻기", "快捷键提问", "ショートカットで質問"];
const NAMED_BY_ITS_OWN_STRING = ["settings.labs.askHotkey", "native.menu.askHotkey", "ask.source.hotkey"] as const;
const NAMING_LINES = ["native.ask.hotkeyTaken", "native.ask.failedTitle", "settings.labs.askHotkeyNote", "practice.bots.open.text"] as const;

describe("the name Hide & Peek", () => {
  for (const language of ["en", "ko", "ja", "zh-CN"] as const) {
    const catalog: Record<string, string> = { ...(language === "en" ? english : catalogs[language]), ...CHAPTER_WORDS[language] };
    it(`is the name itself in ${language} where a screen names the feature`, () => {
      for (const key of NAMED_BY_ITS_OWN_STRING) expect(catalog[key]).toBe(NAME);
      for (const key of ["native.ask.hotkeyTaken", "native.ask.failedTitle", "practice.bots.open.text"] as const) expect(catalog[key]).toContain(NAME);
    });

    it(`leaves no line of ${language} on an old name`, () => {
      const lines = Object.entries(catalog).filter(([, text]) => OLD_WORDS.some((word) => text.includes(word)));
      expect(lines).toEqual([]);
    });

    it(`keeps the chord in the lines that told it in ${language}`, () => {
      for (const key of ["native.ask.hotkeyTaken", "native.ask.failed", "native.ask.permission", "settings.labs.askHotkeyNote"] as const) expect(catalog[key]).toContain("{{chord}}");
      for (const key of NAMING_LINES) expect(catalog[key]).toBeTruthy();
    });
  }

  it("follows the particle of the name in Korean: 픽 takes 을 and 으로", () => {
    const ko: Record<string, string> = { ...catalogs.ko, ...CHAPTER_WORDS.ko };
    expect(ko["native.ask.failedTitle"]).toBe("Hide & Peek을 열지 못했어요");
    expect(ko["practice.bots.open.text"]).toContain("Hide & Peek으로 물은 말");
    expect(ko["native.ask.hotkeyTaken"]).toContain("Hide & Peek을 꺼 두었어요");
  });
});
