// A Markdown text drawn read-only by the editor's own Markdown Live view
// (PRD overview-lenses-issues D-43): the same language pack, Live plan and
// theme a Markdown document uses, so an issue's body reads like the file
// viewer's preview. The language pack loads lazily, as a document's does; the
// text stands plain until it arrives. One editor draws the text for as long as
// it stands: a changed text (an answer streaming in) is one edit of the words
// that changed, so the parts already drawn keep their nodes.

import { syntaxTree } from "@codemirror/language";
import { Compartment, EditorState, Prec, StateField, type Extension, type Range, type Text } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { createContext, useContext, useLayoutEffect, useMemo, useRef, type ReactNode } from "react";
import { useSteady } from "./steady";
import { createRoot, type Root } from "react-dom/client";
import { CodeBlock } from "./components/code-block";
import { CopyWords } from "./components/copy-words";
import { LIT_CLASS, type MarkdownMark } from "./components/lit-stretch";
import type { CopyText } from "./components/human-turn-copy";
import { languageLoader } from "./editor/languages";
import { markdownLive, type LiveFiles } from "./editor/markdownLivePlugin";
import { fencedCode } from "./editor/markdownLive";
import { placeParts, renderMarkdown, type InlinePart } from "./mobile/markdown";
import { baseTheme, liveTheme } from "./editor/theme";
import { LinkOpenContext, type LinkOpener } from "./linkOpen";
import { cn } from "./lib/utils";
import { useShellStore } from "./store";

// The chrome sets the editor's monospace on `.cm-content` and the card's
// background; prose outranks both, so the text sits on whatever surface holds
// it (a Task page's background as well as an issue panel's card). A theme
// listed later loses to an earlier one, hence the precedence.
const prose = EditorView.theme({
  "&": { backgroundColor: "transparent", height: "auto" },
  "&.cm-editor .cm-content": { fontFamily: "var(--font-sans)", fontSize: "var(--text-body)", lineHeight: "1.5", padding: "0" },
  ".cm-line": { padding: "0" },
  "&.cm-focused": { outline: "none" },
  // A chip in a line of words keeps room from the words beside it.
  "[data-markdown-chip]": { margin: "0 var(--spacing-xxs)" },
});

// Desk's conversation reads larger and looser than a panel (PRD
// session-docs-and-assistant D-75): the subhead size at a leading that holds
// a chip in a line (a session's, a file's, a mission's one-line chip) with
// room above and below it (mission-106 answer, picture section 1).
const chat = EditorView.theme({
  "&.cm-editor .cm-content": { fontSize: "var(--text-subhead)", lineHeight: "calc(var(--text-subhead) + var(--spacing-md))" },
});

/**
 * A token of the text drawn as a part instead of its letters, such as a
 * session a Desk reply names: everywhere it stands, or only at the offsets
 * `at` names (a file path, which a code block keeps as code). A table's cells
 * draw the ones without `at`.
 */
export type MarkdownChip = InlinePart;

const roots = new WeakMap<HTMLElement, Root>();

/** A chip in the read-only text: its own React root, unmounted after the editor lets it go, since that happens while React commits. */
class ChipWidget extends WidgetType {
  constructor(readonly index: number, readonly node: ReactNode) {
    super();
  }
  eq(other: ChipWidget) {
    return other.index === this.index && other.node === this.node;
  }
  toDOM() {
    const dom = document.createElement("span");
    dom.dataset.markdownChip = String(this.index);
    const root = createRoot(dom);
    root.render(this.node);
    roots.set(dom, root);
    return dom;
  }
  updateDOM(dom: HTMLElement) {
    const root = roots.get(dom);
    if (!root) return false;
    dom.dataset.markdownChip = String(this.index);
    root.render(this.node);
    return true;
  }
  destroy(dom: HTMLElement) {
    const root = roots.get(dom);
    roots.delete(dom);
    if (root) queueMicrotask(() => root.unmount());
  }
}

/**
 * Whether the editor's parse puts the stretch in code (inline code or a code
 * block, which keeps its letters); not while the lazily loaded language has
 * not parsed that far. The text is read once, by the parse that draws it,
 * never by a second parser.
 */
function inCode(state: EditorState, from: number, to: number): boolean {
  const tree = syntaxTree(state);
  if (tree.length < to) return false;
  for (let node: SyntaxNode | null = tree.resolveInner(from, 1); node; node = node.parent) {
    if (node.name === "InlineCode" || node.name === "FencedCode" || node.name === "CodeBlock") return true;
  }
  return false;
}

/**
 * Every place a chip's token stands in the text, replaced by the chip; where two chips would cover the same letters, the one
 * that starts first, then the earlier chip, wins. A token in code keeps its letters. A chip whose part did not change keeps
 * its DOM (`ChipWidget.eq`).
 */
function chipSet(state: EditorState, chips: readonly MarkdownChip[]): DecorationSet {
  if (!chips.length) return Decoration.none;
  const ranges: Range<Decoration>[] = [];
  for (const { from, to, index, part } of placeParts(state.doc.toString(), chips)) {
    // A token in code keeps its letters; one placed by offsets (`at`) was already placed outside code.
    if (!part.at && inCode(state, from, to)) continue;
    ranges.push(Decoration.replace({ widget: new ChipWidget(index, part.node) }).range(from, to));
  }
  return Decoration.set(ranges, true);
}

/** The chips, placed again when the text changes or the parse moves (the lazily loaded language parsing it), never on other updates; none at all when there are no chips, so a streamed word reads no text for them. */
function chipDecorations(chips: readonly MarkdownChip[]): Extension {
  if (!chips.length) return [];
  const field = StateField.define<DecorationSet>({
    create: (state) => chipSet(state, chips),
    update: (placed, transaction) => (transaction.docChanged || syntaxTree(transaction.state) !== syntaxTree(transaction.startState) ? chipSet(transaction.state, chips) : placed),
    provide: (own) => EditorView.decorations.from(own),
  });
  return field;
}

/** What a table's cells draw for the chips (`markdownLive`'s parts): every chip without offsets. */
function cellParts(chips: readonly MarkdownChip[]): InlinePart[] {
  return chips.filter((chip) => !chip.at);
}

/** A code block drawn whole by `CodeBlock`, with `복사` in its gutter, in a root of its own unmounted after the editor lets it go. */
class CodeBlockWidget extends WidgetType {
  constructor(readonly code: string, readonly language: string | null, readonly copy: CopyText | undefined) {
    super();
  }
  eq(other: CodeBlockWidget) {
    return other.code === this.code && other.language === this.language && other.copy === this.copy;
  }
  toDOM() {
    const dom = document.createElement("div");
    dom.dataset.markdownCodeBlock = "true";
    const root = createRoot(dom);
    root.render(this.block());
    roots.set(dom, root);
    return dom;
  }
  updateDOM(dom: HTMLElement) {
    const root = roots.get(dom);
    if (!root) return false;
    root.render(this.block());
    return true;
  }
  private block() {
    return <CodeBlock code={this.code} language={this.language} action={this.copy && this.code ? <CopyWords quiet text={this.code} what="code block" copy={this.copy} /> : undefined} />;
  }
  destroy(dom: HTMLElement) {
    const root = roots.get(dom);
    roots.delete(dom);
    if (root) queueMicrotask(() => root.unmount());
  }
  ignoreEvent() {
    return true;
  }
}

/**
 * A code block that stands on lines of its own, read from the parse: a
 * fence's code (`fencedCode`) with its language, an indented block's lines
 * with their four spaces. `null` for one opened after a list mark or a
 * quote's `>`, which the Live view draws as a box of lines with the same
 * head row and `복사`.
 */
function codeBlockAt(doc: Text, node: SyntaxNode): { from: number; to: number; code: string; language: string | null } | null {
  const open = doc.lineAt(node.from);
  const end = doc.lineAt(node.to);
  if (doc.sliceString(open.from, node.from).trim() !== "") return null;
  if (node.name === "CodeBlock") return { from: open.from, to: end.to, code: doc.sliceString(open.from, end.to).replace(/^ {1,4}/gm, ""), language: null };
  return { from: open.from, to: end.to, ...fencedCode(doc, node) };
}

/** Every code block of the text drawn as a `CodeBlock`; a diagram drawn in its place keeps its drawing. */
function codeBlockDecorations(state: EditorState, copy: CopyText | undefined): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  syntaxTree(state).iterate({
    enter: (node) => {
      if (node.name !== "FencedCode" && node.name !== "CodeBlock") return;
      const info = node.node.getChild("CodeInfo");
      if (info && state.doc.sliceString(info.from, info.to).trim().toLowerCase() === "mermaid") return false;
      const block = codeBlockAt(state.doc, node.node);
      if (block) ranges.push(Decoration.replace({ widget: new CodeBlockWidget(block.code, block.language, copy), block: true }).range(block.from, block.to));
      return false;
    },
  });
  return Decoration.set(ranges, true);
}

/**
 * The code blocks (Doop N 1 나), found again whenever the lazily loaded
 * language parses the text. A block replaces whole lines, which only a
 * state field may give; it outranks the Live plan's own code lines.
 */
function codeBlocks(copy: CopyText | undefined): Extension {
  const field = StateField.define<DecorationSet>({
    create: (state) => codeBlockDecorations(state, copy),
    update: (blocks, transaction) => (transaction.docChanged || syntaxTree(transaction.state) !== syntaxTree(transaction.startState) ? codeBlockDecorations(transaction.state, copy) : blocks),
    provide: (own) => EditorView.decorations.from(own),
  });
  return Prec.highest(field);
}

const NO_CHIPS: readonly MarkdownChip[] = [];

const LIT = Decoration.mark({ class: LIT_CLASS, attributes: { "data-markdown-lit": "true" } });

/** The lit stretch, moved with the words an edit adds before it. */
function markDecorations(mark: MarkdownMark | null, length: number): Extension {
  if (!mark || mark.from >= mark.to || mark.to > length) return [];
  const field = StateField.define<DecorationSet>({
    create: () => Decoration.set([LIT.range(mark.from, mark.to)]),
    update: (lit, transaction) => lit.map(transaction.changes),
    provide: (own) => EditorView.decorations.from(own),
  });
  return field;
}

/** Whether two chip lists draw the same parts: a caller that builds an equal list again (a new empty one each render) swaps nothing. */
function sameChips(a: readonly MarkdownChip[], b: readonly MarkdownChip[]): boolean {
  if (a === b) return true;
  return a.length === b.length && a.every((chip, at) => sameChip(chip, b[at]!));
}

/** Every key of the two chips holds the same value, an array (`at`) the same items, so a field a chip gains is compared too. */
function sameChip(a: MarkdownChip, b: MarkdownChip): boolean {
  const keys = Object.keys(a) as (keyof MarkdownChip)[];
  if (keys.length !== Object.keys(b).length) return false;
  return keys.every((key) => {
    const one = a[key];
    const other = b[key];
    if (Array.isArray(one) && Array.isArray(other)) return one.length === other.length && one.every((item, at) => item === other[at]);
    return one === other;
  });
}

/** The one edit that turns `from` into `to`: the stretch between their common start and their common end. */
function changeBetween(from: string, to: string): { from: number; to: number; insert: string } {
  const most = Math.min(from.length, to.length);
  let start = 0;
  while (start < most && from.charCodeAt(start) === to.charCodeAt(start)) start++;
  let end = 0;
  while (end < most - start && from.charCodeAt(from.length - 1 - end) === to.charCodeAt(to.length - 1 - end)) end++;
  return { from: start, to: from.length - end, insert: to.slice(start, to.length - end) };
}

/**
 * What the caller's chips and `복사` draw, swapped as one when either changes: the chips first, so a chip outranks the Live
 * plan's marks on the letters it replaces (a file chip over inline code, its backticks included), then the Live plan (a
 * table's cells take the chips) and the code blocks.
 */
function partsOf(chips: readonly MarkdownChip[], copyCode: CopyText | undefined, files: LiveFiles): Extension {
  return [chipDecorations(chips), markdownLive({ reveal: false, files, parts: cellParts(chips), copy: copyCode }), codeBlocks(copyCode)];
}

/**
 * What a read-only text's links reach: a web address goes to the link opener
 * the screen around it gives (`LinkOpenContext`), read when the link is
 * pressed; a text names no file of its own, so a relative path stays words.
 */
function linkFiles(opener: { current: LinkOpener | null }): LiveFiles {
  return {
    base: () => null,
    openUrl: (url, external) => {
      if (opener.current) opener.current.open(url, external);
      else useShellStore.getState().noteDiagnostic("markdown text: a link was pressed with no link opener around the text");
    },
    openPath: () => {},
  };
}

type Drawn = { view: EditorView; parts: Compartment; marked: Compartment; text: string; chips: readonly MarkdownChip[]; copyCode: CopyText | undefined; mark: MarkdownMark | null; files: LiveFiles };

/**
 * Whether the texts under it are the page's own elements, with no editor. The phone's page sets it: React ends an editor with
 * the screen it hides, so a screen covered or gone back from would pass without its words, and an editor lays out its far lines
 * only as they come into view, which moves what is read over them.
 */
export const DrawnPlain = createContext(false);

type MarkdownTextProps = { text: string; size?: "body" | "chat"; chips?: readonly MarkdownChip[]; copyCode?: CopyText; mark?: MarkdownMark | null };

/**
 * `size="chat"` sets the text at Desk's conversation size; `chips` draws
 * tokens of the text as parts (a list with the same chips, even a new array,
 * swaps nothing; a chip with a new node redraws in place); `copyCode` puts `복사` in every code block's head
 * row (Doop E2, N 1 나), a block in a quote or a list included, always in
 * view; `mark` lights a stretch of the text, by offsets into it. The text can
 * be selected and copied as a page's text is. A new `text` is written into the
 * editor already drawn as one edit, so a streamed answer adds its words
 * without drawing again what it said before.
 */
export function MarkdownText(props: MarkdownTextProps) {
  return useContext(DrawnPlain) ? <PlainText {...props} /> : <EditorText {...props} />;
}

/** The text at the editor's sizes and gaps, drawn by the renderer a pull request's body has. */
function PlainText({ text, size = "body", chips = NO_CHIPS, copyCode, mark = null }: MarkdownTextProps) {
  const copy = useSteady(copyCode);
  const drawn = useMemo(() => {
    const parts = chips.map((chip) => ({ ...chip, node: <span className="mx-xxs" data-markdown-chip="true">{chip.node}</span> }));
    return renderMarkdown(text, { parts, copy, mark });
  }, [text, chips, copy, mark]);
  return <div className={cn("markdown-plain min-w-0 break-keep", size === "chat" && "markdown-plain-chat")} data-markdown-text="true">{drawn}</div>;
}

function EditorText({ text, size = "body", chips = NO_CHIPS, copyCode: given, mark = null }: MarkdownTextProps) {
  // A caller's inline `copyCode`, new on each of its renders, reaches the code blocks as one function, so drawing the
  // text again redraws no code block (mission-132 bot-typing); only giving it or taking it away does.
  const copyCode = useSteady(given);
  const host = useRef<HTMLDivElement>(null);
  const drawn = useRef<Drawn | null>(null);
  const latest = useRef({ text, chips, copyCode, mark });
  latest.current = { text, chips, copyCode, mark };
  // A pressed link opens where the screen around the text says (docs/ui-behavior/terminal.md, Terminal links).
  const opener = useRef<LinkOpener | null>(null);
  opener.current = useContext(LinkOpenContext);
  // The editor lives as long as the text's size; the language pack lights it up once.
  useLayoutEffect(() => {
    const parent = host.current;
    if (!parent) return;
    const now = latest.current;
    const language = new Compartment();
    const parts = new Compartment();
    const marked = new Compartment();
    const files = linkFiles(opener);
    const view = new EditorView({
      parent,
      state: EditorState.create({
        doc: now.text,
        extensions: [baseTheme(), liveTheme, Prec.highest(size === "chat" ? [chat, prose] : prose), language.of([]), parts.of(partsOf(now.chips, now.copyCode, files)), marked.of(markDecorations(now.mark, now.text.length)), EditorView.lineWrapping, EditorState.readOnly.of(true), EditorView.editable.of(false)],
      }),
    });
    drawn.current = { view, parts, marked, files, ...now };
    let live = true;
    void languageLoader("markdown", "issue.md")?.().then((extension) => {
      if (live) view.dispatch({ effects: language.reconfigure(extension) });
    });
    return () => {
      live = false;
      drawn.current = null;
      view.destroy();
    };
  }, [size]);
  // A changed text is one edit of the stretch that changed. Changed parts or a changed lit stretch come after it: made in one
  // transaction with it they would be placed in the text before, and go with the letters it takes out.
  useLayoutEffect(() => {
    const now = drawn.current;
    if (!now) return;
    const changes = now.text === text ? undefined : changeBetween(now.text, text);
    const kept = sameChips(now.chips, chips) ? now.chips : chips;
    const effects = [];
    if (kept !== now.chips || now.copyCode !== copyCode) effects.push(now.parts.reconfigure(partsOf(kept, copyCode, now.files)));
    if (now.mark !== mark) effects.push(now.marked.reconfigure(markDecorations(mark, text.length)));
    if (!changes && !effects.length) return;
    if (changes) now.view.dispatch({ changes });
    if (effects.length) now.view.dispatch({ effects });
    drawn.current = { ...now, text, chips: kept, copyCode, mark };
  }, [text, chips, copyCode, mark]);
  return <div ref={host} className="min-w-0" data-markdown-text="true" />;
}
