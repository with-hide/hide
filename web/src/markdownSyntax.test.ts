import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { languageLoader } from "./editor/languages";
import { markdownPlainText } from "./markdownPlain";
import { markdownSyntax } from "./markdownSyntax";

/** The words each strong and each plain emphasis of `text` covers, marks left out, in reading order. */
function emphasized(text: string): { strong: string[]; em: string[] } {
  const found = { strong: [] as string[], em: [] as string[] };
  markdownSyntax.parse(text).iterate({
    enter: (node) => {
      if (node.name !== "StrongEmphasis" && node.name !== "Emphasis") return;
      const marks = node.name === "StrongEmphasis" ? 2 : 1;
      (node.name === "StrongEmphasis" ? found.strong : found.em).push(text.slice(node.from + marks, node.to - marks));
    },
  });
  return found;
}

describe("emphasis beside Chinese, Japanese and Korean words", () => {
  // The operator's report (2026-12-08): a closing `**` after `)` and before a Korean particle stayed as stars.
  it.each([
    ["**원칙 지도(18번)**도 맞췄습니다", "원칙 지도(18번)"],
    ["**굵게**는 이렇게", "굵게"],
    ["「**인용**」처럼", "인용"],
    ["이것은**「강조」**입니다", "「강조」"],
    ["**このテキスト。**この文", "このテキスト。"],
    ["**中文（括号）**和", "中文（括号）"],
  ])("draws %s with its words in bold", (text, words) => {
    expect(emphasized(text).strong).toEqual([words]);
  });

  // Expected answers are what the amendment's reference reader (`micromark-extension-cjk-friendly` 2.0.2) draws.
  it("draws a single star beside Korean as emphasis, and keeps an underscore's run inside words as text", () => {
    expect(emphasized("*기울임(예)*은 그대로").em).toEqual(["기울임(예)"]);
    expect(emphasized("_기울임(예)_은 그대로").em).toEqual([]);
  });

  it("reads Latin text as CommonMark does", () => {
    expect(emphasized("**bold**text").strong).toEqual(["bold"]);
    expect(emphasized("**bold (x)**text").strong).toEqual([]);
    expect(emphasized("snake_case_name").em).toEqual([]);
    expect(emphasized("***both***")).toEqual({ strong: ["both"], em: ["**both**"] });
    expect(emphasized("2 * 3 * 4").em).toEqual([]);
  });
});

describe("the one grammar", () => {
  const text = "**원칙 지도(18번)**도 맞췄습니다";

  it("is what the editor's Markdown view reads (Desk's answers, a file document, an issue's body)", async () => {
    const state = EditorState.create({ doc: text, extensions: await languageLoader("markdown", "a.md")!() });
    const names: string[] = [];
    ensureSyntaxTree(state, state.doc.length, 5000)!.iterate({ enter: (node) => void names.push(node.name) });
    expect(names).toContain("StrongEmphasis");
  });

  it("is what the plain-words preview reads", () => {
    expect(markdownPlainText(text)).toBe("원칙 지도(18번)도 맞췄습니다");
  });
});
