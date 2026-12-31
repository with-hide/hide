import { history, undo } from "@codemirror/commands";
import { EditorState, Transaction, type TransactionSpec } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { endsOf, keepLineEnds, textOf } from "./lineEnds";

/** An open file and what its text reads after each edit, given by where the edit is in the text split into lines. */
function open(file: string) {
  let state = EditorState.create({ doc: file, extensions: [history(), keepLineEnds(file)] });
  const apply = (spec: TransactionSpec) => {
    state = state.update(spec).state;
    return textOf(state);
  };
  return {
    edit: (from: number, to: number, insert = "", spec: TransactionSpec = {}) => apply({ ...spec, changes: { from, to, insert } }),
    replace: (text: string) => apply({ changes: { from: 0, to: state.doc.length, insert: text }, effects: endsOf(text) }),
    undo: () => {
      undo({ state, dispatch: (tr) => { state = tr.state; } });
      return textOf(state);
    },
  };
}

// Lines of unlike ends, so a line that took another's end shows. In the editor each end is one place: a=0, b=2, c=4, d=6.
const MIXED = "a\r\nb\nc\rd";

describe("the lines nobody touched keep their ends", () => {
  it.each<[string, [number, number, string?], string]>([
    ["a letter typed", [3, 3, "!"], "a\r\nb!\nc\rd"],
    ["a line split, both halves ending as it did", [0, 0, "x\ny"], "x\r\nya\r\nb\nc\rd"],
    ["a line added under the last, which has no end", [7, 7, "\ne"], "a\r\nb\nc\rd\re"],
    ["lines pasted with ends of their own", [2, 2, "x\r\ny\r\n"], "a\r\nx\ny\nb\nc\rd"],
    ["a line removed with the end above it", [1, 3], "a\r\nc\rd"],
    ["a line removed with its own end", [2, 4], "a\r\nc\rd"],
    ["two lines joined", [3, 4], "a\r\nbc\rd"],
    ["a line emptied under a lone \\r", [6, 7, "\n"], "a\r\nb\nc\r\r"],
  ])("%s", (_edit, [from, to, insert], after) => {
    const file = open(MIXED);
    expect(file.edit(from, to, insert)).toBe(after);
    expect(file.undo()).toBe(MIXED);
  });

  it("a line emptied between a lone \\r and its own \\n stays a line of the file", () => {
    expect(open("a\rb\nc").edit(2, 3)).toBe("a\r\rc");
  });

  it("lines removed one key at a time come back in one undo as they were", () => {
    const file = open(MIXED);
    const key = { userEvent: "delete.backward", annotations: Transaction.time.of(1) };
    for (let at = 5; at > 0; at -= 1) file.edit(at - 1, at, "", key);
    expect(file.undo()).toBe(MIXED);
  });

  it("an undo after another view's edit leaves that view's lines and every other as they are", () => {
    const file = open(MIXED);
    file.edit(3, 4);
    file.edit(0, 0, "x\n", { annotations: Transaction.addToHistory.of(false) });
    expect(file.undo()).toBe("x\r\na\r\nb\rc\rd");
  });
});

it("a new line in an emptied file ends as the file's lines did, and in an empty file with \\n", () => {
  const file = open("a\r\nb\r\n");
  file.edit(0, 4);
  expect(file.edit(0, 0, "x\ny")).toBe("x\r\ny");
  expect(open("").edit(0, 0, "x\ny")).toBe("x\ny");
});

it("a text from outside brings its own ends, and an undo takes them back with it", () => {
  const file = open(MIXED);
  expect(file.replace("a\nb\r\n")).toBe("a\nb\r\n");
  expect(file.undo()).toBe(MIXED);
});
