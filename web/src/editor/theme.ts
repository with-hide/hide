// The editor's chrome and syntax colors, taken from the design tokens the
// generated CSS already carries. No hex value is written here: every color is
// a `var(--<token>)`, so a token change moves the editor with the shell
// (`scripts/check-web-tokens.mjs` refuses a literal).

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { Compartment } from "@codemirror/state";
import { EditorView, ViewPlugin } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

// CodeMirror draws a few things of its own (bracket and selection matches, fold
// markers) in a light or a dark variant; which one follows the page theme, so
// every open editor is told when the theme changes and a new one starts on it.
const appearance = new Compartment();
const openEditors = new Set<EditorView>();
const tracked = ViewPlugin.define((view) => {
  openEditors.add(view);
  return { destroy: () => openEditors.delete(view) };
});

function pageIsDark(): boolean {
  return !document.documentElement.classList.contains("light");
}

/** Re-theme every open editor after the page theme changed; content, selection and history stay. */
export function applyEditorTheme() {
  const effects = appearance.reconfigure(EditorView.darkTheme.of(pageIsDark()));
  for (const view of openEditors) view.dispatch({ effects });
}

// The base chrome: on the side panel's card, with a caret, a current line and
// a selection that read against it in either theme, and a search panel in the
// shell's palette. The selection takes the terminal's selection colour, the
// one text selection the shell draws, so it stays apart from the current line.
// Built once, so every editor shares one set of mounted style rules.
const chrome = EditorView.theme(
  {
    "&": {
      color: "var(--foreground)",
      backgroundColor: "var(--card)",
      height: "100%",
    },
    ".cm-content": {
      caretColor: "var(--primary)",
      fontFamily: "var(--font-mono)",
    },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--primary)" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      { backgroundColor: "var(--terminal-selection)" },
    ".cm-activeLine": { backgroundColor: "var(--secondary)" },
    ".cm-gutters": {
      backgroundColor: "var(--card)",
      color: "var(--muted-foreground)",
      border: "none",
    },
    ".cm-activeLineGutter": { backgroundColor: "var(--secondary)", color: "var(--subtle-foreground)" },
    ".cm-panels": { backgroundColor: "var(--card)", color: "var(--foreground)" },
    ".cm-panels.cm-panels-top": { borderBottom: "var(--size-hairline) solid var(--border)" },
    ".cm-searchMatch": { backgroundColor: "var(--secondary)", outline: "var(--size-hairline) solid var(--border)" },
    // The current match lays the hover fill over the match's own, as `fill-hovered` does, and draws a stronger edge.
    ".cm-searchMatch.cm-searchMatch-selected": { backgroundImage: "linear-gradient(var(--accent), var(--accent))", outlineColor: "var(--muted-foreground)" },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "var(--secondary)",
      color: "var(--foreground)",
      border: "var(--size-hairline) solid var(--border)",
    },
    ".cm-textfield": {
      backgroundColor: "var(--background)",
      color: "var(--foreground)",
      border: "var(--size-hairline) solid var(--border)",
    },
    ".cm-tooltip": { backgroundColor: "var(--popover)", border: "none", boxShadow: "var(--elevation-overlay)" },
  },
);

const highlighting = syntaxHighlighting(
  HighlightStyle.define([
    { tag: [t.comment, t.lineComment, t.blockComment], color: "var(--muted-foreground)" },
    { tag: [t.keyword, t.modifier, t.controlKeyword, t.operatorKeyword], color: "var(--file-purple)" },
    { tag: [t.string, t.special(t.string)], color: "var(--file-green)" },
    { tag: [t.number, t.bool, t.null], color: "var(--file-orange)" },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "var(--file-yellow)" },
    { tag: [t.typeName, t.className, t.namespace], color: "var(--file-blue)" },
    { tag: [t.propertyName, t.attributeName], color: "var(--file-blue)" },
    { tag: [t.variableName, t.definition(t.variableName)], color: "var(--foreground)" },
    { tag: [t.tagName], color: "var(--file-orange)" },
    { tag: [t.heading], color: "var(--file-blue)", fontWeight: "bold" },
    { tag: [t.emphasis], fontStyle: "italic" },
    { tag: [t.strong], fontWeight: "bold" },
    { tag: [t.link, t.url], color: "var(--file-blue)", textDecoration: "underline" },
    { tag: [t.invalid], color: "var(--destructive)" },
  ]),
);

/** The editor's theme, starting on the page's current Light or Dark variant. */
export const baseTheme = () => [appearance.of(EditorView.darkTheme.of(pageIsDark())), tracked, chrome, highlighting];

/** The text scale the core holds for the editor (`ui_state.editor_text_scale`). */
export function scaleTheme(scale: number) {
  return EditorView.theme({
    // Markdown Live's headings and frontmatter properties size from their own tokens times this.
    "&": { "--cm-editor-scale": `${scale}` },
    ".cm-content": {
      fontSize: `calc(var(--text-editor-document) * ${scale})`,
      lineHeight: "1.5",
    },
    ".cm-gutters": { fontSize: `calc(var(--text-editor-base) * ${scale})` },
  });
}

const COLUMN_INSET = "max(var(--spacing-none), calc((100% - var(--size-editor-measure) - var(--size-control-sm)) / 2))";

/**
 * A Markdown document in Live reads as a page, not as source: the interface's
 * sans-serif font, a looser line, one centred column (`--size-editor-measure`,
 * the comment gutter beside it) and no current-line band. Source mode keeps
 * the monospaced editor; an issue body (`MarkdownText.tsx`) takes only the
 * drawn styles below.
 */
export const liveDocumentTheme = EditorView.theme({
  "& .cm-scroller": { paddingLeft: COLUMN_INSET, paddingRight: COLUMN_INSET },
  "&.cm-editor .cm-content": {
    fontFamily: "var(--font-sans)",
    lineHeight: "1.75",
    paddingTop: "var(--spacing-lg)",
    paddingBottom: "var(--spacing-xxxl)",
  },
  "&.cm-editor .cm-activeLine": { backgroundColor: "transparent" },
});

/**
 * The frontmatter pane's column (`frontmatterLive.ts`): the body's, moved past
 * the comment gutter the pane does not have, so a key starts where the text does.
 */
export const liveFrontColumn = EditorView.theme({
  "& .cm-scroller": { paddingLeft: `calc(${COLUMN_INSET} + var(--size-control-sm))`, paddingRight: COLUMN_INSET },
});

const heading = (level: number, lineHeight: string, spaceAbove: string) => ({
  fontSize: `calc(var(--text-editor-heading-${level}) * var(--cm-editor-scale, 1))`,
  fontWeight: level === 1 ? "700" : "600",
  lineHeight,
  paddingTop: spaceAbove,
  color: "var(--foreground)",
});

/**
 * Markdown Live's drawn styles (PRD B6): the block and inline classes the plan
 * emits. Headings take the text colour and are told apart by size and weight;
 * their sizes are the editor heading tokens times the editor's text scale. A
 * hidden fence line collapses to no height.
 */
export const liveTheme = EditorView.theme({
  ".cm-md-heading-1": { ...heading(1, "1.35", "var(--spacing-sm)"), letterSpacing: "-0.01em" },
  ".cm-md-heading-2": {
    ...heading(2, "1.4", "var(--spacing-xl)"),
    paddingBottom: "var(--spacing-xs)",
    borderBottom: "var(--size-hairline) solid var(--border)",
  },
  ".cm-md-heading-3": heading(3, "1.4", "var(--spacing-lg)"),
  ".cm-md-heading-4": heading(4, "1.5", "var(--spacing-md)"),
  ".cm-md-heading-5": heading(5, "1.5", "var(--spacing-md)"),
  ".cm-md-heading-6": { ...heading(6, "1.5", "var(--spacing-md)"), color: "var(--subtle-foreground)" },
  // The syntax colours stay with Source; a drawn heading reads in its line's colour.
  "& [class*='cm-md-heading-'] span": { color: "inherit" },
  "& .cm-line .cm-md-link": { color: "var(--file-blue)" },
  // Words in brackets that are no link take none of a link's syntax colour.
  "& .cm-line .cm-md-plain, & .cm-line .cm-md-plain span": { color: "inherit", textDecoration: "none" },
  // Code inside a line draws with `INLINE_CODE` (components/code-block.tsx), the classes the phone uses.
  // A fenced block is one box (Doop N 1 나), drawn across its lines with the tokens `CodeBlock` uses:
  // the head row (`CodeBlockHead`) on the opening fence's line, then the code on the block's ground
  // inside one hairline, with the room and the corners on the first and last code line, never a
  // border per line.
  ".cm-line.cm-md-code-head": {
    padding: "0",
    backgroundColor: "var(--code-block)",
    borderInline: "var(--size-hairline) solid var(--hairline)",
    borderTop: "var(--size-hairline) solid var(--hairline)",
    borderStartStartRadius: "var(--radius-sm)",
    borderStartEndRadius: "var(--radius-sm)",
  },
  // The head row is the line's only content: the caret buffers the editor puts beside a widget would add a line box above and below it.
  ".cm-md-code-head-row": { display: "block" },
  ".cm-line.cm-md-code-head .cm-widgetBuffer": { display: "none" },
  ".cm-line.cm-md-code": {
    fontFamily: "var(--font-mono)",
    fontSize: "calc(var(--code-scale) * 1em)",
    lineHeight: "var(--code-leading)",
    backgroundColor: "var(--code-block)",
    paddingInline: "var(--spacing-md)",
    borderInline: "var(--size-hairline) solid var(--hairline)",
  },
  ".cm-line.cm-md-code-first, .cm-line.cm-md-code-only": { paddingTop: "var(--spacing-sm)" },
  ".cm-line.cm-md-code-last, .cm-line.cm-md-code-only": { borderBottom: "var(--size-hairline) solid var(--hairline)", borderEndStartRadius: "var(--radius-sm)", borderEndEndRadius: "var(--radius-sm)", paddingBottom: "var(--spacing-sm)" },
  ".cm-md-link": { textDecoration: "underline" },
  // A read-only text opens a link on a plain click; an editor's click places the caret, so its pointer stays the text's.
  ".cm-md-link-opens": { cursor: "pointer" },
  ".cm-md-hidden-line": { display: "none" },
  ".cm-md-quote": {
    borderLeft: "var(--size-editor-quote-rule) solid var(--border)",
    paddingLeft: "var(--spacing-sm)",
    color: "var(--subtle-foreground)",
  },
  ".cm-md-bullet": { color: "var(--subtle-foreground)" },
  // A read-only text's list item (`listItem`): its mark one width, the line indented by its depth and that width, and its first
  // line pulled back by the mark, so a wrapped line starts under the words; the step is an HTML list's indent.
  // The depth defaults to a top-level item; each item's line sets its own inline. The step is 1.5em unless the text's
  // container narrows it (`--md-list-step`, a phone message's, `ThreadMessage`).
  ".cm-line.cm-md-list": { "--md-list-depth": "0", paddingLeft: "calc((var(--md-list-depth) + 1) * var(--md-list-step, 1.5em))", textIndent: "calc(-1 * var(--md-list-step, 1.5em))" },
  ".cm-md-list-mark": { display: "inline-block", width: "var(--md-list-step, 1.5em)", textIndent: "0" },
  ".cm-md-checkbox": { verticalAlign: "middle" },
  // Drawn HTML and images. The page's reset makes an image a block and strips
  // list and table styling, so each of those is put back to what HTML means.
  // The editor keeps a text's newlines (`pre-wrap`); HTML collapses them.
  ".cm-md-html": { fontFamily: "var(--font-sans)", lineHeight: "1.5", whiteSpace: "normal" },
  ".cm-md-html pre": { whiteSpace: "pre-wrap" },
  ".cm-md-html-block": { display: "block" },
  ".cm-md-html img": { display: "inline-block", maxWidth: "100%", height: "auto", verticalAlign: "middle" },
  ".cm-md-html a[href]": { color: "var(--file-blue)", textDecoration: "underline" },
  ".cm-md-html p, .cm-md-html ul, .cm-md-html ol, .cm-md-html table, .cm-md-html blockquote, .cm-md-html pre": { margin: "0 0 var(--spacing-sm)" },
  ".cm-md-html h1": { fontSize: "var(--text-editor-heading-1)", fontWeight: "600", lineHeight: "1.3", margin: "0 0 var(--spacing-sm)" },
  ".cm-md-html h2": { fontSize: "var(--text-editor-heading-2)", fontWeight: "600", lineHeight: "1.3", margin: "0 0 var(--spacing-sm)" },
  ".cm-md-html h3": { fontSize: "var(--text-editor-heading-3)", fontWeight: "600", lineHeight: "1.3", margin: "0 0 var(--spacing-sm)" },
  ".cm-md-html h4, .cm-md-html h5, .cm-md-html h6": { fontSize: "var(--text-editor-heading-4)", fontWeight: "600", lineHeight: "1.4", margin: "0 0 var(--spacing-sm)" },
  ".cm-md-html ul": { listStyle: "disc", paddingLeft: "1.5em" },
  ".cm-md-html ol": { listStyle: "decimal", paddingLeft: "1.5em" },
  ".cm-md-html blockquote": { borderLeft: "var(--size-editor-quote-rule) solid var(--border)", paddingLeft: "var(--spacing-sm)", color: "var(--subtle-foreground)" },
  ".cm-md-html code, .cm-md-html kbd, .cm-md-html pre": { fontFamily: "var(--font-mono)", backgroundColor: "var(--secondary)" },
  ".cm-md-html hr": { border: "0", borderTop: "var(--size-hairline) solid var(--border)", margin: "var(--spacing-sm) 0" },
  ".cm-md-html table": { borderCollapse: "collapse" },
  ".cm-md-html th, .cm-md-html td": { border: "var(--size-hairline) solid var(--border)", padding: "0 var(--spacing-sm)" },
  ".cm-md-html summary": { cursor: "pointer" },
  // An image that did not load: its alt text, muted and small, nothing else.
  ".cm-md-alt": { color: "var(--muted-foreground)", fontSize: "var(--text-caption)" },
  ".cm-md-alt[data-state='loading']": { display: "none" },
  // A table, drawn by the phone's renderer: the page's prose at a reading
  // leading, with links in the document's link colour and code at the size
  // inline code has outside a table.
  ".cm-md-table": { display: "block", padding: "var(--spacing-xs) 0", fontFamily: "var(--font-sans)", lineHeight: "1.5", whiteSpace: "normal" },
  ".cm-md-table a[href]": { color: "var(--file-blue)", textDecoration: "underline" },
  ".cm-md-table code": { fontSize: "calc(var(--code-scale) * 1em)" },
  // A Mermaid diagram: centred in the column and never wider than it; it
  // takes no room until it is drawn, and one that is not shows its source as
  // a code block would.
  ".cm-md-mermaid": { display: "block", textAlign: "center", padding: "var(--spacing-sm) 0", fontFamily: "var(--font-sans)", whiteSpace: "normal" },
  ".cm-md-mermaid[data-state='loading']": { display: "none" },
  ".cm-md-mermaid[data-state='failed']": { textAlign: "left" },
  ".cm-md-mermaid svg": { display: "inline-block" },
  ".cm-md-mermaid-source": {
    margin: "var(--spacing-xxs) 0 0",
    padding: "var(--spacing-xs) var(--spacing-sm)",
    whiteSpace: "pre-wrap",
    fontFamily: "var(--font-mono)",
    fontSize: "calc(var(--code-scale) * 1em)",
    lineHeight: "var(--code-leading)",
    backgroundColor: "var(--code-block)",
  },
});
