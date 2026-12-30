// The Markdown Live plugin (PRD B6, D-07): it turns the pure plan into
// CodeMirror decorations, so the source stays the document while the drawn
// text carries the styles and hides the markup. Recomputing is whole-document
// per edit, which is why Live is off above the byte limit.
//
// The decorations live in a state field, not a view plugin, because an HTML
// block is drawn as a block widget and CodeMirror takes block decorations
// only from state.

import { syntaxTree } from "@codemirror/language";
import { StateField, type EditorState, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet } from "@codemirror/view";
import { createElement, Fragment, useLayoutEffect, type ReactElement, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import type { FileSource } from "../fileBytes";
import { translate } from "../i18n/client";
import { holdsCommandKey } from "../host";
import { useShellStore } from "../store";
import { hasVisibleHtml, imageTarget, liveLinkAddress, resolveInCheckout, sanitizeHtml, type ImageBase } from "./liveHtml";
import { LiveImages, readImageFile } from "./liveImages";
import { enclosingLink, linkDefinitions, linkHref, LIST_BULLETS, markdownLivePlan, MARKDOWN_LIVE_BYTE_LIMIT } from "./markdownLive";
import { drawMermaid, showMermaidSvg, watchPalette } from "../markdownMermaid";
import { renderMarkdown, type InlinePart } from "../mobile/markdown";
import { CodeBlockHead, INLINE_CODE } from "../components/code-block";
import { CopyWords } from "../components/copy-words";
import type { CopyText } from "../components/human-turn-copy";

/**
 * What a Live text can reach outside itself: where its relative paths start
 * (null for a text that is not a file, such as an issue body) and what
 * opening a link does. A web address goes to the app's one link opener
 * (`actions.openLink`), with `external` the modifier that pressed it.
 */
export type LiveFiles = {
  base: () => (ImageBase & { source: FileSource }) | null;
  openUrl: (url: string, external: boolean) => void;
  openPath: (path: string) => void;
};

const NO_PARTS: readonly InlinePart[] = [];

/** How long an image may stay pending before it falls back to its alt text. */
const IMAGE_TIMEOUT_MS = 8_000;

/**
 * What a widget draws with: the view's image cache, the files it may name, the parts its words carry, the clipboard a
 * code block's `복사` writes to, and whether a plain click opens a link (a read-only text, `clickOpens`).
 */
type Drawing = { images: LiveImages; files: LiveFiles; parts: readonly InlinePart[]; copy: CopyText | undefined; plainClick: boolean };

class BulletWidget extends WidgetType {
  toDOM(): HTMLElement {
    const span = document.createElement("span");
    span.className = "cm-md-bullet";
    span.textContent = "•";
    return span;
  }
  eq(): boolean {
    return true;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

/** A list item's mark, one width for every item, so the line can hang its wrapped words under its first. */
class ListMarkWidget extends WidgetType {
  constructor(readonly mark: string) {
    super();
  }
  toDOM(): HTMLElement {
    const span = document.createElement("span");
    span.className = (LIST_BULLETS as readonly string[]).includes(this.mark) ? "cm-md-list-mark cm-md-bullet" : "cm-md-list-mark";
    span.textContent = this.mark;
    return span;
  }
  eq(other: ListMarkWidget): boolean {
    return other.mark === this.mark;
  }
}

class CheckboxWidget extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly from: number,
    readonly to: number,
  ) {
    super();
  }
  eq(other: CheckboxWidget): boolean {
    return other.checked === this.checked && other.from === this.from;
  }
  toDOM(view: EditorView): HTMLElement {
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = this.checked;
    input.className = "cm-md-checkbox";
    input.setAttribute("aria-label", translate(this.checked ? "documents.completedTask" : "documents.openTask"));
    input.addEventListener("mousedown", (event) => event.preventDefault());
    input.addEventListener("click", (event) => {
      event.preventDefault();
      view.dispatch({
        changes: { from: this.from, to: this.to, insert: this.checked ? "[ ]" : "[x]" },
        // The toggle is an operator edit like a keystroke, so the draft event
        // reaches the core and the tab turns dirty.
        userEvent: "input",
      });
    });
    return input;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

/**
 * One image: shown once its address is decided and its bytes are in, and as its alt text in the smallest muted form when
 * it is refused or fails. Drawn or as its alt text, a picture from the web or from a file of the checkout is a link to
 * that address, as a pull request's body draws a picture, unless it stands in a link (`inLink`, an `<a>` around it), so
 * a press opens it as a link's does (`followLinks`); one that names its own bytes (`data:`) is none.
 */
function drawImage(img: HTMLImageElement, src: string, drawing: Drawing, view: EditorView, inLink = false): void {
  const base = drawing.files.base();
  const target = imageTarget(src, base);
  const alt = img.getAttribute("alt") ?? "";
  const name = src.split(/[?#]/)[0]?.split("/").pop() ?? "";
  const fallback = document.createElement("span");
  fallback.className = "cm-md-alt";
  fallback.dataset.state = "loading";
  fallback.textContent = alt || name;
  const fail = () => {
    fallback.dataset.state = "failed";
    view.requestMeasure();
  };
  const linked = !inLink && !img.closest("a") && (target.kind === "remote" || target.kind === "file");
  const link = linked ? pictureLink(src.trim(), drawing) : null;
  img.replaceWith(link ?? fallback);
  link?.append(fallback);
  if (target.kind === "refused") {
    fail();
    return;
  }
  img.addEventListener(
    "load",
    () => {
      fallback.replaceWith(img);
      view.requestMeasure();
    },
    { once: true },
  );
  img.addEventListener("error", fail, { once: true });
  // An address that neither answers nor refuses (offline behind a proxy) ends
  // in its alt text too, and the request is cancelled.
  const giveUp = window.setTimeout(() => {
    if (img.complete && img.naturalWidth > 0) return;
    img.removeAttribute("src");
    fail();
  }, IMAGE_TIMEOUT_MS);
  img.addEventListener("load", () => window.clearTimeout(giveUp), { once: true });
  img.addEventListener("error", () => window.clearTimeout(giveUp), { once: true });
  img.referrerPolicy = "no-referrer";
  img.decoding = "async";
  void drawing.images.load(target, base?.source ?? null).then((url) => {
    if (url === null) fail();
    else img.src = url;
  });
}

/** Whether `openLink` reaches something for `href`: a web or mail address, or a file inside the checkout a text has. */
function opens(href: string | null, files: LiveFiles): boolean {
  if (href === null || href === "" || href.startsWith("#")) return false;
  if (/^(?:https?|mailto):/i.test(href)) return true;
  const base = files.base();
  return base !== null && resolveInCheckout(href, base) !== null;
}

/**
 * A link's target: http(s) and mailto to the app's link opener, with
 * `external` the modifier (⌘ on macOS, Ctrl elsewhere), a relative file
 * inside the checkout as a tab, anything else a diagnostic. An editor opens it
 * on a modifier-click, a plain click placing the caret; a read-only text on a
 * plain click too (`clickOpens`).
 */
function openLink(href: string, files: LiveFiles, external: boolean): void {
  if (href === "" || href.startsWith("#")) return;
  if (/^(?:https?|mailto):/i.test(href)) {
    files.openUrl(href, external);
    return;
  }
  const base = files.base();
  const path = base ? resolveInCheckout(href, base) : null;
  if (path === null) {
    useShellStore.getState().noteDiagnostic(`markdown live: link ${href} is not inside the checkout`);
    return;
  }
  files.openPath(path);
}

/** The link a picture is to its own address; a read-only text gives it the hand a link that opens there has. */
function pictureLink(href: string, drawing: Drawing): HTMLAnchorElement {
  const link = document.createElement("a");
  link.className = drawing.plainClick ? "cm-md-picture cm-md-link-opens" : "cm-md-picture";
  link.setAttribute("href", href);
  return link;
}

/**
 * The links a drawn widget holds (an HTML block's, a picture's) open as a text's do: on a modifier-press before the editor
 * sees it, so the caret stays and the source does not open, and in a read-only text on a plain click too; every other
 * press is the editor's, which places the caret and shows the source. A link never navigates the page itself, whichever
 * button pressed it.
 */
function followLinks(root: HTMLElement, drawing: Drawing, view: EditorView): void {
  const anchorOf = (event: Event) => (event.target instanceof Element ? event.target.closest("a") : null);
  root.addEventListener("mousedown", (event) => {
    const anchor = anchorOf(event);
    if (!anchor || !holdsCommandKey(event)) return;
    event.preventDefault();
    event.stopPropagation();
    openLink(anchor.getAttribute("href") ?? "", drawing.files, true);
  });
  for (const type of ["click", "auxclick"]) {
    root.addEventListener(type, (event) => {
      const anchor = anchorOf(event);
      if (anchor) anchorClick(event as MouseEvent, anchor, drawing, view);
    });
  }
}

/** Sanitized HTML, drawn as a block (a whole HTML block) or inline (one `<img>` tag). */
class HtmlWidget extends WidgetType {
  constructor(
    readonly html: string,
    readonly block: boolean,
    readonly key: string,
    private readonly drawing: Drawing,
    /** An `<img>` tag in a Markdown link's words, which opens that link. */
    readonly inLink = false,
  ) {
    super();
  }
  eq(other: HtmlWidget): boolean {
    return other.html === this.html && other.block === this.block && other.key === this.key && other.inLink === this.inLink;
  }
  toDOM(view: EditorView): HTMLElement {
    const root: HTMLElement = document.createElement(this.block ? "div" : "span");
    root.className = this.block ? "cm-md-html cm-md-html-block" : "cm-md-html";
    const clean = sanitizeHtml(this.html);
    // The plan only draws a block that has something to show.
    if (!clean) return root;
    root.append(clean.fragment);
    for (const { element, src } of clean.images) drawImage(element, src, this.drawing, view, this.inLink);
    followLinks(root, this.drawing, view);
    return root;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

/** A Markdown image `![alt](src "title")`. */
class ImageWidget extends WidgetType {
  constructor(
    readonly src: string,
    readonly alt: string,
    readonly title: string | undefined,
    readonly key: string,
    private readonly drawing: Drawing,
    /** It stands in a Markdown link's words, which it then opens. */
    readonly inLink = false,
  ) {
    super();
  }
  eq(other: ImageWidget): boolean {
    return other.src === this.src && other.alt === this.alt && other.title === this.title && other.key === this.key && other.inLink === this.inLink;
  }
  toDOM(view: EditorView): HTMLElement {
    const root = document.createElement("span");
    root.className = "cm-md-html";
    const img = document.createElement("img");
    img.alt = this.alt;
    if (this.title) img.title = this.title;
    root.append(img);
    drawImage(img, this.src, this.drawing, view, this.inLink);
    followLinks(root, this.drawing, view);
    return root;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

/** What each drawn diagram must let go of when CodeMirror drops its DOM. */
const diagramWatches = new WeakMap<HTMLElement, () => void>();

/**
 * A fenced `mermaid` block drawn as its diagram. It takes no room until the
 * picture is in; a source Mermaid cannot read shows as code under one muted
 * line saying why, so the operator sees what to fix, and a press on either
 * shows the source.
 */
class MermaidWidget extends WidgetType {
  constructor(readonly source: string) {
    super();
  }
  eq(other: MermaidWidget): boolean {
    return other.source === this.source;
  }
  toDOM(view: EditorView): HTMLElement {
    const root = document.createElement("div");
    root.className = "cm-md-mermaid";
    let current = 0;
    const draw = () => {
      const attempt = ++current;
      void drawMermaid(this.source).then((drawing) => {
        if (attempt !== current) return;
        if (drawing.kind === "svg") {
          root.dataset.state = "drawn";
          showMermaidSvg(root, drawing.svg);
        } else {
          root.dataset.state = "failed";
          const reason = document.createElement("div");
          reason.className = "cm-md-alt";
          reason.dataset.state = "failed";
          reason.textContent = translate("documents.mermaidUnavailable", { reason: drawing.reason });
          const code = document.createElement("pre");
          code.className = "cm-md-mermaid-source";
          code.textContent = this.source;
          root.replaceChildren(reason, code);
          useShellStore.getState().noteDiagnostic(`markdown live: mermaid diagram not drawn: ${drawing.reason}`);
        }
        view.requestMeasure();
      });
    };
    root.dataset.state = "loading";
    draw();
    diagramWatches.set(root, watchPalette(draw));
    // A press on a picture has no text position under it, and CodeMirror
    // would put the caret after the block; the diagram puts it at its own
    // start, which shows its source.
    root.addEventListener("mousedown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      view.dispatch({ selection: { anchor: view.posAtDOM(root) }, userEvent: "select.pointer" });
      view.focus();
    });
    return root;
  }
  destroy(dom: HTMLElement): void {
    diagramWatches.get(dom)?.();
    diagramWatches.delete(dom);
  }
  ignoreEvent(event: Event): boolean {
    return event.type === "mousedown";
  }
}

/** Each drawn table's and code head's React root, unmounted after the editor lets it go, since that can happen while React commits. */
const tableRoots = new WeakMap<HTMLElement, Root>();

/** Runs `drawn` once React has put the table in the page, so the editor measures the height it takes. */
function Drawn({ drawn, children }: { drawn: () => void; children: ReactNode }): ReactElement {
  useLayoutEffect(drawn, [drawn]);
  return createElement(Fragment, null, children);
}

/**
 * A top-level GFM table drawn by the renderer the phone and the pull request
 * card use (`mobile/markdown.tsx`, its HTML on), read-only. Its links keep
 * Live's addresses, a relative file among them, and open like a drawn HTML
 * block's (a modifier-click, and a plain click in a read-only text), never
 * navigating the page; any other press puts the caret at the table's start,
 * which shows its source.
 */
class TableWidget extends WidgetType {
  constructor(
    readonly source: string,
    private readonly drawing: Drawing,
  ) {
    super();
  }
  eq(other: TableWidget): boolean {
    return other.source === this.source && other.drawing.parts === this.drawing.parts;
  }
  toDOM(view: EditorView): HTMLElement {
    const root = document.createElement("div");
    root.className = "cm-md-table";
    const react = createRoot(root);
    react.render(this.content(view));
    tableRoots.set(root, react);
    // A picture in a cell changes the table's height when it arrives or gives up.
    for (const type of ["load", "error"]) root.addEventListener(type, () => view.requestMeasure(), true);
    const anchorOf = (event: Event) => (event.target instanceof Element ? event.target.closest("a") : null);
    root.addEventListener("mousedown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      const anchor = anchorOf(event);
      if (anchor && holdsCommandKey(event)) {
        openLink(anchor.getAttribute("href") ?? "", this.drawing.files, true);
        return;
      }
      view.dispatch({ selection: { anchor: view.posAtDOM(root) }, userEvent: "select.pointer" });
      view.focus();
    });
    for (const type of ["click", "auxclick"]) {
      root.addEventListener(type, (event) => {
        const anchor = anchorOf(event);
        if (anchor) anchorClick(event as MouseEvent, anchor, this.drawing, view);
      });
    }
    return root;
  }
  updateDOM(dom: HTMLElement, view: EditorView): boolean {
    const react = tableRoots.get(dom);
    if (!react) return false;
    react.render(this.content(view));
    return true;
  }
  private content(view: EditorView): ReactElement {
    return createElement(Drawn, { drawn: () => view.requestMeasure(), children: renderMarkdown(this.source, { html: true, link: (raw) => this.address(raw), parts: this.drawing.parts }) });
  }
  /** A cell's link keeps Live's address, a relative file among them; a read-only text keeps only one it can open (`opens`). */
  private address(raw: string): string | null {
    const href = liveLinkAddress(raw);
    return href !== null && (!this.drawing.plainClick || opens(href, this.drawing.files)) ? href : null;
  }
  destroy(dom: HTMLElement): void {
    const react = tableRoots.get(dom);
    tableRoots.delete(dom);
    if (react) queueMicrotask(() => react.unmount());
  }
  ignoreEvent(event: Event): boolean {
    return event.type === "mousedown";
  }
}

/**
 * A fenced code block's head row on its opening fence's line (Doop N 1 나):
 * the language and `복사`, drawn by the part Desk's answers use. `복사` copies
 * the block's code; any other press puts the caret on the fence, which shows
 * the block's source.
 */
class CodeHeadWidget extends WidgetType {
  constructor(
    readonly language: string | null,
    readonly code: string,
    private readonly copy: CopyText | undefined,
  ) {
    super();
  }
  eq(other: CodeHeadWidget): boolean {
    return other.language === this.language && other.code === this.code && other.copy === this.copy;
  }
  toDOM(view: EditorView): HTMLElement {
    const root = document.createElement("span");
    root.className = "cm-md-code-head-row";
    const react = createRoot(root);
    react.render(this.head());
    tableRoots.set(root, react);
    root.addEventListener("mousedown", (event) => {
      if (event.button !== 0 || (event.target instanceof Element && event.target.closest("[data-copy-words]"))) return;
      event.preventDefault();
      view.dispatch({ selection: { anchor: view.posAtDOM(root) }, userEvent: "select.pointer" });
      view.focus();
    });
    return root;
  }
  destroy(dom: HTMLElement): void {
    const react = tableRoots.get(dom);
    tableRoots.delete(dom);
    if (react) queueMicrotask(() => react.unmount());
  }
  updateDOM(dom: HTMLElement): boolean {
    const react = tableRoots.get(dom);
    if (!react) return false;
    react.render(this.head());
    return true;
  }
  private head(): ReactElement {
    const action = this.copy ? createElement(CopyWords, { text: this.code, what: "code block", copy: this.copy, quiet: true }) : undefined;
    return createElement(CodeBlockHead, { language: this.language, action });
  }
  ignoreEvent(): boolean {
    return true;
  }
}

/**
 * Whether the operator has moved the caret or edited in this view. A file
 * opens with the caret at 0, which the operator did not put there, so a drawn
 * block or image waits for the first move before a selection shows its source.
 */
const engaged = StateField.define<boolean>({
  create: () => false,
  update(value, tr) {
    if (value) return true;
    return ["select", "input", "delete", "move", "undo", "redo"].some((event) => tr.isUserEvent(event));
  },
});

/**
 * A link's words; in a read-only text a plain click opens it, so the pointer over it is a hand, and a screen
 * reader reads it as a link named by its words, whose activation (a click with no press, `clickOpens`) opens it.
 * It is no tab stop: a focusable span takes the press that starts a drag-selection of the words around it.
 */
const LINK = Decoration.mark({ class: "cm-md-link" });
const OPENING_LINK = Decoration.mark({ class: "cm-md-link cm-md-link-opens", attributes: { role: "link" } });
/** Words in brackets that are no link, or a link a read-only text has nothing to open for: its line's colour. */
const PLAIN = Decoration.mark({ class: "cm-md-plain" });

/** How far a press may move before its release, in CSS pixels, and still be a click rather than a drag. */
const CLICK_SLOP_PX = 4;

/**
 * Where the last press in each view went down (`clickOpens`), kept by the
 * view rather than by a drawing, so a widget an earlier configuration drew
 * reads the same press.
 */
const presses = new WeakMap<EditorView, { x: number; y: number; touch: boolean }>();

/**
 * Whether a click opens the link under it in a read-only text: the primary
 * button's single click (or a finger's tap, however its taps counted) with no
 * modifier (a modifier-press opened it already) whose press stayed put, so a drag, wherever it began and whatever the
 * selection did on its release, the second click of a double-click and a
 * click that extends a selection open nothing. A press that stayed put is a
 * click even inside words still selected, which the browser lets go only
 * after the click. A click the keyboard makes (detail 0) has no press and
 * opens.
 */
function clickOpens(event: MouseEvent, view: EditorView): boolean {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return false;
  if (event.detail === 0) return true;
  const press = presses.get(view);
  // A finger's taps count up as a mouse's clicks do, so a tap soon after another (opening the screen, scrolling to the
  // link) reaches here as a second click; a tap selects no word, so only a mouse's second click is not a press to open.
  if (event.detail > 1 && press?.touch !== true) return false;
  return press !== undefined && Math.hypot(event.clientX - press.x, event.clientY - press.y) <= CLICK_SLOP_PX;
}

/** A click on a drawn link (an HTML block's or a table cell's): it never navigates the page, and a read-only text opens it (`clickOpens`). */
function anchorClick(event: MouseEvent, anchor: Element, drawing: Drawing, view: EditorView): void {
  event.preventDefault();
  if (drawing.plainClick && clickOpens(event, view)) openLink(anchor.getAttribute("href") ?? "", drawing.files, false);
}

/** What the link at `pos` opens (`enclosingLink`, `linkHref`); null where no link stands. */
function addressAt(state: EditorState, pos: number): string | null {
  const link = enclosingLink(syntaxTree(state).resolveInner(pos, 1));
  return link ? linkHref(link, state.doc, linkDefinitions(syntaxTree(state), state.doc)) : null;
}

/** No selection anywhere in the document, so no mark is revealed. */
const NOWHERE = { from: -1, to: -1 };

function build(state: EditorState, reveal: boolean, drawing: Drawing): DecorationSet {
  const doc = state.doc;
  if (doc.length > MARKDOWN_LIVE_BYTE_LIMIT) return Decoration.none;
  // Only a read-only text asks where its links go as it is drawn.
  const definitions = reveal ? new Map<string, string>() : linkDefinitions(syntaxTree(state), doc);
  const plan = markdownLivePlan(syntaxTree(state), doc, reveal ? state.selection.main : NOWHERE, state.field(engaged, false) === true);
  const ranges: Range<Decoration>[] = [];
  const base = drawing.files.base();
  // The widgets of a different document or checkout are not the same drawing.
  const key = base ? `${base.docPath}|${base.root}|${base.source?.device ?? ""}` : "";
  for (const range of plan) {
    switch (range.kind) {
      case "hide":
        ranges.push(Decoration.replace({}).range(range.from, range.to));
        break;
      case "autolinkMark":
        // A read-only text draws an autolink as its address alone, as the phone does; the editor keeps `<` and `>`.
        if (!reveal) ranges.push(Decoration.replace({}).range(range.from, range.to));
        break;
      case "bullet":
        // A read-only text draws the bullet as its item's lead (`listItem`).
        if (reveal) ranges.push(Decoration.replace({ widget: new BulletWidget() }).range(range.from, range.to));
        break;
      case "listItem": {
        // The item's wrapped lines hang under its words: its lead takes one mark's width and the line indents by its depth
        // and that width. A task's line says so, and a done one is drawn done. While the caret is on the line the editor
        // keeps the lead as text the caret goes into, in the same box, so the words do not move.
        const task = range.checked === undefined ? "" : range.checked ? " cm-md-task cm-md-task-done" : " cm-md-task";
        ranges.push(Decoration.line({ class: `cm-md-list${task}`, attributes: { style: `--md-list-depth: ${range.depth ?? 0}` } }).range(range.from));
        if (range.shown) ranges.push(Decoration.mark({ class: "cm-md-list-mark" }).range(range.from, range.to));
        else ranges.push(Decoration.replace({ widget: new ListMarkWidget(range.source ?? LIST_BULLETS[0]) }).range(range.from, range.to));
        break;
      }
      case "rule":
        // The `---` gives way to the line it stands for.
        ranges.push(Decoration.line({ class: "cm-md-rule" }).range(range.from));
        ranges.push(Decoration.replace({}).range(range.from, range.to));
        break;
      case "gap":
        ranges.push(Decoration.line({ class: `cm-md-gap cm-md-gap-${range.gap ?? "flow"}` }).range(range.from));
        break;
      case "checkbox":
        ranges.push(
          Decoration.replace({ widget: new CheckboxWidget(range.checked === true, range.from, range.to) }).range(
            range.from,
            range.to,
          ),
        );
        break;
      case "heading":
        ranges.push(Decoration.line({ class: `cm-md-heading-${range.level ?? 1}` }).range(range.from));
        break;
      case "codeHead":
        ranges.push(Decoration.line({ class: "cm-md-code-head" }).range(state.doc.lineAt(range.from).from));
        ranges.push(Decoration.replace({ widget: new CodeHeadWidget(range.language ?? null, range.source ?? "", drawing.copy) }).range(range.from, range.to));
        break;
      case "codeBlock":
        ranges.push(Decoration.line({ class: range.edge ? `cm-md-code cm-md-code-${range.edge}` : "cm-md-code" }).range(range.from));
        break;
      case "fenceLine":
        ranges.push(Decoration.line({ class: "cm-md-hidden-line" }).range(range.from));
        break;
      case "quote":
        ranges.push(Decoration.line({ class: "cm-md-quote" }).range(range.from));
        break;
      case "link": {
        // A read-only text draws a link only where a click opens something; the editor draws every one, its source a press away.
        const link = reveal ? null : enclosingLink(syntaxTree(state).resolveInner(range.from, 1));
        const opening = reveal || (link !== null && opens(linkHref(link, doc, definitions), drawing.files));
        ranges.push((reveal ? LINK : opening ? OPENING_LINK : PLAIN).range(range.from, range.to));
        break;
      }
      case "plain":
        ranges.push(PLAIN.range(range.from, range.to));
        break;
      case "codeInline":
        ranges.push(Decoration.mark({ class: `cm-md-code-inline ${INLINE_CODE}` }).range(range.from, range.to));
        break;
      case "html":
        if (!hasVisibleHtml(range.html ?? "")) break;
        ranges.push(
          Decoration.replace({ widget: new HtmlWidget(range.html ?? "", range.block === true, key, drawing, range.inLink === true), block: range.block === true }).range(
            range.from,
            range.to,
          ),
        );
        break;
      case "mermaid":
        ranges.push(Decoration.replace({ widget: new MermaidWidget(range.source ?? ""), block: true }).range(range.from, range.to));
        break;
      case "table":
        ranges.push(Decoration.replace({ widget: new TableWidget(range.source ?? "", drawing), block: true }).range(range.from, range.to));
        break;
      case "image":
        ranges.push(
          Decoration.replace({ widget: new ImageWidget(range.src ?? "", range.alt ?? "", range.title, key, drawing, range.inLink === true) }).range(range.from, range.to),
        );
        break;
    }
  }
  return Decoration.set(ranges, true);
}

/**
 * `reveal` shows the marks of the lines the selection touches, as an editor
 * does; a read-only text (an issue's body, a conversation) has no caret to
 * edit at, so it never reveals them, and a plain click on a link opens it
 * there, where an editor's places the caret. `files` says where a document's relative images and
 * links start; a text with none loads web images only. `parts` are tokens
 * of the text drawn as parts (a read-only text's chips), which a table's
 * cells, drawn apart from the text's lines, draw too. `copy` is the
 * clipboard a fenced block's head row writes to; without it the head holds
 * no `복사`.
 *
 * The field rebuilds when the document, the selection or the parse changed, so
 * a lazily loaded Markdown language lights the view up as soon as its first
 * tree exists. A widget whose source and base are unchanged keeps its DOM, so
 * an edit outside an HTML block neither redraws it nor reads its images again.
 */
export function markdownLive({ reveal = true, files, parts = NO_PARTS, copy }: { reveal?: boolean; files: LiveFiles; parts?: readonly InlinePart[]; copy?: CopyText }): Extension {
  const drawing: Drawing = { images: new LiveImages(readImageFile, (message) => useShellStore.getState().noteDiagnostic(message)), files, parts, copy, plainClick: !reveal };
  const field = StateField.define<DecorationSet>({
    create: (state) => build(state, reveal, drawing),
    update(value, tr) {
      if (tr.docChanged || tr.selection || tr.state.field(engaged, false) !== tr.startState.field(engaged, false) || syntaxTree(tr.state) !== syntaxTree(tr.startState)) {
        return build(tr.state, reveal, drawing);
      }
      return value;
    },
    provide: (f) => EditorView.decorations.from(f),
  });
  // The image cache lives as long as the view that draws with it.
  const owner = ViewPlugin.define((view) => {
    // A block or image at the top of a file changes height once it is drawn
    // and again when its image arrives, and CodeMirror then keeps the line
    // below it in place by scrolling the first one away. A view that opened
    // at the top stays there until the operator scrolls, moves the caret or
    // types.
    const scroller = view.scrollDOM;
    let atTop = scroller.scrollTop === 0;
    const leave = () => {
      atTop = false;
    };
    const keep = () => {
      if (atTop && scroller.scrollTop !== 0) scroller.scrollTop = 0;
    };
    const operator = ["wheel", "touchstart", "pointerdown", "keydown"];
    for (const type of operator) scroller.addEventListener(type, leave, { passive: true });
    scroller.addEventListener("scroll", keep);
    return {
      update(update) {
        if (update.docChanged || update.selectionSet) leave();
      },
      destroy() {
        for (const type of operator) scroller.removeEventListener(type, leave);
        scroller.removeEventListener("scroll", keep);
        drawing.images.dispose();
      },
    };
  });
  const open = (view: EditorView, pos: number | null, external: boolean): boolean => {
    const href = pos === null ? null : addressAt(view.state, pos);
    if (href === null) return false;
    openLink(href, drawing.files, external);
    return true;
  };
  const links = EditorView.domEventHandlers({
    // A conversation leaves a press on its words to the browser and stops its
    // mousedown (`useBrowserSelection`); its pointerdown still arrives here.
    pointerdown(event, view) {
      presses.set(view, { x: event.clientX, y: event.clientY, touch: event.pointerType === "touch" });
      return false;
    },
    // A link opens on a modifier-press, before the editor places a caret or a
    // second selection range for it, and goes to the operating system; a
    // plain press places the caret.
    mousedown(event, view) {
      if (!holdsCommandKey(event) || event.button !== 0) return false;
      return open(view, view.posAtCoords({ x: event.clientX, y: event.clientY }), true);
    },
    // A read-only text opens it on a plain click too, when the press stayed
    // put (`clickOpens`), and only on the words drawn
    // as a link: the link is read from what was clicked, never from where.
    click(event, view) {
      if (!drawing.plainClick || !clickOpens(event, view)) return false;
      const words = event.target instanceof Element ? event.target.closest(".cm-md-link") : null;
      return words !== null && view.contentDOM.contains(words) && open(view, view.posAtDOM(words), false);
    },
  });
  return [engaged, field, owner, links];
}
