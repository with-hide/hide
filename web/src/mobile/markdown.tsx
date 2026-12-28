// An agent's message on the phone drawn as Markdown: parsed once per message
// with the grammar the editor's Markdown view uses (@lezer/markdown with GFM)
// and drawn as plain elements, never an editor, so a page of messages costs a
// few milliseconds. A link to the web (`[words](address)`, `<address>` or a
// bare address) is one: a tap opens it outside the page, in a new tab or, in
// the app, through the app's one outside-link rule; any other address stays
// its text, and an image is its description unless `html` is on. A
// code block is the desktop's (`CodeBlock`, Doop N 1 나): its head row names
// the fence's language, its long lines scroll inside it, without highlighting.
//
// A pull request's body is drawn the same way with `html` on (PRD
// record-card-readability D-11, B19, B20): the HTML GitHub draws in a body
// (folded details, pictures, line breaks, emphasis, code, keys, sub and
// superscript, links to http and https) becomes those elements, and so do
// Markdown's own pictures. A picture is a link to its own address, as GitHub
// draws it, unless it stands in a link, which it then is part of. Each tag is read on its own against an
// allow-list and built as a React element, never inserted as markup; a tag
// that is not on the list, or carries an attribute or an address that is not,
// stays as the text it was, and an HTML comment is not drawn.
//
// A table is the one drawing every surface shares: the document view's Live
// mode draws a top-level table through this renderer, with `html` on, so a
// table reads the same on the phone, on a pull request's card and in a file.
//
// A fenced block whose language is `mermaid` is drawn as its diagram, shrunk
// to the width it is given; until the picture is in, and when Mermaid cannot
// read it, it is the code block it would otherwise be, the second under one
// muted line saying why.

import type { SyntaxNode } from "@lezer/common";
import { createContext, Fragment, useContext, useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { CodeBlock, INLINE_CODE } from "../components/code-block";
import { Checkbox } from "../components/ui/checkbox";
import { CopyWords } from "../components/copy-words";
import type { CopyText } from "../components/human-turn-copy";
import { lights, LitStretch, type MarkdownMark } from "../components/lit-stretch";
import { bareAddress, enclosingLink, fenceLanguage, linkAddress, linkDefinitions, linkHref } from "../editor/markdownLive";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { LinkOpenContext } from "../linkOpen";
import { drawMermaid, isMermaidInfo, showMermaidSvg, watchPalette, type MermaidDrawing } from "../markdownMermaid";
import { markdownSyntax } from "../markdownSyntax";
import { appHost } from "./appHost";

/** The syntax the drawing stands in for: `**`, `#`, `-`, `>`, backticks, brackets, pipes, a fence's language. */
const MARKS = new Set(["EmphasisMark", "CodeMark", "HeaderMark", "ListMark", "QuoteMark", "LinkMark", "StrikethroughMark", "TableDelimiter", "CodeInfo"]);

/** What words in brackets that name no address leave out: they are no link, and stay as written. */
const AS_WRITTEN = new Set([...MARKS].filter((mark) => mark !== "LinkMark"));

/** What a link or an image carries besides its text. */
const TARGETS = new Set(["URL", "LinkTitle", "LinkLabel"]);

const HEADINGS = /^(ATXHeading[1-6]|SetextHeading[12])$/;


/** One parse: the source and whether its HTML is drawn. */
/** Which address a link may carry, or null when it stays its text. */
export type LinkRule = (raw: string) => string | null;

/**
 * A token of the text drawn as a part instead of its letters, such as a session Desk names (`MarkdownText`'s chips): everywhere
 * it stands but in code, or only at the offsets `at` names, inline code's own included.
 */
export type InlinePart = { token: string; node: ReactNode; at?: readonly number[] };

/** A part where it stands in the text; `index` is its own in the list given. */
export type PlacedPart = { from: number; to: number; index: number; part: InlinePart };

/** Every place the parts stand in the text, in order; where two would cover the same letters, the one that starts first, then the earlier part, wins. */
export function placeParts(text: string, parts: readonly InlinePart[]): PlacedPart[] {
  const found: PlacedPart[] = [];
  parts.forEach((part, index) => {
    const { token } = part;
    if (!token) return;
    const add = (from: number) => found.push({ from, to: from + token.length, index, part });
    if (part.at) part.at.filter((at) => text.startsWith(token, at)).forEach(add);
    else for (let at = text.indexOf(token); at >= 0; at = text.indexOf(token, at + token.length)) add(at);
  });
  found.sort((a, b) => a.from - b.from || a.index - b.index);
  let end = 0;
  return found.filter(({ from, to }) => {
    if (from < end) return false;
    end = to;
    return true;
  });
}

/** One parse: the source, what reads it and the links it defines, whether its HTML is drawn, the link rule, the parts in its words, the stretch lit, what copies its code, and whether the run is a table cell's. */
type Source = { text: string; doc: Parameters<typeof linkHref>[1]; definitions: ReadonlyMap<string, string>; html: boolean; link: LinkRule; placed: readonly PlacedPart[]; mark: MarkdownMark | null; copy: CopyText | undefined; cell?: boolean };

/**
 * `link` says which addresses a drawn link keeps: the web's by default (the
 * phone and the pull request card); the document view's Live mode gives its
 * own rule, which keeps a relative file for its modifier-click to open.
 * `copy` puts `복사` in every code block's head row; `mark` lights a stretch of the words.
 */
export function renderMarkdown(text: string, { html = false, link = webAddress, parts = [], mark = null, copy }: { html?: boolean; link?: LinkRule; parts?: readonly InlinePart[]; mark?: MarkdownMark | null; copy?: CopyText } = {}): ReactNode {
  const tree = markdownSyntax.parse(text);
  const doc = { sliceString: (from: number, to?: number) => text.slice(from, to) };
  return blocks(tree.topNode, { text, doc, definitions: linkDefinitions(tree, doc), html, link, placed: placeParts(text, parts), mark, copy });
}

/** A web address in words that are no Markdown, by its offsets in them, and the address a press opens. */
export type WordsLink = { from: number; to: number; href: string };

/**
 * The web addresses words hold, found by the parse an answer's words take and kept by the same link rule
 * (`webAddress`), so words drawn as typed (the operator's, `MarkedWords`) draw each where an answer would draw a
 * link: a bare address (`https://…`, `www.…`, a mail address), one between `<` and `>`, a link's target; an address in
 * code or inside a link's words is none.
 */
export function wordsLinks(text: string): WordsLink[] {
  const found: WordsLink[] = [];
  markdownSyntax.parse(text).iterate({
    enter: (node) => {
      if (node.name !== "URL") return;
      const link = enclosingLink(node.node);
      if (!link || linkAddress(link)?.from !== node.from) return;
      const raw = text.slice(node.from, node.to);
      const href = webAddress(link.name === "Link" ? raw : bareAddress(raw));
      if (href) found.push({ from: node.from, to: node.to, href });
    },
  });
  return found;
}

/** Whether a part stands over the letters from `from` to `to`: in code only one placed there by its offsets. */
const covers = ({ part, from, to }: PlacedPart, code: boolean, start: number, end: number) => (!code || part.at !== undefined) && from < end && to > start;

/**
 * The words from `from` to `to`: a part that starts there in the place of its letters, wherever those end, and the lit stretch
 * lit. Letters of a part that started before them are drawn already.
 */
function words(from: number, to: number, { text, placed, mark }: Source, code: boolean): ReactNode[] {
  const out: ReactNode[] = [];
  let at = from;
  const say = (end: number) => {
    if (end <= at) return;
    const run = text.slice(at, end);
    out.push(lights(mark, at, end) ? <LitStretch key={`lit-${at}`} text={run} mark={{ from: mark.from - at, to: mark.to - at }} /> : run);
  };
  for (const one of placed) {
    if (one.from >= to) break;
    if (!covers(one, code, at, to)) continue;
    say(one.from);
    if (one.from >= from) out.push(<Fragment key={`part-${one.from}`}>{one.part.node}</Fragment>);
    at = one.to;
  }
  say(to);
  return out;
}

function childrenOf(node: SyntaxNode): SyntaxNode[] {
  const children: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) children.push(child);
  return children;
}

/** A container's blocks; the whitespace between them is layout, not text. An HTML block opens or closes an element around the blocks that follow it. */
function blocks(node: SyntaxNode, source: Source): ReactNode[] {
  if (!source.html) return childrenOf(node).map((child, index) => block(child, source, index));
  const tree = new HtmlTree(source.link);
  childrenOf(node).forEach((child) => {
    if (child.name === "HTMLBlock" || child.name === "CommentBlock") tree.html(source.text.slice(child.from, child.to), true);
    else tree.add(block(child, source, tree.key()));
  });
  return tree.done();
}

function block(node: SyntaxNode, source: Source, key: number): ReactNode {
  const name = node.name;
  const { text } = source;
  if (MARKS.has(name)) return null;
  if (HEADINGS.test(name)) {
    // The PR card's heading chips find a `##` by this mark (PRD pr-card-and-session-record-redesign B12).
    return (
      <p key={key} className="whitespace-pre-line font-semibold" data-markdown-heading={name.slice(-1)}>
        {trimmed(inline(node, source))}
      </p>
    );
  }
  switch (name) {
    case "BulletList":
      return (
        <ul key={key} className="list-disc space-y-xs pl-lg">
          {blocks(node, source)}
        </ul>
      );
    case "OrderedList": {
      const mark = node.getChild("ListItem")?.getChild("ListMark");
      const start = mark ? Number.parseInt(text.slice(mark.from, mark.to), 10) : 1;
      return (
        <ol key={key} start={Number.isFinite(start) ? start : 1} className="list-decimal space-y-xs pl-lg">
          {blocks(node, source)}
        </ol>
      );
    }
    case "ListItem":
      return (
        <li key={key} className={cn("space-y-xs", node.getChild("Task") && "list-none")}>
          {blocks(node, source)}
        </li>
      );
    case "Blockquote":
      return (
        <blockquote key={key} className="space-y-xs border-l-2 border-border pl-md text-muted-foreground">
          {blocks(node, source)}
        </blockquote>
      );
    case "FencedCode":
    case "CodeBlock": {
      const code = codeOf(node, text);
      const info = node.getChild("CodeInfo");
      if (info && isMermaidInfo(text.slice(info.from, info.to)) && code.trim() !== "") return <MermaidBlock key={key} source={code} />;
      return <CodeBlock key={key} code={code} language={info ? fenceLanguage(text.slice(info.from, info.to)) : null} action={source.copy && code ? <CopyWords quiet text={code} what="code block" copy={source.copy} /> : undefined} />;
    }
    case "HorizontalRule":
      return <hr key={key} className="border-border" />;
    case "Table":
      return <MarkdownTable key={key} table={node} source={source} />;
    default:
      // A paragraph, a task, and anything the grammar knows that has no drawing of its own (raw HTML, a link reference).
      return (
        <p key={key} className="whitespace-pre-line">
          {inline(node, source, name === "LinkReference" ? AS_WRITTEN : MARKS)}
        </p>
      );
  }
}

type ColumnAlign = "left" | "center" | "right" | null;

const ALIGN_CLASS = { left: "text-left", center: "text-center", right: "text-right" } as const;

/** The delimiter row's alignment of each column: `:---` left, `:---:` centred, `---:` right, `---` the reading direction's start. */
function columnAligns(row: string): ColumnAlign[] {
  let marks = row.trim();
  if (marks.startsWith("|")) marks = marks.slice(1);
  if (marks.endsWith("|")) marks = marks.slice(0, -1);
  return marks.split("|").map((cell) => {
    const mark = cell.trim();
    const left = mark.startsWith(":");
    const right = mark.length > 1 && mark.endsWith(":");
    return left && right ? "center" : right ? "right" : left ? "left" : null;
  });
}

/**
 * A row's cells in column order. The grammar gives an empty cell no node, so
 * a cell is what lies between two pipes: `| a |  | c |` is three cells, the
 * middle one empty, and a row without its outer pipes reads the same.
 */
function rowCells(row: SyntaxNode): (SyntaxNode | null)[] {
  const cells: (SyntaxNode | null)[] = [];
  let cell: SyntaxNode | null = null;
  let opened = false;
  for (const child of childrenOf(row)) {
    if (child.name === "TableCell") cell = child;
    else if (child.name === "TableDelimiter") {
      if (opened || cell) cells.push(cell);
      cell = null;
      opened = true;
    }
  }
  if (cell) cells.push(cell);
  return cells;
}

/**
 * A GFM table, the one drawing of it the phone, the pull request card and the
 * document view's Live mode share: as many columns as the header has cells (a
 * shorter row is filled with empty cells, a longer one cut, as GitHub draws
 * it), each aligned as its delimiter mark says, under a quiet header and a
 * hairline between rows. Columns take the width their text needs and wrap
 * inside the width they are given: a word of prose stays whole, Korean
 * included, while code, a link and a bare address (a path, a hash, a URL)
 * break anywhere, so a long one wraps inside its column. A long token in
 * plain prose is the one thing that can make the table wider than its place,
 * and then the table scrolls sideways inside it, never the page.
 */
function MarkdownTable({ table, source }: { table: SyntaxNode; source: Source }) {
  // The grammar starts every table with its header row.
  const header = table.getChild("TableHeader")!;
  const cellSource = { ...source, cell: true };
  const columns = rowCells(header).length;
  const delimiter = table.getChild("TableDelimiter");
  const aligns = delimiter ? columnAligns(source.text.slice(delimiter.from, delimiter.to)) : [];
  const row = (node: SyntaxNode, Cell: "th" | "td") => {
    const cells = rowCells(node);
    return Array.from({ length: columns }, (_, index) => {
      const cell = cells[index] ?? null;
      const align = ALIGN_CLASS[aligns[index] ?? "left"];
      // Not `break-keep`: a column scrolls the table sideways rather than break a word of prose, so only code, links and addresses break anywhere.
      return (
        <Cell key={index} className={`px-sm py-xs align-top break-words [word-break:keep-all] [&_a]:wrap-anywhere [&_code]:wrap-anywhere [&_[data-markdown-url]]:wrap-anywhere ${align} ${Cell === "th" ? "font-medium text-subtle-foreground" : ""}`}>
          {cell ? inline(cell, cellSource) : null}
        </Cell>
      );
    });
  };
  const rows = table.getChildren("TableRow");
  return (
    <div className="max-w-full overflow-x-auto">
      <table className="border-collapse" data-markdown-table="true">
        <thead>
          <tr className="border-b border-border">{row(header, "th")}</tr>
        </thead>
        {rows.length > 0 ? (
          <tbody>
            {rows.map((node, index) => (
              <tr key={index} className="border-b border-border last:border-b-0">
                {row(node, "td")}
              </tr>
            ))}
          </tbody>
        ) : null}
      </table>
    </div>
  );
}

/** A `mermaid` fence drawn as its diagram, drawn again when the colours change. */
function MermaidBlock({ source }: { source: string }) {
  const { t } = useInterfaceTranslation();
  const [drawing, setDrawing] = useState<MermaidDrawing | null>(null);
  const picture = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let live = true;
    let attempt = 0;
    const draw = () => {
      const mine = ++attempt;
      void drawMermaid(source).then((next) => {
        if (live && mine === attempt) setDrawing(next);
      });
    };
    draw();
    const stop = watchPalette(draw);
    return () => {
      live = false;
      stop();
    };
  }, [source]);
  useEffect(() => {
    if (drawing?.kind === "svg" && picture.current) showMermaidSvg(picture.current, drawing.svg);
  }, [drawing]);
  if (drawing?.kind === "svg") return <div ref={picture} className="overflow-x-auto text-center" data-markdown-diagram="mermaid" />;
  if (drawing?.kind === "failed") {
    return (
      <div className="space-y-xxs">
        <p className="text-caption text-muted-foreground">{t("documents.mermaidUnavailable", { reason: drawing.reason })}</p>
        <CodeBlock code={source} language="mermaid" />
      </div>
    );
  }
  return <CodeBlock code={source} language="mermaid" />;
}

/** The code between a fence's marks, or an indented block's lines. */
function codeOf(node: SyntaxNode, text: string): string {
  const lines = node.getChildren("CodeText");
  const first = lines[0];
  const last = lines.at(-1);
  if (!first || !last) return "";
  const code = text.slice(first.from, last.to);
  return node.name === "CodeBlock" ? code.replace(/^ {1,4}/gm, "") : code;
}

/** A run of inline text: what lies between the child nodes is the text itself. With HTML drawn, an inline tag opens or closes an element around what follows it in the run. */
function inline(node: SyntaxNode, source: Source, skip: ReadonlySet<string> = MARKS): ReactNode[] {
  const { text } = source;
  const tree = source.html ? new HtmlTree(source.link) : null;
  const out: ReactNode[] = [];
  const add = (part: ReactNode) => (tree ? tree.add(part) : out.push(part));
  const code = node.name === "InlineCode";
  const say = (from: number, to: number) => words(from, to, source, code).forEach(add);
  // A link's words keep a bare address they hold (`[address](address)`): it is their text, not a link inside a link.
  const target = node.name === "Link" ? linkAddress(node) : null;
  let at = node.from;
  for (const child of childrenOf(node)) {
    if (node.name === "Link" && child.name === "URL" && child.from !== target?.from) continue;
    if (child.from > at) say(at, child.from);
    // A part over the whole of it, its marks too, stands in its place.
    if (source.placed.some((one) => covers(one, code, child.from, child.to) && one.from <= child.from && one.to >= child.to)) say(child.from, child.to);
    else if (tree && (child.name === "HTMLTag" || child.name === "Comment")) tree.html(text.slice(child.from, child.to), false);
    else if (!skip.has(child.name)) add(span(child, source, tree ? tree.key() : out.length));
    at = child.to;
  }
  if (node.to > at) say(at, node.to);
  return tree ? tree.done() : out;
}

const LINK_PARTS = new Set([...MARKS, ...TARGETS]);

function span(node: SyntaxNode, source: Source, key: number): ReactNode {
  const { text } = source;
  switch (node.name) {
    case "Emphasis":
      return <em key={key}>{inline(node, source)}</em>;
    case "StrongEmphasis":
      return (
        <strong key={key} className="font-semibold">
          {inline(node, source)}
        </strong>
      );
    case "Strikethrough":
      return <s key={key}>{inline(node, source)}</s>;
    case "InlineCode": {
      // In a table cell `\|` is the cell's pipe, and GFM reads it as `|` inside code too.
      const code = inline(node, source);
      return (
        <code key={key} className={INLINE_CODE}>
          {source.cell ? code.map((part) => (typeof part === "string" ? part.replaceAll("\\|", "|") : part)) : code}
        </code>
      );
    }
    case "Link":
    case "Image": {
      // A picture is drawn only with HTML on (a pull request's body); a link wherever its address passes the rule.
      const url = node.getChild("URL");
      const address = node.name === "Link" ? linkHref(node, source.doc, source.definitions) : url && text.slice(url.from, url.to);
      if (address === null) return <Fragment key={key}>{inline(node, source, AS_WRITTEN)}</Fragment>;
      const shown = inline(node, source, LINK_PARTS);
      if (node.name === "Link") {
        const href = source.link(address);
        return href ? <WebLink key={key} href={href}>{shown}</WebLink> : <span key={key}>{shown}</span>;
      }
      const src = source.html ? imageAddress(address) : null;
      const alt = shown.map((part) => (typeof part === "string" ? part : "")).join("");
      // A picture not drawn is its description, or its file's name.
      return src ? <Picture key={key} src={src} alt={alt} /> : <span key={key}>{shown.length ? shown : address.split("/").at(-1)}</span>;
    }
    case "Autolink":
      return <span key={key}>{inline(node, source)}</span>;
    case "URL": {
      // A bare address, or an autolink's between its `<` and `>`, which a table cell lets break anywhere; inside a
      // link's words (`enclosingLink`) it is words of that link, never a link inside a link.
      const href = enclosingLink(node) === node || enclosingLink(node)?.name === "Autolink" ? source.link(bareAddress(text.slice(node.from, node.to))) : null;
      const address = words(node.from, node.to, source, false);
      if (href) return <WebLink key={key} href={href}>{address}</WebLink>;
      return (
        <span key={key} data-markdown-url="true">
          {address}
        </span>
      );
    }
    case "TaskMarker":
      // It stands where the item's mark would.
      return <TaskBox key={key} done={/x/i.test(text.slice(node.from, node.to))} />;
    case "HardBreak":
      return <br key={key} />;
    case "Escape":
      return <Fragment key={key}>{words(node.from + 1, node.to, source, false)}</Fragment>;
    case "HTMLTag":
      // A row has no other line break.
      return source.cell && /^<br\s*\/?>$/i.test(text.slice(node.from, node.to)) ? <br key={key} /> : text.slice(node.from, node.to);
    default:
      // An entity: as written.
      return text.slice(node.from, node.to);
  }
}

/** A task's box, which only says whether it is done: the words are the agent's, not the reader's to change. */
function TaskBox({ done }: { done: boolean }) {
  const { t } = useInterfaceTranslation();
  return <Checkbox checked={done} aria-readonly="true" tabIndex={-1} aria-label={t(done ? "documents.completedTask" : "documents.openTask")} className="pointer-events-none -ml-lg mr-xxs align-middle" />;
}

/** A heading without the space after its `#` or the line before its underline. */
function trimmed(parts: ReactNode[]): ReactNode[] {
  const first = parts[0];
  if (typeof first === "string") parts[0] = first.trimStart();
  const end = parts.length - 1;
  const last = parts[end];
  if (typeof last === "string") parts[end] = last.trimEnd();
  return parts;
}

// --- the HTML a pull request body may draw ---------------------------------

/** The tags drawn, each with the attributes it may carry; anything else stays as its text. */
const ALLOWED: Record<string, readonly string[]> = {
  details: ["open"],
  summary: [],
  img: ["src", "alt", "width", "height", "title"],
  br: [],
  p: [],
  b: [],
  strong: [],
  i: [],
  em: [],
  code: [],
  kbd: [],
  sub: [],
  sup: [],
  a: ["href", "title"],
};
const VOID = new Set(["img", "br"]);
const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", "#39": "'" };

type Tag = { name: string; close: boolean; attrs: Record<string, string> };

/** The most elements open at once; a deeper opening tag stays as its text, so a body cannot nest without bound. */
const MAX_OPEN = 32;

function parsedAddress(raw: string): URL | null {
  try {
    return new URL(raw.trim());
  } catch {
    return null;
  }
}

/**
 * The page an address names, when it is an https one, or an http page or a `mailto:` address outside the apps; never a
 * script, a file or a relative path. The apps hand only https addresses to the system, so there any other link is no
 * link rather than one that does nothing.
 */
function webAddress(raw: string): string | null {
  const url = parsedAddress(raw);
  return url && (url.protocol === "https:" || ((url.protocol === "http:" || url.protocol === "mailto:") && !appHost())) ? url.href : null;
}

/**
 * A picture's address, which the card loads by itself as it opens: https on a
 * public host only, so a body cannot make the operator's machine ask this
 * computer or its network for anything. The parser has already turned a
 * number-spelled address into dotted form. A public name that resolves to a
 * private address is past what a name can tell.
 */
function imageAddress(raw: string): string | null {
  const url = parsedAddress(raw);
  return url && url.protocol === "https:" && !privateHost(url.hostname) ? url.href : null;
}

function privateHost(hostname: string): boolean {
  // A trailing dot names the same host (`localhost.`), so it is read without one.
  const name = hostname.replace(/\.+$/, "").replace(/^\[|\]$/g, "").toLowerCase();
  if (name === "localhost" || /\.(localhost|local|internal|lan|home)$/.test(name)) return true;
  if (name.includes(":")) return name === "::" || name === "::1" || /^(fc|fd|fe8|fe9|fea|feb)/.test(name) || name.startsWith("::ffff:");
  const v4 = /^(\d+)\.(\d+)\.\d+\.\d+$/.exec(name);
  if (!v4) return !name.includes(".");
  const a = Number(v4[1]);
  const b = Number(v4[2]);
  return a === 0 || a === 10 || a === 127 || (a === 100 && b >= 64 && b <= 127) || (a === 169 && b === 254) || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168);
}

/** One tag read against the allow-list, or null when it stays text: an unknown tag, an attribute it may not carry, an address that is not the web's. */
function readTag(raw: string, link: LinkRule): Tag | null {
  const match = /^<\s*(\/)?\s*([a-zA-Z][a-zA-Z0-9]*)([^>]*?)\s*\/?\s*>$/.exec(raw);
  if (!match) return null;
  const name = match[2]!.toLowerCase();
  const allowed = Object.hasOwn(ALLOWED, name) ? ALLOWED[name] : undefined;
  if (!allowed) return null;
  const close = match[1] === "/";
  const attrs: Record<string, string> = {};
  const rest = match[3] ?? "";
  if (close) return rest.trim() ? null : { name, close, attrs };
  const pattern = /\s*([^\s"'>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/gy;
  let read = 0;
  for (let found = pattern.exec(rest); found && found[0]; found = pattern.exec(rest)) {
    read = pattern.lastIndex;
    const attr = found[1]!.toLowerCase();
    if (!allowed.includes(attr)) return null;
    const value = (found[2] ?? found[3] ?? found[4] ?? "").replace(/&(amp|lt|gt|quot|apos|#39);/g, (_, entity: string) => ENTITIES[entity]!);
    if (attr === "src" || attr === "href") {
      const address = (attr === "src" ? imageAddress : link)(value);
      if (!address) return null;
      attrs[attr] = address;
    } else if (attr === "width" || attr === "height") {
      if (!/^\d{1,4}$/.test(value)) return null;
      attrs[attr] = value;
    } else attrs[attr] = value;
  }
  if (rest.slice(read).trim()) return null;
  if (name === "img" && !attrs.src) return null;
  if (name === "a" && !attrs.href) return null;
  return { name, close, attrs };
}

/** An HTML run's pieces: comments, tags and the text between them. */
function htmlPieces(raw: string): string[] {
  return raw.split(/(<!--[\s\S]*?(?:-->|$)|<\/?[a-zA-Z][^<>]*>)/).filter((piece) => piece !== "");
}

type Frame = { tag: Tag | null; children: ReactNode[] };

/**
 * Builds elements from a run where tags open and close around other parts:
 * an opening tag starts a frame, its closing tag ends the nearest frame of the
 * same name (and any left open inside it), and whatever is still open at the
 * end closes there. A closing tag with nothing to close stays as its text.
 */
class HtmlTree {
  private stack: Frame[] = [{ tag: null, children: [] }];
  private next = 0;

  constructor(private readonly link: LinkRule) {}

  key(): number {
    this.next += 1;
    return this.next;
  }

  add(part: ReactNode): void {
    if (part === null || part === "") return;
    this.stack.at(-1)!.children.push(part);
  }

  /** A run of raw HTML: from an HTML block (`block`, whose text between tags is layout when blank) or one inline tag. */
  html(raw: string, block: boolean): void {
    for (const piece of htmlPieces(raw)) {
      if (piece.startsWith("<!--")) continue;
      const tag = piece.startsWith("<") ? readTag(piece, this.link) : null;
      if (!tag) {
        // An HTML block's text is not Markdown: its line breaks and indents are layout, as GitHub draws them.
        const words = block && !piece.startsWith("<") ? piece.replace(/\s+/g, " ") : piece;
        if (words.trim()) this.add(words);
        continue;
      }
      if (VOID.has(tag.name)) {
        if (!tag.close) this.add(element(tag, [], this.key()));
        continue;
      }
      if (!tag.close) {
        if (this.stack.length > MAX_OPEN) this.add(piece);
        else this.stack.push({ tag, children: [] });
        continue;
      }
      let at = this.stack.length - 1;
      while (at > 0 && this.stack[at]!.tag?.name !== tag.name) at -= 1;
      if (at < 1) this.add(piece);
      else while (this.stack.length > at) this.pop();
    }
  }

  done(): ReactNode[] {
    while (this.stack.length > 1) this.pop();
    return this.stack[0]!.children;
  }

  private pop(): void {
    const frame = this.stack.pop()!;
    this.add(element(frame.tag!, frame.children, this.key()));
  }
}

function element(tag: Tag, children: ReactNode[], key: number): ReactNode {
  switch (tag.name) {
    case "details":
      return <details key={key} open={"open" in tag.attrs} className="space-y-sm rounded-md border border-border px-md py-xs" data-markdown-html="details">{children}</details>;
    case "summary":
      return <summary key={key} className="cursor-pointer font-medium" data-markdown-html="summary">{children}</summary>;
    case "img":
      return <Picture key={key} src={tag.attrs.src!} alt={tag.attrs.alt ?? ""} title={tag.attrs.title} width={tag.attrs.width} height={tag.attrs.height} />;
    case "br":
      return <br key={key} />;
    case "p":
      return <p key={key} className="whitespace-pre-line">{children}</p>;
    case "b":
    case "strong":
      return <strong key={key} className="font-semibold">{children}</strong>;
    case "i":
    case "em":
      return <em key={key}>{children}</em>;
    case "code":
      return <code key={key} className={INLINE_CODE}>{children}</code>;
    case "kbd":
      return <kbd key={key} className="rounded-xs border border-border bg-secondary px-xxs font-mono text-micro">{children}</kbd>;
    case "sub":
      return <sub key={key}>{children}</sub>;
    case "sup":
      return <sup key={key}>{children}</sup>;
    case "a":
      return <WebLink key={key} href={tag.attrs.href!} title={tag.attrs.title}>{children}</WebLink>;
    default:
      return null;
  }
}

/**
 * A web link, drawn as the desktop's Live link is (`--file-blue`, underlined): a phone has no hover to reveal it.
 * The operator's words draw theirs with it too (`MarkedWords`, `wordsLinks`).
 * Where the app draws this text (a pull request's body, a turn's answer), a click opens it by the one link rule
 * (`LinkOpenContext`, docs/ui-behavior/terminal.md, Terminal links); the phone has none, and it leaves for its browser.
 */
export function WebLink({ href, title, children }: { href: string; title?: string; children: ReactNode }) {
  const open = useLinkPress(href);
  return (
    <a href={href} title={title} target="_blank" rel="noopener noreferrer" onClick={open} className="text-file-blue underline underline-offset-2" data-markdown-html="a">
      <InLink.Provider value>{children}</InLink.Provider>
    </a>
  );
}

/** Whether the words drawn are a link's, so a picture among them opens that link and is no link of its own. */
const InLink = createContext(false);

/** A press on a link to `href`, opened by the one link rule where the app gives one (`LinkOpenContext`); the phone's own anchor otherwise. */
function useLinkPress(href: string): ((event: MouseEvent<HTMLAnchorElement>) => void) | undefined {
  const opener = useContext(LinkOpenContext);
  return opener ? (event) => { event.preventDefault(); opener.open(href, opener.modifier(event)); } : undefined;
}

/**
 * A picture, which reads its description where it cannot be read (B19). Drawn or as its description, a press opens its
 * own address as a link does, as GitHub's pictures do, so a screenshot in a pull request's body opens large in a View
 * beside it, where a picture this card could not load may load in the page's signed-in session; inside a link it is
 * that link's. The document view's Live text draws its pictures by the same rule (`drawImage`).
 */
function Picture({ src, alt, title, width, height }: { src: string; alt: string; title?: string; width?: string; height?: string }) {
  const [failed, setFailed] = useState(false);
  const inLink = useContext(InLink);
  const open = useLinkPress(src);
  const shown = failed
    ? <span className="text-muted-foreground" data-markdown-html="img-alt">{alt}</span>
    : <img src={src} alt={alt} title={title} width={width} height={height} loading="lazy" referrerPolicy="no-referrer" onError={() => setFailed(true)} className="inline max-w-full rounded-xs" data-markdown-html="img" />;
  if (inLink) return shown;
  return <a href={src} target="_blank" rel="noopener noreferrer" onClick={open} data-markdown-html="img-link">{shown}</a>;
}
