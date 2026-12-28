// Markdown Live's reading of a document (PRD B6, D-07): which ranges carry a
// block or inline style, and which markup characters are hidden while the
// selection sits elsewhere. The plan is a pure function of the syntax tree,
// the text and the selection, so it is testable without a browser, and the
// CodeMirror plugin is only the part that turns it into decorations.
//
// Live draws the rendered document and hides the markup: heading
// hashes, emphasis and code delimiters, link syntax and its URL, quote
// prefixes, list indentation and the code fences. A line whose selection
// touches it keeps its source, which is how the operator edits the markup.
//
// An HTML block, an inline `<img>` and a Markdown image are drawn as what they
// say; the plan only names their source (`html`, `image`), and the plugin
// sanitizes and loads it. Other inline HTML (`<br>`, `<kbd>`, `<sub>`) stays
// source. A top-level fenced block whose language is `mermaid` is drawn as its
// diagram the same way (`mermaid`), and is revealed like an HTML block; so is
// a top-level GFM table (`table`), which the plugin draws with the renderer
// the phone uses. A `---` line between blocks draws as a rule (`rule`).
//
// The blank lines that part two top-level blocks carry the room between them
// (`gap`), named by what stands around them; a file document draws each step
// at its own height, as a page sets the space between its paragraphs, its
// headings and its lists, and a read-only text leaves its blank lines as they are.

import type { SyntaxNode, Tree } from "@lezer/common";
import type { Text } from "@codemirror/state";
import { isMermaidInfo } from "../markdownMermaid";

export type LiveKind = "hide" | "autolinkMark" | "bullet" | "listItem" | "checkbox" | "heading" | "codeHead" | "codeBlock" | "fenceLine" | "quote" | "link" | "plain" | "codeInline" | "html" | "image" | "mermaid" | "table" | "rule" | "gap";

/**
 * The room a blank line between two top-level blocks stands for, smallest first: under a heading (`tight`), between
 * two blocks of words and on each side of a rule, whose own line adds the rest (`flow`), above a fourth to sixth level
 * heading (`minor`), after a list or a table and above a third level heading (`break`), above a second level heading
 * (`major`) and above a first (`title`).
 */
export const GAP_STEPS = ["tight", "flow", "minor", "break", "major", "title"] as const;
export type GapStep = (typeof GAP_STEPS)[number];

/** A list item's mark at each depth, as a page draws nested lists: a disc, a circle, then a square. */
export const LIST_BULLETS = ["•", "◦", "▪"] as const;

export type LiveRange = {
  from: number;
  to: number;
  kind: LiveKind;
  /** Heading level 1-6. */
  level?: number;
  /** `listItem`: how many lists hold the item's list (0 for a top-level item). */
  depth?: number;
  /** Task checkbox state; on a `listItem`, the state of the task it holds, absent when it holds none. */
  checked?: boolean;
  /** `listItem`: the selection touches the item's line, so the editor keeps its lead as text the caret goes into. */
  shown?: boolean;
  /** `gap`: the room the blank line stands for. */
  gap?: GapStep;
  /** `html`: the source to draw, and whether it takes whole lines (an HTML block) or sits in a line (a tag). */
  html?: string;
  block?: boolean;
  /** `image`: a Markdown image's source address, alt text and title. */
  src?: string;
  alt?: string;
  title?: string;
  /** `image` and an `html` tag: it stands in a Markdown link's words, so it opens that link and is no link of its own. */
  inLink?: boolean;
  /** `mermaid`: the diagram's source, the text between the fences; `table`: the table's source; `codeHead`: the block's code as it is copied; `listItem`: the mark it draws (a bullet of `LIST_BULLETS`, an ordered item's number, or nothing for a task, whose checkbox stands there). */
  source?: string;
  /** `codeHead`: the language the fence names, null when it names none. */
  language?: string | null;
  /** `codeBlock`: the line is the block's first code line, its last, or its only one, so the block is drawn as one box under its head. */
  edge?: "first" | "last" | "only";
};

/** The Live view's whole-document byte bound: above
 * it the parse is off and the document reads as source (D-07). */
export const MARKDOWN_LIVE_BYTE_LIMIT = 256 * 1024;

const HEADINGS: Record<string, number> = {
  ATXHeading1: 1,
  ATXHeading2: 2,
  ATXHeading3: 3,
  ATXHeading4: 4,
  ATXHeading5: 5,
  ATXHeading6: 6,
  SetextHeading1: 1,
  SetextHeading2: 2,
};

/**
 * `embedsRevealed` says whether the selection reveals an HTML block or an
 * image's source: a file opens with the caret at 0, which the operator did not
 * put there, so they stay drawn until the operator has moved it.
 */
export function markdownLivePlan(tree: Tree, doc: Text, selection: { from: number; to: number }, embedsRevealed = true): LiveRange[] {
  const ranges: LiveRange[] = [];
  const overlaps = (from: number, to: number) => selection.from <= to && selection.to >= from;
  const lineTouched = (pos: number) => {
    const line = doc.lineAt(pos);
    return overlaps(line.from, line.to);
  };
  const lineSpanTouched = (from: number, to: number) => embedsRevealed && overlaps(doc.lineAt(from).from, doc.lineAt(to).to);
  // A link with no address is one only when the document defines its label,
  // which may come after it: such links wait for the walk's end.
  const defined = new Set<string>();
  const unaddressed: SyntaxNode[] = [];
  const drawLink = (node: SyntaxNode) => {
    if (overlaps(node.from, node.to)) return;
    // The words keep a bare address they hold (`[address](address)`); only the
    // marks, the target and the title hide.
    const text = linkText(node);
    for (let child = node.firstChild; child; child = child.nextSibling) {
      const words = text !== null && child.from >= text.from && child.to <= text.to;
      if (child.name === "LinkMark" || child.name === "LinkTitle" || (child.name === "URL" && !words)) {
        ranges.push({ from: child.from, to: child.to, kind: "hide" });
      }
    }
    if (text) ranges.push({ from: text.from, to: text.to, kind: "link" });
  };

  tree.iterate({
    enter: (ref) => {
      const node = ref.node;
      const name = node.name;
      const parent = node.parent?.name;

      const level = HEADINGS[name];
      if (level !== undefined) {
        const line = doc.lineAt(node.from);
        ranges.push({ from: line.from, to: line.to, kind: "heading", level });
        return;
      }

      if (name === "HeaderMark") {
        // The heading's `#`s and the space after them, so the text starts at
        // the body's edge; or a Setext underline on its own line.
        const space = doc.sliceString(node.to, node.to + 1) === " " ? 1 : 0;
        if (!lineTouched(node.from)) ranges.push({ from: node.from, to: node.to + space, kind: "hide" });
        return;
      }

      if (name === "ListMark") {
        // An item's lead, from the line's start through the mark and the
        // spaces after it, draws as one mark of one width so the item's
        // wrapped lines hang under its words: a bullet in place of `-`, `*` or
        // `+`, an ordered list's number, and nothing for a task, whose
        // checkbox stands there. The list is the grandparent: a ListItem holds
        // the mark and its own list holds the item. An item opened after a
        // quote's `>` has no lead of its own, and draws only its bullet.
        const list = node.parent?.parent?.name;
        const line = doc.lineAt(node.from);
        const touched = lineTouched(node.from);
        if (doc.sliceString(line.from, node.from).trim() !== "") {
          if (list === "BulletList" && !touched) ranges.push({ from: node.from, to: node.to, kind: "bullet" });
          return;
        }
        let to = node.to;
        while (to < line.to && to - node.to < 4 && doc.sliceString(to, to + 1) === " ") to += 1;
        let depth = -1;
        for (let up: SyntaxNode | null = node.parent; up; up = up.parent) if (up.name === "BulletList" || up.name === "OrderedList") depth += 1;
        const marker = node.parent?.getChild("Task")?.getChild("TaskMarker");
        const checked = marker ? doc.sliceString(marker.from, marker.to).toLowerCase().includes("x") : undefined;
        const source = marker ? "" : list === "BulletList" ? LIST_BULLETS[Math.min(depth, LIST_BULLETS.length - 1)] : doc.sliceString(node.from, node.to);
        ranges.push({ from: line.from, to, kind: "listItem", depth, source, shown: touched, ...(checked === undefined ? {} : { checked }) });
        return;
      }

      if (name === "TaskMarker") {
        // `[ ]` or `[x]` becomes a checkbox the operator can click, so it is
        // drawn even while the caret is on its line.
        const text = doc.sliceString(node.from, node.to).toLowerCase();
        ranges.push({ from: node.from, to: node.to, kind: "checkbox", checked: text.includes("x") });
        return;
      }

      if (name === "FencedCode" && parent === "Document") {
        const diagram = mermaidSource(node, doc);
        if (diagram !== null) {
          const first = doc.lineAt(node.from);
          const last = doc.lineAt(node.to);
          if (!(embedsRevealed && overlaps(first.from, last.to))) {
            ranges.push({ from: first.from, to: last.to, kind: "mermaid", source: diagram });
            return false;
          }
        }
        return;
      }

      if (name === "HorizontalRule") {
        // A rule between blocks draws as a line; inside a quote or a list it
        // shares its line with that container's marks, and stays as written.
        if (parent === "Document") {
          const line = doc.lineAt(node.from);
          if (!lineTouched(node.from)) ranges.push({ from: line.from, to: line.to, kind: "rule" });
        }
        return;
      }

      if (name === "Table") {
        // A table inside a quote or a list item shares its lines with that
        // container's marks, so only a top-level table is drawn; it is one
        // unit like a diagram, revealed by a selection anywhere in it.
        if (parent === "Document") {
          const first = doc.lineAt(node.from);
          const last = doc.lineAt(node.to);
          if (!(embedsRevealed && overlaps(first.from, last.to))) {
            ranges.push({ from: first.from, to: last.to, kind: "table", source: doc.sliceString(node.from, node.to) });
            return false;
          }
        }
        return;
      }

      if (name === "CodeMark") {
        if (parent === "InlineCode") {
          if (!lineTouched(node.from)) ranges.push({ from: node.from, to: node.to, kind: "hide" });
          return;
        }
        // A fence is revealed by a selection anywhere in its block, which is
        // the unit a fenced code block is edited in. The opening fence of a
        // block with code draws as the block's head row; the closing one hides.
        const block = enclosing(node, "FencedCode");
        if (block && !overlaps(block.from, block.to)) {
          const line = doc.lineAt(node.from);
          const fenced = node.parent;
          if (fenced?.firstChild?.from === node.from && fenced.getChild("CodeText")) {
            const { code, language } = fencedCode(doc, fenced);
            ranges.push({ from: node.from, to: line.to, kind: "codeHead", language, source: code });
            return;
          }
          ranges.push({ from: node.from, to: node.to, kind: "hide" });
          ranges.push({ from: line.from, to: line.to, kind: "fenceLine" });
        }
        return;
      }

      if (name === "CodeInfo") {
        // The head row says the language in place of the opening fence's words.
        const block = enclosing(node, "FencedCode");
        if (block && !overlaps(block.from, block.to) && !node.parent?.getChild("CodeText")) {
          ranges.push({ from: node.from, to: node.to, kind: "hide" });
        }
        return;
      }

      if (name === "CodeText") {
        const block = enclosing(node, "FencedCode");
        if (block && !overlaps(block.from, block.to)) {
          const first = doc.lineAt(node.from).number;
          const last = doc.lineAt(node.to).number;
          for (let number = first; number <= last; number += 1) {
            const line = doc.line(number);
            const edge = first === last ? "only" : number === first ? "first" : number === last ? "last" : undefined;
            ranges.push({ from: line.from, to: line.to, kind: "codeBlock", ...(edge ? { edge } : {}) });
          }
        }
        return;
      }

      if (name === "InlineCode") {
        const inner = betweenMarks(node, "CodeMark");
        if (inner) ranges.push({ from: inner.from, to: inner.to, kind: "codeInline" });
        return;
      }

      if (name === "EmphasisMark" || name === "StrikethroughMark") {
        if (!lineTouched(node.from)) ranges.push({ from: node.from, to: node.to, kind: "hide" });
        return;
      }

      if (name === "QuoteMark") {
        const quote = enclosing(node, "Blockquote");
        if (!quote || !overlaps(quote.from, quote.to)) {
          const line = doc.lineAt(node.from);
          ranges.push({ from: node.from, to: node.to, kind: "hide" });
          ranges.push({ from: line.from, to: line.to, kind: "quote" });
        }
        return;
      }

      if (name === "HTMLBlock") {
        // A block inside a quote or a list item shares its lines with that
        // container's marks, so only a top-level block is drawn.
        if (parent === "Document") {
          const first = doc.lineAt(node.from);
          const last = doc.lineAt(node.to);
          if (doc.sliceString(first.from, node.from).trim() === "" && !(embedsRevealed && overlaps(first.from, last.to))) {
            ranges.push({ from: first.from, to: last.to, kind: "html", block: true, html: doc.sliceString(node.from, node.to) });
          }
        }
        return false;
      }

      if (name === "HTMLTag") {
        const tag = doc.sliceString(node.from, node.to);
        if (/^<img[\s/>]/i.test(tag) && !lineSpanTouched(node.from, node.to)) {
          ranges.push({ from: node.from, to: node.to, kind: "html", block: false, html: tag, ...(insideLink(node) ? { inLink: true } : {}) });
        }
        return;
      }

      if (name === "Image") {
        if (!lineSpanTouched(node.from, node.to)) {
          const image = imageParts(node, doc);
          if (image) ranges.push({ from: node.from, to: node.to, kind: "image", ...image, ...(insideLink(node) ? { inLink: true } : {}) });
        }
        return false;
      }

      if (name === "LinkReference") {
        const label = node.getChild("LinkLabel");
        if (label) defined.add(normalLabel(doc.sliceString(label.from, label.to)));
        return false;
      }

      if (name === "Link") {
        if (linkAddress(node)) drawLink(node);
        else unaddressed.push(node);
        return;
      }

      if (name === "LinkMark" && parent === "Autolink") {
        // An autolink's `<` and `>`, which a read-only text leaves out and an editor keeps as written.
        ranges.push({ from: node.from, to: node.to, kind: "autolinkMark" });
        return;
      }

      if (name === "URL" && enclosingLink(node)?.name !== "Link") {
        // A bare address, or the one between an autolink's `<` and `>`: a link
        // whose words are its address. One inside a link's words is words.
        ranges.push({ from: node.from, to: node.to, kind: "link" });
        return;
      }
    },
  });

  // `[words]` with no address and no definition of that label is no link
  // (CommonMark), as a terminal's bars in brackets are not: it stays as
  // written, in its line's colour.
  for (const node of unaddressed) {
    if (defined.has(referenceLabel(node, doc))) drawLink(node);
    else ranges.push({ from: node.from, to: node.to, kind: "plain" });
  }

  ranges.push(...blockGaps(tree, doc));
  ranges.sort((left, right) => left.from - right.from || left.to - right.to);
  return ranges;
}

const WIDER_BREAK = new Set(["BulletList", "OrderedList", "Table"]);
const HEADING_GAPS: Record<number, GapStep> = { 1: "title", 2: "major", 3: "break", 4: "minor", 5: "minor", 6: "minor" };

/** What the blank lines between `before` and `after` stand for: a heading keeps what follows close, else the wider of the two blocks' rooms. */
function gapBetween(before: SyntaxNode, after: SyntaxNode): GapStep {
  if (HEADINGS[before.name] !== undefined) return "tight";
  const below: GapStep = WIDER_BREAK.has(before.name) ? "break" : "flow";
  const level = HEADINGS[after.name];
  const above: GapStep = level !== undefined ? HEADING_GAPS[level]! : "flow";
  return GAP_STEPS.indexOf(below) >= GAP_STEPS.indexOf(above) ? below : above;
}

/**
 * The blank lines that part each two top-level blocks: the first stands for the room between them, and each further
 * one, which Markdown reads as the same break, for the room between two blocks of words.
 */
function blockGaps(tree: Tree, doc: Text): LiveRange[] {
  const gaps: LiveRange[] = [];
  let before: SyntaxNode | null = null;
  for (let block = tree.topNode.firstChild; block; block = block.nextSibling) {
    if (before) {
      // A block that ends with its line break ends on the line before.
      const end = doc.lineAt(before.to);
      const last = end.from === before.to && before.to > before.from ? end.number - 1 : end.number;
      const first = doc.lineAt(block.from).number;
      const step = gapBetween(before, block);
      for (let number = last + 1; number < first; number += 1) {
        const line = doc.line(number);
        if (line.text.trim() !== "") continue;
        gaps.push({ from: line.from, to: line.from, kind: "gap", gap: number === last + 1 ? step : "flow" });
      }
    }
    before = block;
  }
  return gaps;
}

function enclosing(node: SyntaxNode, name: string): { from: number; to: number } | null {
  let current: SyntaxNode | null = node;
  while (current) {
    if (current.name === name) return { from: current.from, to: current.to };
    current = current.parent;
  }
  return null;
}

/** A fenced block's diagram when its language is `mermaid` and it holds text, else null. */
/**
 * A fenced block's code as it is copied, and the language its fence names.
 * The lines are those between the fences (to the text's end when the block
 * is never closed), each without the container prefix the opening fence's
 * column holds (a quote's `>`, a list item's indent), so a block in a quote
 * or a list copies as its code alone.
 */
export function fencedCode(doc: Text, node: SyntaxNode): { code: string; language: string | null } {
  const open = doc.lineAt(node.from);
  const column = node.from - open.from;
  const marks = node.getChildren("CodeMark");
  const close = marks.length > 1 ? doc.lineAt(marks[marks.length - 1]!.from) : null;
  const last = close && close.number > open.number ? close.number - 1 : doc.lineAt(node.to).number;
  const lines: string[] = [];
  for (let number = open.number + 1; number <= last; number += 1) {
    const text = doc.line(number).text;
    const prefix = /^[ \t>]*/.exec(text)?.[0].length ?? 0;
    lines.push(text.slice(Math.min(column, prefix)));
  }
  const info = node.getChild("CodeInfo");
  return { code: lines.join("\n"), language: info ? fenceLanguage(doc.sliceString(info.from, info.to)) : null };
}

/** The language a fence's info words name, its first word, or null when they name none. */
export function fenceLanguage(info: string): string | null {
  return info.trim().split(/\s+/)[0] || null;
}

function mermaidSource(node: SyntaxNode, doc: Text): string | null {
  const info = node.getChild("CodeInfo");
  const lines = node.getChildren("CodeText");
  const first = lines[0];
  const last = lines.at(-1);
  if (!info || !first || !last || !isMermaidInfo(doc.sliceString(info.from, info.to))) return null;
  const source = doc.sliceString(first.from, last.to);
  return source.trim() === "" ? null : source;
}

/** Whether `node` stands in a Markdown link's words (`[![picture](a.png)](page)`). */
function insideLink(node: SyntaxNode): boolean {
  for (let up = node.parent; up; up = up.parent) if (up.name === "Link") return true;
  return false;
}

/** A Markdown image's address, alt text and title, or null when it has no address. */
function imageParts(node: SyntaxNode, doc: Text): { src: string; alt: string; title?: string } | null {
  const marks: SyntaxNode[] = [];
  let url: SyntaxNode | null = null;
  let title: SyntaxNode | null = null;
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.name === "LinkMark") marks.push(child);
    else if (child.name === "URL") url = child;
    else if (child.name === "LinkTitle") title = child;
  }
  const open = marks[0];
  const close = marks[1];
  if (!url || !open || !close || close.from < open.to) return null;
  const strip = (text: string) => (text.startsWith("<") && text.endsWith(">") ? text.slice(1, -1) : text);
  const quoted = title ? doc.sliceString(title.from, title.to).slice(1, -1) : undefined;
  return {
    src: strip(doc.sliceString(url.from, url.to)),
    alt: doc.sliceString(open.to, close.from),
    ...(quoted ? { title: quoted } : {}),
  };
}

/** A link label as CommonMark matches it: case folded, inner spaces collapsed, brackets off. */
function normalLabel(label: string): string {
  return label.replace(/^\[|\]$/g, "").trim().replace(/\s+/g, " ").toLowerCase();
}

/** The label a reference link looks up: its own `[label]`, or its text when it has none (`[text]`, `[text][]`). */
function referenceLabel(node: SyntaxNode, doc: Read): string {
  const label = node.getChild("LinkLabel");
  const own = label ? normalLabel(doc.sliceString(label.from, label.to)) : "";
  if (own) return own;
  const text = linkText(node);
  return text ? normalLabel(doc.sliceString(text.from, text.to)) : "";
}

/**
 * The link a node of the parse stands in, the one rule the plan, a click and
 * the phone share: the link around it when there is one (an address inside a
 * link's words, at any depth, is words of that link), else the autolink or
 * bare address it is; null inside a definition or an image, and outside any
 * link.
 */
export function enclosingLink(node: SyntaxNode): SyntaxNode | null {
  for (let up: SyntaxNode | null = node; up; up = up.parent) {
    if (up.name === "Link") return up;
    if (up.name === "LinkReference" || up.name === "Image") return null;
  }
  for (let up: SyntaxNode | null = node; up; up = up.parent) {
    if (up.name === "Autolink" || up.name === "URL") return up;
  }
  return null;
}

/**
 * The address a link opens, as its node in the parse: a link's target after
 * its words (never an address inside the words), an autolink's address
 * between `<` and `>`, or a bare address itself; null for a link with no
 * address (a reference) and for any other node.
 */
export function linkAddress(node: SyntaxNode): SyntaxNode | null {
  if (node.name === "URL") return node;
  if (node.name === "Autolink") return node.getChild("URL");
  if (node.name !== "Link") return null;
  const text = linkText(node);
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.name === "URL" && (!text || child.from >= text.to)) return child;
  }
  return null;
}

/** A bare address as the link it opens: a `www.` address over https, an e-mail address as `mailto:`, any other as written. */
export function bareAddress(raw: string): string {
  if (/^www\./i.test(raw)) return `https://${raw}`;
  if (!/^[a-z][a-z0-9+.-]*:/i.test(raw) && raw.includes("@")) return `mailto:${raw}`;
  return raw;
}

/** What reads a stretch of the text, a document or a plain string. */
type Read = Pick<Text, "sliceString">;

/** The address each label is defined with (`[label]: address`), the first where one is defined twice. */
export function linkDefinitions(tree: Tree, doc: Read): ReadonlyMap<string, string> {
  const found = new Map<string, string>();
  tree.iterate({
    enter: ({ name, node }) => {
      if (name !== "LinkReference") return;
      const own = node.getChild("LinkLabel");
      const url = node.getChild("URL");
      const label = own && normalLabel(doc.sliceString(own.from, own.to));
      if (label && url && !found.has(label)) found.set(label, doc.sliceString(url.from, url.to));
      return false;
    },
  });
  return found;
}

/**
 * What a link (`enclosingLink`) opens: a link's target, or its definition's
 * (`linkDefinitions`) when it names a label; an autolink's or a bare address as the web reads it
 * (`bareAddress`); null when it has none.
 */
export function linkHref(link: SyntaxNode, doc: Read, definitions: ReadonlyMap<string, string>): string | null {
  const target = linkAddress(link);
  if (link.name !== "Link") return target ? bareAddress(doc.sliceString(target.from, target.to)) : null;
  return target ? doc.sliceString(target.from, target.to) : (definitions.get(referenceLabel(link, doc)) ?? null);
}

/** The link's visible text: the range between `[` and `]`, the first two of
 * the four link marks. */
function linkText(node: SyntaxNode): { from: number; to: number } | null {
  const marks: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.name === "LinkMark") marks.push(child);
  }
  const open = marks[0];
  const close = marks[1];
  if (!open || !close || close.from <= open.to) return null;
  return { from: open.to, to: close.from };
}

/** The range between a node's first and last `mark` child, if it has both. */
function betweenMarks(node: SyntaxNode, mark: string): { from: number; to: number } | null {
  const marks: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.name === mark) marks.push(child);
  }
  const open = marks[0];
  const close = marks[marks.length - 1];
  if (!open || !close || close.from <= open.to) return null;
  return { from: open.to, to: close.from };
}
