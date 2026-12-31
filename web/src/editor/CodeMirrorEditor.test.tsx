// @vitest-environment jsdom
import { redo, undo } from "@codemirror/commands";
import { EditorView } from "@codemirror/view";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { EditorDocumentSnapshot } from "../snapshot";
import { CodeMirrorEditor } from "./CodeMirrorEditor";

let host: HTMLDivElement;
let root: Root;
let drafts: string[];

beforeAll(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  // jsdom lays nothing out, and CodeMirror measures its lines.
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
});

beforeEach(() => {
  drafts = [];
  host = window.document.createElement("div");
  window.document.body.append(host);
  root = createRoot(host);
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

/** Shows a document holding `contents` in one display, or in two; a second call is the core's next answer for it. */
function show(contents: string, { live = false, displays = 1 } = {}): void {
  const document: EditorDocumentSnapshot = {
    path: "/repo/notes.md", language: null, document_kind: live ? "markdown" : "text", contents_utf8: contents,
    revision: "sha256:0", dirty: false, readonly_reason: null, conflict: null, save: null,
  };
  act(() =>
    root.render(
      Array.from({ length: displays }, (_, index) => (
        <CodeMirrorEditor
          key={index} tabId="file:notes" placeKey={`display-${index}`} document={document} scale={1} wrap={false} live={live}
          findRequest={0} findTarget={false} onDraft={(text) => drafts.push(text)} onSave={() => undefined} onOpenPath={() => undefined}
          comments={{ display: { id: `display-${index}`, kind: "file", path: document.path }, workspace: { id: "w" }, actions: { copyText: vi.fn() } } as never}
        />
      )),
    ),
  );
}

const views = () => [...host.querySelectorAll<HTMLElement>(".cm-editor")].map((element) => EditorView.findFromDOM(element)!);
const type = (view: EditorView, at: number, insert: string) => act(() => view.dispatch({ changes: { from: at, insert }, userEvent: "input.type" }));

const FILES: [string, string][] = [
  ["\\r\\n", "one\r\ntwo\r\n\r\nfour\r\n"],
  ["\\n", "one\ntwo\n\nfour\n"],
  ["mixed", "one\r\ntwo\n\rfour"],
];

describe.each(FILES)("a file whose lines end in %s", (_name, file) => {
  it("changes by the typed letter alone, and not at all once that is undone", () => {
    show(file);
    const [view] = views();
    type(view!, 5, "X");
    const edited = file.replace("two", "tXwo");
    expect(drafts).toEqual([edited]);
    act(() => void undo(view!));
    expect(drafts.at(-1)).toBe(file);
    act(() => void redo(view!));
    expect(drafts.at(-1)).toBe(edited);
  });

  it("changes by the typed letter alone in a Markdown document's body and in its properties", () => {
    const front = file.includes("\r\n") ? "---\r\ntitle: a\r\n---\r\n" : "---\ntitle: a\n---\n";
    show(front + file, { live: true });
    const [properties, body] = views();
    type(body!, 0, "X");
    expect(drafts).toEqual([`${front}X${file}`]);
    type(properties!, 4, "X");
    expect(drafts.at(-1)).toBe(`${front.replace("title", "Xtitle")}X${file}`);
  });

  it("changes by the typed letter alone whichever of its two displays is typed in", () => {
    show(file, { displays: 2 });
    const [left, right] = views();
    type(left!, 0, "X");
    type(right!, 0, "Y");
    expect(drafts).toEqual([`X${file}`, `YX${file}`]);
    expect(left!.state.doc.toString()).toBe(right!.state.doc.toString());
    act(() => void undo(left!));
    expect(drafts.at(-1)).toBe(`Y${file}`);
  });
});

it("gives a display the line ends the other one's undo brought back", () => {
  const file = "a\r\nb\nc\rd";
  show(file, { displays: 2 });
  const [left, right] = views();
  act(() => left!.dispatch({ changes: { from: 1, to: 3 }, userEvent: "delete.line" }));
  expect(drafts.at(-1)).toBe("a\r\nc\rd");
  act(() => void undo(left!));
  type(right!, 0, "X");
  expect(drafts.at(-1)).toBe(`X${file}`);
});

it("gives a display the line ends the other one had before it was reloaded, once that is undone", () => {
  show("one\r\ntwo\r\n", { displays: 2 });
  show("one\ntwo\n", { displays: 2 });
  const [left, right] = views();
  act(() => void undo(left!));
  type(right!, 0, "X");
  expect(drafts.at(-1)).toBe("Xone\r\ntwo\r\n");
});

it("ends a one-line body's new line as the file does, after a reload and after an edit in another display", () => {
  const front = "---\r\ntitle: a\r\n---\r\n";
  show("---\ntitle: a\n---\nhello", { live: true, displays: 2 });
  show(`${front}hello`, { live: true, displays: 2 });
  const [, left, , right] = views();
  type(right!, 5, "\n");
  expect(drafts.at(-1)).toBe(`${front}hello\r\n`);
  act(() => void undo(right!));
  type(left!, 0, "X");
  type(right!, 6, "\n");
  expect(drafts.at(-1)).toBe(`${front}Xhello\r\n`);
});

it("takes the file's new line ends from the disk, and an undo of that gives the old ones back", () => {
  show("one\r\ntwo\r\n");
  show("one\ntwo\n");
  const [view] = views();
  expect(drafts).toEqual([]);
  type(view!, 3, "\n");
  expect(drafts.at(-1)).toBe("one\n\ntwo\n");
  act(() => void undo(view!));
  act(() => void undo(view!));
  expect(drafts.at(-1)).toBe("one\r\ntwo\r\n");
});

it("gives a file that stops at its properties' last line an end only once a body follows", () => {
  show("---\r\ntitle: a\r\n---", { live: true });
  const [properties, body] = views();
  type(properties!, 12, "b");
  expect(drafts.at(-1)).toBe("---\r\ntitle: ab\r\n---");
  type(body!, 0, "hello");
  expect(drafts.at(-1)).toBe("---\r\ntitle: ab\r\n---\r\nhello");
  type(body!, 5, "\n");
  expect(drafts.at(-1)).toBe("---\r\ntitle: ab\r\n---\r\nhello\r\n");
});
