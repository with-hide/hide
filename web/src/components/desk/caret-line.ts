/**
 * Where a message box draws its caret, in the lines the operator sees: a line the box wraps is as much a line as one a
 * line break starts, so only the layout can say which one the caret stands on. A box with chips is measured as it is;
 * a plain text box draws no element for its words, so they are laid out once more in a hidden copy of it, the
 * technique caret-position libraries use for a textarea.
 */

/** Where the caret's line is drawn. A caret on an empty line or beside a chip has no rect of its own, so the node standing after it, or else before it, is measured, whatever kind it is. */
export function caretRect(range: Range): DOMRect | undefined {
  const own = range.getClientRects()[0];
  if (own) return own;
  const { startContainer: container, startOffset: offset } = range;
  const beside = range.cloneRange();
  if (container instanceof Text && offset < container.length) {
    beside.setEnd(container, offset + 1);
    return beside.getClientRects()[0];
  }
  const after = container instanceof Text ? container.nextSibling : container.childNodes[offset];
  const node = after ?? (container instanceof Text ? container.previousSibling : container.childNodes[offset - 1]);
  if (!node) return undefined;
  beside.selectNode(node);
  const rects = beside.getClientRects();
  return after ? rects[0] : rects[rects.length - 1];
}

/**
 * The rect that places `caret`'s line for `edge`. Where a line wraps, one place in the words is both the end of a line
 * and the start of the next, and the page cannot ask which the box draws; the character on the side away from `edge`
 * is measured, so a place that may be off the edge line leaves the arrow to the caret.
 */
function lineRect(caret: Range, edge: "first" | "last"): DOMRect | undefined {
  const { startContainer: node, startOffset: at } = caret;
  if (node instanceof Text && (edge === "first" ? at < node.length : at > 0 && node.data[at - 1] !== "\n")) {
    const character = document.createRange();
    character.setStart(node, edge === "first" ? at : at - 1);
    character.setEnd(node, edge === "first" ? at + 1 : at);
    const rects = character.getClientRects();
    const rect = rects[edge === "first" ? rects.length - 1 : 0];
    if (rect) return rect;
  }
  return caretRect(caret);
}

/** Whether `caret` is drawn on the first, or the last, line of the words `words` draws. */
function drawnOnEdge(words: HTMLElement, caret: Range, edge: "first" | "last"): boolean {
  const all = document.createRange();
  all.selectNodeContents(words);
  const rects = all.getClientRects();
  const line = rects[edge === "first" ? 0 : rects.length - 1];
  const own = lineRect(caret, edge);
  // Words that draw nothing, as in an empty box, are one line.
  if (!line || !own) return true;
  return Math.abs(own.top + own.bottom - line.top - line.bottom) < Math.max(own.height, line.height);
}

/** What decides where a text box breaks its lines. */
const WRAPPING = ["direction", "font-family", "font-feature-settings", "font-kerning", "font-size", "font-style", "font-variant", "font-weight", "letter-spacing", "line-break", "line-height", "overflow-wrap", "padding-left", "padding-right", "tab-size", "text-indent", "text-transform", "white-space", "word-break", "word-spacing"];

/** Lays out a plain text box's words once more in a hidden copy that wraps them as the box does, and hands it to `read`. */
function withCopy<T>(box: HTMLTextAreaElement, read: (copy: HTMLElement, words: Text) => T): T {
  const style = getComputedStyle(box);
  const copy = document.createElement("div");
  for (const name of WRAPPING) copy.style.setProperty(name, style.getPropertyValue(name));
  // The width the words have: the box's own, less its borders and the scrollbar it may show.
  copy.style.width = `${parseFloat(style.width) - (box.offsetWidth - box.clientWidth)}px`;
  copy.style.boxSizing = "border-box";
  copy.style.position = "absolute";
  copy.style.top = "0";
  copy.style.left = "0";
  copy.style.visibility = "hidden";
  copy.dataset.caretCopy = "true";
  const words = document.createTextNode(box.value);
  // The break after them draws the empty line that words ending in a line break have.
  copy.append(words, document.createElement("br"));
  document.body.append(copy);
  try {
    return read(copy, words);
  } finally {
    copy.remove();
  }
}

/** `drawnOnEdge` for the place `at` in a plain text box's words, on a hidden copy that wraps them as the box does. */
function textareaOnEdge(box: HTMLTextAreaElement, at: number, edge: "first" | "last"): boolean {
  return withCopy(box, (copy, words) => {
    const caret = document.createRange();
    caret.setStart(words, at);
    caret.collapse(true);
    return drawnOnEdge(copy, caret, edge);
  });
}

/**
 * Where an editable box's words `start` to `end` fall in its nodes: its text counted as the draft reads it, a chip as
 * its token (`data-desk-token`), never split.
 */
function editablePoint(box: HTMLElement, offset: number): { node: Node; offset: number } {
  let left = offset;
  const walk = (parent: Node): { node: Node; offset: number } | null => {
    for (const [index, node] of Array.from(parent.childNodes).entries()) {
      if (node.nodeType === Node.TEXT_NODE) {
        const length = (node.nodeValue ?? "").length;
        if (left <= length) return { node, offset: left };
        left -= length;
      } else if (node instanceof HTMLElement) {
        const token = node.dataset.deskToken;
        if (token !== undefined) {
          if (left < token.length) return { node: parent, offset: index };
          left -= token.length;
        } else if (node.tagName !== "BR") {
          const inside = walk(node);
          if (inside) return inside;
        }
      }
    }
    return null;
  };
  return walk(box) ?? { node: box, offset: box.childNodes.length };
}

/**
 * Where the words from `start` to `end` of `box`, a text box or an editable element, are drawn now, one rect per line
 * part, in `box`'s own layout units from its border box's top left corner: what a fill that marks them is laid over.
 * A box drawn scaled (a card as it opens) measures the same as at rest.
 */
export function wordRects(box: HTMLElement, start: number, end: number): DOMRect[] {
  if (end <= start) return [];
  if (box instanceof HTMLTextAreaElement) {
    const padTop = parseFloat(getComputedStyle(box).paddingTop) || 0;
    // The copy lies unscaled in the page, so its offsets are layout units already.
    return withCopy(box, (copy, words) => {
      const range = document.createRange();
      const length = words.length;
      range.setStart(words, Math.min(start, length));
      range.setEnd(words, Math.min(end, length));
      const origin = copy.getBoundingClientRect();
      return Array.from(range.getClientRects(), (rect) => new DOMRect(box.clientLeft + rect.left - origin.left, box.clientTop + padTop - box.scrollTop + rect.top - origin.top, rect.width, rect.height));
    });
  }
  const from = editablePoint(box, start);
  const to = editablePoint(box, end);
  const range = document.createRange();
  range.setStart(from.node, from.offset);
  range.setEnd(to.node, to.offset);
  const view = box.getBoundingClientRect();
  const scale = box.offsetWidth > 0 ? view.width / box.offsetWidth : 1;
  return Array.from(range.getClientRects(), (rect) => new DOMRect((rect.left - view.left) / scale, (rect.top - view.top) / scale, rect.width / scale, rect.height / scale));
}

/**
 * Whether the caret in `box`, a text box or an editable element, is on the first or the last line it draws. A selection
 * is read at its start for the first line and at its end for the last; with no selection in the box the answer is no.
 */
export function caretOnEdgeLine(box: HTMLElement, edge: "first" | "last"): boolean {
  if (box instanceof HTMLTextAreaElement) return textareaOnEdge(box, edge === "first" ? box.selectionStart : box.selectionEnd, edge);
  const selection = document.getSelection();
  if (!selection || selection.rangeCount === 0) return false;
  const caret = selection.getRangeAt(0).cloneRange();
  if (!box.contains(caret.startContainer) || !box.contains(caret.endContainer)) return false;
  caret.collapse(edge === "first");
  return drawnOnEdge(box, caret, edge);
}
