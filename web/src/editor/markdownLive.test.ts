import { GFM, parser } from "@lezer/markdown";
import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { markdownLivePlan, MARKDOWN_LIVE_BYTE_LIMIT, type LiveRange } from "./markdownLive";

const markdown = parser.configure([GFM]);

/** The plan's ranges but the room between blocks, which `gaps` reads on its own. */
function plan(source: string, selection = 0): LiveRange[] {
  return everything(source, selection).filter((range) => range.kind !== "gap");
}

function everything(source: string, selection = 0): LiveRange[] {
  const doc = Text.of(source.split("\n"));
  const tree = markdown.parse(source);
  return markdownLivePlan(tree, doc, { from: selection, to: selection });
}

/** Each blank line's number and the room it stands for. */
function gaps(source: string): [number, string | undefined][] {
  const doc = Text.of(source.split("\n"));
  return everything(source).filter((range) => range.kind === "gap").map((range) => [doc.lineAt(range.from).number, range.gap]);
}

/** The ranges as `kind:slice` strings, which is what a reader can check. */
function shown(source: string, selection = 0): string[] {
  const doc = Text.of(source.split("\n"));
  return plan(source, selection).map((range) => `${range.kind}:${doc.sliceString(range.from, range.to)}`);
}

// The caret sits on the first line in every case that wants markup hidden, so
// the block under test is elsewhere and its own line is not the touched one.
const AWAY = "intro\n\n";

describe("markdown live plan", () => {
  it("styles a heading line and hides its hashes", () => {
    expect(shown(`${AWAY}# Title`)).toEqual(["hide:# ", "heading:# Title"]);
  });

  it("reveals the heading's own markup while the caret is on its line", () => {
    expect(shown("# Title", 3)).toEqual(["heading:# Title"]);
  });

  it("draws each item's lead as one mark, a bullet in place of the list marker, so its wrapped lines hang under its words", () => {
    expect(shown(`${AWAY}- one\n- two`)).toEqual(["listItem:- ", "listItem:- "]);
    expect(plan(`${AWAY}- one`).find((range) => range.kind === "listItem")).toMatchObject({ source: "•", shown: false });
  });

  it("keeps the lead of the item under the caret as text, in the same mark's box", () => {
    expect(plan("- one", 3).find((range) => range.kind === "listItem")).toMatchObject({ from: 0, to: 2, shown: true });
  });

  it("leaves an ordered list's number alone in the editor, and marks its lead with the number it draws", () => {
    expect(shown(`${AWAY}1. one`)).toEqual(["listItem:1. "]);
    expect(plan(`${AWAY}1. one`).find((range) => range.kind === "listItem")?.source).toBe("1.");
  });

  it("gives a nested item's lead its indent and its depth, and an item after a quote's mark none", () => {
    const leads = plan(`${AWAY}- top\n  - inner\n\n> - quoted`).filter((range) => range.kind === "listItem");
    expect(leads.map((range) => [range.depth, range.source, range.to - range.from])).toEqual([[0, "•", 2], [1, "◦", 4]]);
  });

  it("draws a checkbox for a task item in either state, in place of the item's mark", () => {
    const ranges = plan(`${AWAY}- [ ] open\n- [x] done`);
    expect(ranges.filter((range) => range.kind === "checkbox").map((range) => range.checked)).toEqual([false, true]);
    expect(ranges.filter((range) => range.kind === "listItem").map((range) => [range.source, range.checked])).toEqual([["", false], ["", true]]);
  });

  it("marks a nested list's items a circle and then a square, as a page does", () => {
    const leads = plan(`${AWAY}- a\n  - b\n    - c\n      - d`).filter((range) => range.kind === "listItem");
    expect(leads.map((range) => range.source)).toEqual(["•", "◦", "▪", "▪"]);
  });

  it("draws a top-level `---` as a rule, and leaves it as written under the caret and inside a quote", () => {
    expect(shown(`${AWAY}above\n\n---\n\nbelow`)).toEqual(["rule:---"]);
    expect(shown("---\n\nbelow", 1)).toEqual([]);
    expect(shown(`${AWAY}> ---`).filter((range) => range.startsWith("rule:"))).toEqual([]);
  });

  it("hides emphasis, code and link markup while the caret is elsewhere", () => {
    expect(shown(`${AWAY}a **bold** b`)).toEqual(["hide:**", "hide:**"]);
    expect(shown(`${AWAY}a \`code\` b`)).toEqual(["hide:`", "codeInline:code", "hide:`"]);
    expect(shown(`${AWAY}see [text](https://example.com) now`)).toEqual([
      "hide:[",
      "link:text",
      "hide:]",
      "hide:(",
      "hide:https://example.com",
      "hide:)",
    ]);
  });

  it("draws a bare address and an autolink as links, and keeps the words of a link whose words are its address", () => {
    const address = "https://mail.naver.com/v2/read/0/108577";
    expect(shown(`${AWAY}see ${address} now`)).toEqual([`link:${address}`]);
    expect(shown(`${AWAY}see <${address}> now`)).toEqual(["autolinkMark:<", `link:${address}`, "autolinkMark:>"]);
    expect(shown(`${AWAY}see [${address}](${address}) now`)).toEqual(["hide:[", `link:${address}`, "hide:]", "hide:(", `hide:${address}`, "hide:)"]);
  });

  it("leaves words in brackets as written unless they have an address or a definition", () => {
    // omp's `/context` bars (letter-48464): no link, the brackets stay.
    expect(shown(`${AWAY}System  [░░░░] 0%`)).toEqual(["plain:[░░░░]"]);
    expect(shown(`${AWAY}see [Docs] and [b][ref]\n\n[docs]: https://example.com\n[REF]: https://example.org`)).toEqual([
      "hide:[",
      "link:Docs",
      "hide:]",
      "hide:[",
      "link:b",
      "hide:]",
    ]);
  });

  it("draws a fenced code block's opening fence as its head row, with its language and code, and hides the closing one", () => {
    expect(shown(`${AWAY}\`\`\`rust\nfn main() {}\n\`\`\`\n`)).toEqual([
      "codeHead:```rust",
      "codeBlock:fn main() {}",
      "hide:```",
      "fenceLine:```",
    ]);
    const head = plan(`${AWAY}\`\`\`rust edition=2024\nfn main() {}\n\`\`\`\n`).find((range) => range.kind === "codeHead");
    expect([head?.language, head?.source]).toEqual(["rust", "fn main() {}"]);
  });

  it("copies a block opened in a quote or a list item without the container's marks, and names no language for a bare fence", () => {
    const heads = plan(`${AWAY}> \`\`\`\n> echo hi\n>   indented\n> \`\`\`\n\n- item\n\n  \`\`\`sh\n  ls\n  \`\`\`\n`).filter((range) => range.kind === "codeHead");
    expect(heads.map((range) => [range.language, range.source])).toEqual([[null, "echo hi\n  indented"], ["sh", "ls"]]);
  });

  it("marks where each code line stands in its block, so the block is drawn as one box, a blank line inside it included", () => {
    const edges = plan(`${AWAY}\`\`\`\npnpm install\n\npnpm build\n\`\`\`\n\n\`\`\`\nopen https://example.com\n\`\`\`\n`, 0)
      .filter((range) => range.kind === "codeBlock")
      .map((range) => range.edge ?? "middle");
    expect(edges).toEqual(["first", "middle", "last", "only"]);
  });

  it("reveals the whole fenced block while the caret is inside it", () => {
    expect(shown("```rust\nfn main() {}\n```\n", 12)).toEqual([]);
  });

  it("hides a quote prefix and marks the quoted line", () => {
    expect(shown(`${AWAY}> quoted`)).toEqual(["hide:>", "quote:> quoted"]);
  });

  it("reads the live bound from the same number the editor caps at", () => {
    expect(MARKDOWN_LIVE_BYTE_LIMIT).toBe(256 * 1024);
  });
});

describe("markdown live plan: HTML and images", () => {
  const html = (source: string, selection = 0) =>
    plan(source, selection)
      .filter((range) => range.kind === "html" || range.kind === "image")
      .map((range) => ({ kind: range.kind, block: range.block, text: range.html ?? range.src }));

  it("draws a top-level HTML block over its whole lines", () => {
    expect(html(`${AWAY}<p align="center">\n  <img src="a.png">\n</p>\n`)).toEqual([
      { kind: "html", block: true, text: '<p align="center">\n  <img src="a.png">\n</p>' },
    ]);
  });

  it("shows the block's source while the selection is anywhere in it, edges included", () => {
    const source = `intro\n\n<p>\nhi\n</p>\n\nafter`;
    expect(html(source, source.indexOf("hi"))).toEqual([]);
    expect(html(source, source.indexOf("<p>"))).toEqual([]);
    expect(html(source, source.indexOf("</p>") + 4)).toEqual([]);
    expect(html(source, 0)).toHaveLength(1);
  });

  it("leaves a block inside a quote or a list item as source", () => {
    expect(html(`${AWAY}> <p>a</p>`)).toEqual([]);
    expect(html(`${AWAY}- item\n\n  <p>a</p>`)).toEqual([]);
  });

  it("draws a Markdown image with its address, alt text and title", () => {
    expect(plan(`${AWAY}![the logo](docs/a.png "Logo")`).filter((range) => range.kind === "image")).toMatchObject([
      { src: "docs/a.png", alt: "the logo", title: "Logo" },
    ]);
    expect(plan(`${AWAY}![x](<my file.png>)`).filter((range) => range.kind === "image")).toMatchObject([{ src: "my file.png", alt: "x" }]);
  });

  it("reveals an image's source while the caret is on its line", () => {
    const source = "intro ![a](b.png) end\n\nother";
    expect(html(source, 3)).toEqual([]);
    expect(html(source, source.indexOf("other"))).toEqual([{ kind: "image", block: undefined, text: "b.png" }]);
  });

  it("draws an inline <img> tag and leaves other inline HTML as source", () => {
    expect(html(`${AWAY}a <img src="x.png" width="20"> b <kbd>k</kbd> c<br>d`)).toEqual([
      { kind: "html", block: false, text: '<img src="x.png" width="20">' },
    ]);
  });

  it("draws an image inside a link without touching the link's own marks", () => {
    const ranges = shown(`${AWAY}[![badge](b.svg)](https://x.dev)`);
    expect(ranges).toContain("image:![badge](b.svg)");
    expect(ranges).toContain("hide:https://x.dev");
  });

  it("never reveals anything for a read-only text with no selection", () => {
    const source = "![a](b.png)\n\n<p>x</p>";
    const doc = Text.of(source.split("\n"));
    const nowhere = markdownLivePlan(markdown.parse(source), doc, { from: -1, to: -1 });
    expect(nowhere.map((range) => range.kind)).toEqual(["image", "gap", "html"]);
  });

  it("keeps a block and an image drawn under the caret until the operator has moved the caret, and still hides other markup there", () => {
    const source = "![a](b.png)\n\n<p>x</p>\n\n# Head";
    const doc = Text.of(source.split("\n"));
    const unfocused = markdownLivePlan(markdown.parse(source), doc, { from: 0, to: 0 }, false);
    const drawn = (ranges: LiveRange[]) => ranges.filter((range) => range.kind !== "gap").map((range) => range.kind);
    expect(drawn(unfocused)).toEqual(["image", "html", "hide", "heading"]);
    const focused = markdownLivePlan(markdown.parse(source), doc, { from: 0, to: 0 }, true);
    expect(drawn(focused)).toEqual(["html", "hide", "heading"]);
  });

  it("draws a top-level mermaid fence as one diagram over its whole lines, with the text between the fences as its source", () => {
    const source = `${AWAY}\`\`\`mermaid\nflowchart LR\n  A --> B\n\`\`\`\nafter`;
    const ranges = plan(source);
    expect(ranges.map((range) => [range.kind, source.slice(range.from, range.to), range.source])).toEqual([
      ["mermaid", "```mermaid\nflowchart LR\n  A --> B\n```", "flowchart LR\n  A --> B"],
    ]);
  });

  it("shows a mermaid fence's source while the caret is anywhere in it, edges included", () => {
    const source = `${AWAY}\`\`\`Mermaid\ngraph TD\n  A --> B\n\`\`\``;
    const start = source.indexOf("```");
    for (const caret of [start, source.indexOf("A -->"), source.length]) {
      expect(plan(source, caret).some((range) => range.kind === "mermaid")).toBe(false);
    }
    expect(plan(source, start - 1).map((range) => range.kind)).toEqual(["mermaid"]);
  });

  it("keeps a mermaid fence drawn under the caret a file opened with until the operator moves it", () => {
    const source = "```mermaid\ngraph TD\n  A --> B\n```";
    const doc = Text.of(source.split("\n"));
    expect(markdownLivePlan(markdown.parse(source), doc, { from: 0, to: 0 }, false).map((range) => range.kind)).toEqual(["mermaid"]);
  });

  const TABLE = "| 장치 | 질문 |\n|---|:---:|\n| 70년 | 왜 **지금**? |";

  it("draws a top-level table as one block over its whole lines, its source the table, and nothing inside it on its own", () => {
    const source = `${AWAY}${TABLE}\n\nafter **bold**`;
    expect(plan(source).map((range) => [range.kind, source.slice(range.from, range.to), range.source])).toEqual([
      ["table", TABLE, TABLE],
      ["hide", "**", undefined],
      ["hide", "**", undefined],
    ]);
  });

  it("shows a table's source while the caret is anywhere in it, edges included, with its inline marks drawn off the caret's line", () => {
    const source = `${AWAY}${TABLE}\n\nafter`;
    const start = source.indexOf("| 장치");
    const end = source.indexOf("? |") + 3;
    for (const caret of [start, source.indexOf("|:---:"), end]) {
      expect(plan(source, caret).some((range) => range.kind === "table")).toBe(false);
    }
    expect(shown(source, start)).toEqual(["hide:**", "hide:**"]);
    expect(plan(source, start - 1).map((range) => range.kind)).toEqual(["table"]);
    expect(plan(source, end + 1).map((range) => range.kind)).toEqual(["table"]);
  });

  it("keeps a table drawn under the caret a file opened with until the operator moves it", () => {
    const doc = Text.of(TABLE.split("\n"));
    expect(markdownLivePlan(markdown.parse(TABLE), doc, { from: 0, to: 0 }, false).map((range) => range.kind)).toEqual(["table"]);
  });

  it("leaves a table inside a list item or a quote as source", () => {
    for (const source of [`${AWAY}- item\n\n  | a | b |\n  |---|---|\n  | 1 | 2 |`, `${AWAY}> | a |\n> |---|\n> | 1 |`]) {
      expect(plan(source).some((range) => range.kind === "table")).toBe(false);
    }
  });

  it("leaves another language, an empty diagram and a fence inside a list as code", () => {
    for (const source of [`${AWAY}\`\`\`mermaidish\ngraph TD\n\`\`\``, `${AWAY}\`\`\`mermaid\n\n\`\`\``, `${AWAY}- item\n\n  \`\`\`mermaid\n  graph TD\n  \`\`\``]) {
      expect(plan(source).some((range) => range.kind === "mermaid")).toBe(false);
    }
  });
});

describe("markdown live plan: the room between blocks", () => {
  it("names each blank line between two blocks by what stands around it", () => {
    const source = ["# Title", "", "words", "", "## Part", "", "- item", "", "more", "", "### Small", "", "#### Smaller", "", "| a |", "| - |", "", "---", "", "end"].join("\n");
    expect(gaps(source)).toEqual([
      [2, "tight"],
      [4, "major"],
      [6, "tight"],
      [8, "break"],
      [10, "break"],
      [12, "tight"],
      [14, "tight"],
      [17, "break"],
      [19, "flow"],
    ]);
  });

  it("gives a heading after a list the wider of the two rooms, and a further blank line a paragraph's room", () => {
    expect(gaps("- item\n\n# Title\n\n\nwords")).toEqual([[2, "title"], [4, "tight"], [5, "flow"]]);
    expect(gaps("- item\n\n#### Small")).toEqual([[2, "break"]]);
  });

  it("leaves the blank lines inside a block and before the first one as they are", () => {
    expect(gaps("\nwords\n\n```\na\n\nb\n```\n\n- one\n\n- two")).toEqual([[3, "flow"], [9, "flow"]]);
  });
});
