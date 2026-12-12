// @vitest-environment jsdom
import { markdown } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { GFM } from "@lezer/markdown";
import { afterEach, describe, expect, it, vi } from "vitest";
import { markdownLive, type LiveFiles } from "./markdownLivePlugin";

const views: EditorView[] = [];
afterEach(() => {
  views.splice(0).forEach((view) => view.destroy());
  vi.restoreAllMocks();
});

/** A text with nowhere to open a link: the drawing tests press none. */
const NOWHERE: LiveFiles = { base: () => null, openUrl: () => {}, openPath: () => {} };

/** A text whose opened links are recorded, `system:` before one the modifier sent to the operating system. */
function recorded(): { files: LiveFiles; opened: string[] } {
  const opened: string[] = [];
  return { opened, files: { base: () => null, openUrl: (url, external) => opened.push(external ? `system:${url}` : url), openPath: () => {} } };
}

/** The shell as it runs on `platform`: ⌘ is the link modifier on macOS, Ctrl elsewhere (`holdsCommandKey`). */
function on(platform: "MacIntel" | "Win32" | "Linux x86_64") {
  vi.spyOn(navigator, "platform", "get").mockReturnValue(platform);
}

function open(doc: string, options: Partial<Parameters<typeof markdownLive>[0]> = {}, more: Extension = []): EditorView {
  const state = EditorState.create({ doc, extensions: [markdown({ extensions: [GFM] }), markdownLive({ files: NOWHERE, ...options }), more] });
  ensureSyntaxTree(state, doc.length, 5000);
  const view = new EditorView({ state, parent: document.body });
  views.push(view);
  // The tree the state field first sees may be partial; one empty transaction after parsing finishes lets it rebuild.
  view.dispatch({});
  return view;
}

const blocks = (view: EditorView) => Array.from(view.dom.querySelectorAll(".cm-md-html-block"));

describe("markdown live widgets", () => {
  const doc = "<p>first</p>\n\nmiddle\n\n<p>second</p>\n\n<div align=\"center\">\n\nend";

  it("draws a block, and keeps a block that cleans to nothing as source", () => {
    const view = open(doc);
    expect(blocks(view).map((block) => block.textContent)).toEqual(["first", "second"]);
    expect(view.dom.textContent).toContain('<div align="center">');
  });

  it("keeps the opening caret from revealing, then reveals the block the operator moves into", () => {
    const view = open(doc);
    expect(blocks(view)).toHaveLength(2);
    view.dispatch({ selection: { anchor: doc.indexOf("second") }, userEvent: "select.pointer" });
    expect(blocks(view).map((block) => block.textContent)).toEqual(["first"]);
    expect(view.dom.textContent).toContain("<p>second</p>");
  });

  it("does not reveal for a selection no operator made", () => {
    const view = open(doc);
    view.dispatch({ selection: { anchor: doc.indexOf("second") } });
    expect(blocks(view)).toHaveLength(2);
  });

  it("keeps a block's DOM while an edit lands outside it", () => {
    const view = open(doc);
    // The caret is at the end, outside both blocks, as it is when the operator types there.
    view.dispatch({ selection: { anchor: doc.length }, userEvent: "select.pointer" });
    const before = blocks(view);
    expect(before).toHaveLength(2);
    view.dispatch({ changes: { from: doc.indexOf("middle"), insert: "x" }, userEvent: "input.type" });
    const after = blocks(view);
    expect(after).toHaveLength(2);
    expect(after[0]).toBe(before[0]);
    expect(after[1]).toBe(before[1]);
  });

  it("draws the same for a read-only text, which never reveals", () => {
    const view = open(doc, { reveal: false });
    view.dispatch({ selection: { anchor: doc.indexOf("second") }, userEvent: "select.pointer" });
    expect(blocks(view)).toHaveLength(2);
  });
});

describe("markdown live links", () => {
  const address = "https://mail.naver.com/v2/read/0/108577";
  const forms = { bare: `- 링크: ${address} (열면 읽음)`, angle: `- 링크: <${address}> (열면 읽음)`, words: `- 링크: [${address}](${address}) (열면 읽음)` };
  afterEach(() => document.getSelection()?.removeAllRanges());

  /** A text as a conversation draws it (`MarkdownText`): read-only, never revealing; or an editor's. */
  const text = (doc: string, readOnly: boolean) => {
    const { opened, files } = recorded();
    const view = readOnly ? open(doc, { reveal: false, files }, [EditorState.readOnly.of(true), EditorView.editable.of(false)]) : open(doc, { files });
    // jsdom lays nothing out: every press lands on the address's letters.
    vi.spyOn(view, "posAtCoords").mockReturnValue(doc.indexOf("mail.naver") + 2);
    return { view, opened };
  };
  /** A press on `on`: by default a click on the first link's words and any other press on its line. */
  const press = (view: EditorView, type: "pointerdown" | "mousedown" | "click", init: MouseEventInit = {}, on?: Element) => {
    const event = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, detail: 1, ...init });
    (on ?? (type === "click" ? view.contentDOM.querySelector(".cm-md-link") : null) ?? view.contentDOM.querySelector(".cm-line")!).dispatchEvent(event);
    return event;
  };
  /** A click as the mouse makes it: a press and its release at the same point, on `on` as `press` picks it. */
  const click = (view: EditorView, init: MouseEventInit = {}, on?: Element) => {
    press(view, "pointerdown", init, on ?? view.contentDOM.querySelector(".cm-md-link") ?? undefined);
    return press(view, "click", init, on);
  };
  const words = (view: EditorView) => Array.from(view.contentDOM.querySelectorAll(".cm-md-link"));

  it("opens every form of link on a plain click in a read-only text, through its one opener, and keeps a link's words", () => {
    for (const doc of Object.values(forms)) {
      const { view, opened } = text(doc, true);
      press(view, "mousedown");
      expect(opened).toEqual([]);
      expect(click(view).defaultPrevented).toBe(true);
      expect(opened).toEqual([address]);
      expect(view.contentDOM.querySelector(".cm-md-link")?.textContent).toBe(address);
    }
  });

  it("reads a read-only text's link as a link named by its words, which a screen reader's activation opens, the editor's as words", () => {
    for (const doc of Object.values(forms)) {
      const { view, opened } = text(doc, true);
      const link = view.contentDOM.querySelector(".cm-md-link")!;
      expect([link.getAttribute("role"), link.textContent]).toEqual(["link", address]);
      // An assistive activation is a click with no press before it.
      link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, detail: 0 }));
      expect(opened).toEqual([address]);
    }
    const editor = text(forms.words, false).view.contentDOM.querySelector(".cm-md-link");
    expect(editor?.getAttribute("role") ?? null).toBeNull();
  });

  it("opens the link's own target when its words hold another address, emphasized or between brackets", () => {
    for (const shown of ["https://mail.naver.com/a", "**https://mail.naver.com/a**", "<https://mail.naver.com/a>"]) {
      const { view, opened } = text(`[${shown}](https://example.com/b)`, true);
      for (const link of words(view)) click(view, {}, link);
      expect(opened.length).toBeGreaterThan(0);
      expect(new Set(opened)).toEqual(new Set(["https://example.com/b"]));
    }
  });

  it("draws and opens a www address over https and an e-mail address as mailto", () => {
    const { view, opened } = text("보기: www.example.com/a 또는 mail.naver@example.com", true);
    expect(words(view).map((link) => link.textContent)).toEqual(["www.example.com/a", "mail.naver@example.com"]);
    for (const link of words(view)) click(view, {}, link);
    expect(opened).toEqual(["https://www.example.com/a", "mailto:mail.naver@example.com"]);
  });

  it("draws a link a read-only text has nothing to open for as its words, with no hand, and the editor's as a link", () => {
    const doc = "[파일](web/src/x.ts) [정의 없음][없다]";
    const readOnly = text(doc, true).view;
    expect(words(readOnly)).toHaveLength(0);
    expect(readOnly.contentDOM.querySelector(".cm-md-plain")?.textContent).toBe("파일");
    expect(words(text(`intro\n\n${doc}`, false).view).map((link) => link.textContent)).toEqual(["파일"]);
  });

  it("opens a reference link at its definition's address, and leaves the definition's own address no link", () => {
    const { view, opened } = text("[문서][r]\n\n[r]: https://example.com/ref", true);
    expect(words(view).map((link) => link.textContent)).toEqual(["문서"]);
    click(view);
    expect(opened).toEqual(["https://example.com/ref"]);
    click(view, {}, view.contentDOM.querySelectorAll(".cm-line")[2]!);
    expect(opened).toEqual(["https://example.com/ref"]);
  });

  it("opens nothing on a click beside a link's words, even where the press's point lands on the link", () => {
    const { view, opened } = text(forms.bare, true);
    click(view, {}, view.contentDOM.querySelector(".cm-line")!);
    expect(opened).toEqual([]);
  });

  it("opens nothing on a click that ends a drag, on a double-click's second click, or on a shift-click", () => {
    const { view, opened } = text(forms.bare, true);
    press(view, "pointerdown", { clientX: 10, clientY: 10 });
    document.getSelection()!.selectAllChildren(view.contentDOM);
    press(view, "click", { clientX: 60, clientY: 10 });
    // A drag that began inside words already selected: the browser lets the selection go on the release.
    press(view, "pointerdown", { clientX: 10, clientY: 10 });
    document.getSelection()!.removeAllRanges();
    press(view, "click", { clientX: 60, clientY: 10 });
    press(view, "click", { detail: 2 });
    press(view, "click", { shiftKey: true });
    expect(opened).toEqual([]);
  });

  // mission-135 tray-phone: a finger's tap soon after another reaches the page as a second click (Linux Chromium counts a
  // phone screen's taps so); a tap selects no word, so it opens the link all the same, while a mouse's second click does not.
  it("opens a link on a finger's tap that the browser counted as a second click", () => {
    const { view, opened } = text(forms.bare, true);
    const touch = new MouseEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, clientX: 10, clientY: 10 });
    Object.defineProperty(touch, "pointerType", { value: "touch" });
    view.contentDOM.querySelector(".cm-md-link")!.dispatchEvent(touch);
    press(view, "click", { detail: 2, clientX: 10, clientY: 10 });
    expect(opened).toEqual([address]);
  });

  it("opens a link on a click that stayed put inside words still selected, which the browser lets go only after the click", () => {
    const { view, opened } = text(forms.bare, true);
    document.getSelection()!.selectAllChildren(view.contentDOM);
    press(view, "pointerdown", { clientX: 10, clientY: 10 });
    press(view, "click", { clientX: 12, clientY: 11 });
    expect(opened).toEqual([address]);
  });

  it("hands a link to the operating system once on ⌘-click on macOS: on the press, not again on the click", () => {
    on("MacIntel");
    const { view, opened } = text(forms.words, true);
    press(view, "mousedown", { metaKey: true });
    click(view, { metaKey: true });
    expect(opened).toEqual([`system:${address}`]);
  });

  it("takes Ctrl, not the Windows key, as the modifier off macOS, and Ctrl-click on macOS opens nothing", () => {
    for (const platform of ["Win32", "Linux x86_64"] as const) {
      on(platform);
      const { view, opened } = text(forms.words, true);
      press(view, "mousedown", { metaKey: true });
      expect(opened).toEqual([]);
      press(view, "mousedown", { ctrlKey: true });
      click(view, { ctrlKey: true });
      expect(opened).toEqual([`system:${address}`]);
    }
    on("MacIntel");
    const { view, opened } = text(forms.words, true);
    press(view, "mousedown", { ctrlKey: true });
    click(view, { ctrlKey: true });
    expect(opened).toEqual([]);
  });

  it("keeps the editor's rule: a plain click opens nothing, a modifier-press hands every form to the system, a bare address too", () => {
    on("Win32");
    for (const doc of Object.values(forms)) {
      const { view, opened } = text(doc, false);
      click(view);
      expect(opened).toEqual([]);
      press(view, "mousedown", { ctrlKey: true });
      expect(opened).toEqual([`system:${address}`]);
    }
  });

  it("draws an autolink as its address alone in a read-only text, and keeps its `<` and `>` in an editor", () => {
    expect(text(forms.angle, true).view.contentDOM.textContent).toContain(`링크: ${address} (`);
    expect(text(`intro\n\n${forms.angle}`, false).view.contentDOM.textContent).toContain(`<${address}>`);
  });

  it("gives a read-only text's links the hand pointer and an editor's none", () => {
    expect(text(forms.bare, true).view.contentDOM.querySelectorAll(".cm-md-link.cm-md-link-opens")).toHaveLength(1);
    const editor = text(`intro\n\n${forms.bare}`, false).view;
    expect(editor.contentDOM.querySelectorAll(".cm-md-link")).toHaveLength(1);
    expect(editor.contentDOM.querySelectorAll(".cm-md-link-opens")).toHaveLength(0);
  });
});

// A picture is a link to its own address, as a pull request's body draws it (docs/ui-behavior/files.md, Pictures).
describe("markdown live pictures", () => {
  const shot = "https://example.com/shot.png";
  const forms = {
    markdown: `보고서\n\n![화면](${shot})`,
    tag: `보고서 <img src="${shot}" alt="화면">`,
    block: `보고서\n\n<p align="center"><img src="${shot}" alt="화면"></p>`,
  };
  /** A text whose relative links resolve inside `/work/repo` and whose opens are recorded, a tab as `tab:`. */
  const files = () => {
    const opened: string[] = [];
    const files: LiveFiles = {
      base: () => ({ docPath: "/work/repo/docs/README.md", root: "/work/repo", source: null }),
      openUrl: (url, external) => opened.push(external ? `system:${url}` : url),
      openPath: (path) => opened.push(`tab:${path}`),
    };
    return { opened, files };
  };
  const readOnly = (doc: string) => {
    const { opened, files: drawn } = files();
    return { view: open(doc, { reveal: false, files: drawn }, [EditorState.readOnly.of(true), EditorView.editable.of(false)]), opened };
  };
  const clickOn = (target: Element, init: MouseEventInit = {}) => {
    target.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0, ...init }));
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, detail: 1, ...init });
    target.dispatchEvent(click);
    return click;
  };
  const pictures = (view: EditorView) => Array.from(view.contentDOM.querySelectorAll("a.cm-md-picture"));

  it("opens a read-only text's picture at its own address on a plain click, a Markdown image, a tag and one in an HTML block alike", () => {
    for (const doc of Object.values(forms)) {
      const { view, opened } = readOnly(doc);
      const [picture] = pictures(view);
      expect(picture?.getAttribute("href"), doc).toBe(shot);
      expect(picture?.classList.contains("cm-md-link-opens")).toBe(true);
      expect(clickOn(picture!).defaultPrevented).toBe(true);
      expect(opened, doc).toEqual([shot]);
    }
  });

  it("leaves a picture in a link to that link, drawing no link of its own", () => {
    for (const doc of [`[![화면](${shot})](https://example.com/report)`, `[<img src="${shot}">](https://example.com/report)`, `<p><a href="https://example.com/report"><img src="${shot}"></a></p>`]) {
      expect(pictures(readOnly(`보고서\n\n${doc}`).view), doc).toHaveLength(0);
    }
  });

  it("opens a document's own picture as its file's tab, and draws no link for a picture that names its own bytes", () => {
    const { view, opened } = readOnly("보고서\n\n![도표](../images/chart.png)");
    clickOn(pictures(view)[0]!);
    expect(opened).toEqual(["tab:/work/repo/images/chart.png"]);
    expect(pictures(readOnly("보고서\n\n![점](data:image/png;base64,iVBORw0KGgo=)").view)).toHaveLength(0);
  });

  it("keeps the editor's rule: a plain click opens nothing and a modifier-press hands the picture's address to the system", () => {
    on("MacIntel");
    const { opened, files: drawn } = files();
    const view = open(forms.markdown, { files: drawn });
    const [picture] = pictures(view);
    expect(picture?.classList.contains("cm-md-link-opens")).toBe(false);
    clickOn(picture!);
    expect(opened).toEqual([]);
    picture!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, metaKey: true }));
    expect(opened).toEqual([`system:${shot}`]);
  });
});

describe("markdown live tables", () => {
  const table = "| 장치 | 질문 |\n|:---|---:|\n| 70년 | 왜 [지금](https://example.com/now)? |";
  const doc = `intro\n\n${table}\n\nend`;
  const drawn = async (view: EditorView) => {
    await vi.waitFor(() => expect(view.dom.querySelector(".cm-md-table table")).not.toBeNull());
    return view.dom.querySelector<HTMLElement>(".cm-md-table")!;
  };

  it("draws a table as a header row and cells in place of its source", async () => {
    const view = open(doc);
    const block = await drawn(view);
    expect(Array.from(block.querySelectorAll("th")).map((cell) => cell.textContent)).toEqual(["장치", "질문"]);
    expect(Array.from(block.querySelectorAll("td")).map((cell) => cell.textContent)).toEqual(["70년", "왜 지금?"]);
    expect(view.contentDOM.textContent).not.toContain("|:---|");
  });

  it("shows the source when the operator presses the table, and draws it again when the caret leaves", async () => {
    const view = open(doc);
    const block = await drawn(view);
    block.querySelector("td")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    expect(view.state.selection.main.head).toBe(doc.indexOf("| 장치"));
    expect(view.dom.querySelector(".cm-md-table")).toBeNull();
    expect(view.contentDOM.textContent).toContain("|:---|---:|");
    view.dispatch({ selection: { anchor: doc.length }, userEvent: "select.pointer" });
    await drawn(view);
  });

  it("opens a link in a cell on modifier-click only, leaving the caret where it was", async () => {
    on("MacIntel");
    const { opened, files } = recorded();
    const view = open(doc, { files });
    const link = (await drawn(view)).querySelector("a")!;
    link.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, metaKey: true }));
    expect(opened).toEqual(["system:https://example.com/now"]);
    expect(view.state.selection.main.head).toBe(0);
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, detail: 1 });
    link.dispatchEvent(click);
    expect(click.defaultPrevented).toBe(true);
    expect(opened).toEqual(["system:https://example.com/now"]);
  });

  it("opens a link in a read-only text's cell on a plain click, never navigating the page", async () => {
    const { opened, files } = recorded();
    const view = open(doc, { reveal: false, files });
    const link = (await drawn(view)).querySelector("a")!;
    link.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, detail: 1 });
    link.dispatchEvent(click);
    expect(opened).toEqual(["https://example.com/now"]);
    expect(click.defaultPrevented).toBe(true);
  });

  it("keeps the table's DOM while an edit lands outside it", async () => {
    const view = open(doc);
    view.dispatch({ selection: { anchor: doc.length }, userEvent: "select.pointer" });
    const before = await drawn(view);
    view.dispatch({ changes: { from: doc.length, insert: "x" }, userEvent: "input.type" });
    expect(view.dom.querySelector(".cm-md-table")).toBe(before);
  });
});

describe("markdown live code blocks", () => {
  const doc = "intro\n\n```bash\npnpm install\npnpm build\n```\n\nend";
  const head = async (view: EditorView) => {
    await vi.waitFor(() => expect(view.dom.querySelector(".cm-md-code-head [data-code-block-head]")).not.toBeNull());
    return view.dom.querySelector<HTMLElement>(".cm-md-code-head [data-code-block-head]")!;
  };

  it("draws the opening fence as the block's head row, boxes the code lines under it, and copies the code through the given clipboard", async () => {
    const copied: string[] = [];
    const view = open(doc, { copy: async (text) => (copied.push(text), true) });
    const row = await head(view);
    expect(row.querySelector("[data-code-block-language]")?.textContent).toBe("bash");
    expect(Array.from(view.dom.querySelectorAll(".cm-md-code")).map((line) => [line.textContent, line.className.match(/cm-md-code-(first|last)/)?.[1] ?? null])).toEqual([["pnpm install", "first"], ["pnpm build", "last"]]);
    row.querySelector<HTMLElement>('[data-copy-words="code block"]')!.click();
    await vi.waitFor(() => expect(copied).toEqual(["pnpm install\npnpm build"]));
  });

  it("draws no 복사 without a clipboard", async () => {
    const row = await head(open(doc));
    expect(row.querySelector("[data-copy-words]")).toBeNull();
  });
});

describe("markdown live page parts", () => {
  const lineOf = (view: EditorView, text: string) => Array.from(view.contentDOM.querySelectorAll<HTMLElement>(".cm-line")).find((line) => line.textContent?.includes(text))!;

  it("draws a `---` between blocks as a rule line with its marks hidden, and shows them under the caret", () => {
    const doc = "above\n\n---\n\nbelow";
    const view = open(doc);
    const rule = view.contentDOM.querySelector(".cm-line.cm-md-rule");
    expect(rule?.textContent).toBe("");
    view.dispatch({ selection: { anchor: doc.indexOf("---") } });
    expect(view.contentDOM.querySelector(".cm-md-rule")).toBeNull();
    expect(view.contentDOM.textContent).toContain("---");
  });

  it("draws each item's mark in one box, keeps the lead of the item under the caret as text in that box, and marks a done task", () => {
    const doc = "intro\n\n- one\n  - two\n- [x] done\n- [ ] open";
    const view = open(doc);
    expect(Array.from(view.contentDOM.querySelectorAll(".cm-md-list-mark")).map((mark) => mark.textContent)).toEqual(["•", "◦", "", ""]);
    expect(lineOf(view, "done").className).toContain("cm-md-task-done");
    expect(lineOf(view, "open").className).toMatch(/cm-md-task(?!-done)/);
    expect(lineOf(view, "open").className).not.toContain("cm-md-task-done");
    view.dispatch({ selection: { anchor: doc.indexOf("one") } });
    const touched = lineOf(view, "one");
    expect(touched.className).toContain("cm-md-list");
    expect(touched.querySelector(".cm-md-list-mark")?.textContent).toBe("- ");
  });

  it("names each blank line between two blocks by the room it stands for, in a read-only text too", () => {
    const view = open("# Title\n\nwords\n\n## Part\n\nend", { reveal: false });
    expect(Array.from(view.contentDOM.querySelectorAll(".cm-md-gap")).map((line) => line.className.match(/cm-md-gap-(\w+)/)?.[1])).toEqual(["tight", "major", "tight"]);
  });
});
