// The line ends of a file open in the editor. CodeMirror splits a text on
// `\r\n`, `\n` and a lone `\r` alike and keeps none of them, so a text read
// back from it would end every line in `\n` and a save would rewrite lines
// nobody touched. This field keeps the end of each line beside the text and
// moves it with the edits; every text that leaves the editor is read through
// `fileText`, and every text that comes in brings its ends (`keepLineEnds` for
// the first, `endsOf` with each later one).

import { invertedEffects } from "@codemirror/commands";
import { StateEffect, StateField, type EditorState, type Extension, type Transaction } from "@codemirror/state";

type LineEnds = {
  /** The end of each line but the last, in order: `\r\n`, `\n` or `\r`. */
  readonly ends: readonly string[];
  /** The end a new line takes in a text that has none: the file's first, else `\n`. */
  readonly spare: string;
};

/** The ends of `text`, which is all of `file` or the half of it one view holds. */
function read(text: string, file: string): LineEnds {
  return { ends: text.match(/\r\n?|\n/g) ?? [], spare: /\r\n?|\n/.exec(file)?.[0] ?? "\n" };
}

/**
 * The ends of the whole text as a transaction leaves it. History carries one
 * back with each undo; when another view changed the text since, those ends
 * are of a text that is gone and the undone lines take their neighbours'.
 */
const wholeEnds = StateEffect.define<LineEnds>({ map: (ends, changes) => (changes.empty ? ends : undefined) });

const lineEnds = StateField.define<LineEnds>({
  create: () => ({ ends: [], spare: "\n" }),
  update: (before, tr) => {
    let whole: LineEnds | null = null;
    // Edits joined into one undo step carry one each, the oldest last.
    for (const effect of tr.effects) if (effect.is(wholeEnds)) whole = effect.value;
    if (whole) return whole;
    return movesEnds(tr) ? { ends: edited(before, tr), spare: before.spare } : before;
  },
});

/** Whether a transaction adds or removes a line end. One that types inside a line leaves the ends as they are, so every undo step of it holds the same ones. */
function movesEnds(tr: Transaction): boolean {
  const { doc } = tr.startState;
  let moves = false;
  tr.changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
    moves ||= inserted.lines > 1 || doc.lineAt(fromA).number !== doc.lineAt(toA).number;
  });
  return moves;
}

/** Each untouched line keeps its end, and a new line takes the end of the line it was made at, else of the one above. */
function edited({ ends, spare }: LineEnds, tr: Transaction): string[] {
  const before = tr.startState.doc;
  const after = tr.newDoc;
  const next: string[] = [];
  let kept = 0;
  tr.changes.iterChanges((fromA, toA, fromB, toB) => {
    const first = before.lineAt(fromA);
    const last = before.lineAt(toA);
    const firstNew = after.lineAt(fromB);
    // A change from the end of one line to the end of another adds or removes
    // the lines below the first, whose own end stays.
    const below = fromA === first.to && fromB === firstNew.to && toA === last.to && toA < before.length ? 1 : 0;
    const beside = ends[first.number - 1] ?? ends[first.number - 2] ?? spare;
    for (const end of ends.slice(kept, first.number - 1 + below)) next.push(end);
    for (let line = firstNew.number; line < after.lineAt(toB).number; line += 1) next.push(beside);
    kept = last.number - 1 + below;
  });
  return next.concat(ends.slice(kept));
}

/** Keeps the ends of `text`, the text a new view starts with; `file` is the whole file when the view holds half of it. */
export function keepLineEnds(text: string, file = text): Extension {
  return [
    lineEnds.init(() => read(text, file)),
    invertedEffects.of((tr) => (tr.docChanged ? [wholeEnds.of(tr.startState.field(lineEnds))] : [])),
  ];
}

/** Sent with a change that makes a view read `text`: that text's own ends. */
export function endsOf(text: string, file = text): StateEffect<unknown> {
  return wholeEnds.of(read(text, file));
}

/** A view's text with the line ends of its file. */
export function textOf(state: EditorState): string {
  const { ends } = state.field(lineEnds);
  let text = "";
  let end = "";
  let line = 0;
  for (const words of state.doc.iterLines()) {
    const own = ends[line++] ?? "";
    // A line emptied under a lone `\r` would read as one end with it, `\r\n`, and be gone from the file.
    end = own === "\n" && end === "\r" && !words ? "\r" : own;
    text += words + end;
  }
  return text;
}

/** The file's text from the view that holds it, or from the two that hold its properties and its body. */
export function fileText(body: EditorState, properties: EditorState | null): string {
  const above = properties ? textOf(properties) : "";
  const below = textOf(body);
  // The properties and the body are lines of their own, so properties left without a last end, as in a file that stops
  // at them, take one when a body follows.
  return above + (above && below && !/[\r\n]$/.test(above) ? body.field(lineEnds).spare : "") + below;
}
