// Which rows of a long conversation are drawn: the ones near its scroll viewport, and the ones something holds. A session's
// conversation (`useThreadList`) and a Hide Bot conversation (`DeskChat`) draw by this one rule (issue 3101); how each follows
// its foot and brings the reader back is its own.

import { useCallback, useEffect, useMemo, useReducer, useRef, useState, type RefObject } from "react";
import { flushSync } from "react-dom";
import { defaultRangeExtractor, useVirtualizer, type Range, type VirtualItem, type Virtualizer } from "@tanstack/react-virtual";

/** How near an end of the conversation still counts as at it, in pixels. */
export const AT_END = 24;
/** The rows drawn past each edge of the viewport, so a scroll shows drawn rows before the next are measured. */
const OVERSCAN = 6;

/** A run of rows by their keys, both ends included; `null` reaches the conversation's first or last row. */
export type RowSpan = readonly [string | null, string | null];

/** A row by its key and by its other keys (a run or a row of Views that grew at its start, a reply that was a running turn). */
type KeyedRow = { key: string; aliases?: readonly string[] };

/**
 * The rows a selection in the conversation covers, by key, while one stands: a drag across messages, or one that
 * scrolled past the viewport, keeps every row between its ends drawn, so the browser copies all of it. An end outside
 * the conversation reaches its first or last row.
 */
export function useSelectedRows(box: RefObject<HTMLElement | null>): RowSpan | null {
  const [span, setSpan] = useState<RowSpan | null>(null);
  useEffect(() => {
    const element = box.current;
    if (!element) return undefined;
    const document = element.ownerDocument;
    const rowAt = (node: Node, edge: null): string | null => {
      const at = node instanceof Element ? node : node.parentElement;
      const row = at?.closest<HTMLElement>("[data-scroll-anchor]");
      return row && element.contains(row) ? row.dataset.scrollAnchor! : edge;
    };
    const changed = () => {
      const selection = document.getSelection();
      let next: RowSpan | null = null;
      if (selection && !selection.isCollapsed && selection.rangeCount > 0) {
        const range = selection.getRangeAt(0);
        if (range.intersectsNode(element)) next = [rowAt(range.startContainer, null), rowAt(range.endContainer, null)];
      }
      setSpan((now) => (now?.[0] === next?.[0] && now?.[1] === next?.[1] && (now === null) === (next === null) ? now : next));
    };
    document.addEventListener("selectionchange", changed);
    return () => document.removeEventListener("selectionchange", changed);
  }, [box]);
  return span;
}

/** Whether a row's change of height moves the scroll by as much (`useDrawnRows`). */
function keepsReadingPlace({ index }: VirtualItem, instance: Virtualizer<HTMLElement, Element>): boolean {
  // Rows measured together are drawn once, so where this one stands is read after the ones measured before it.
  instance.getTotalSize();
  const item = instance.measurementsCache[index]!;
  const top = (instance.scrollOffset ?? 0) + instance.scrollAdjustments;
  return instance.itemSizeCache.has(item.key) ? item.end <= top : item.start < top;
}

/**
 * The conversation's rows near its scroll viewport: only the rows within a few of it are drawn, each where its measured
 * height puts it, measured as it is drawn and kept by its key while it is not. The rows of `keep` (a selection, a lit
 * message), the row `held` (the place being restored) and the row at `foot` are drawn wherever they stand. A page read in
 * above, or a row above the viewport changing height, leaves the rows being read where they were.
 */
export function useDrawnRows({ enabled = true, scroller, rows, estimate, keep, held, foot = null, pad, margin = 0, followsEnd, still }: {
  /** Whether rows are left out at all; a list that draws every row of its own passes none. */
  enabled?: boolean;
  scroller: () => HTMLElement | null;
  rows: readonly KeyedRow[];
  /** How tall the row at an index is taken to be before it is measured; stable while `rows` is. */
  estimate: (index: number) => number;
  keep: readonly RowSpan[];
  held: string | null;
  foot?: number | null;
  /** The room above the first row and below the last. */
  pad: number;
  /** How far below the scroller's top the list starts. */
  margin?: number;
  /** The rows alone fill the scroller, so a row growing at its end is followed here; else the caller follows its own foot. */
  followsEnd: boolean;
  /** A moment in which the scroll must not be moved for a row's new height (a finger on the phone's page). */
  still?: (scrolling: boolean) => boolean;
}) {
  // Built from the rows drawn now, no more, so a reading place or a selection held on a key the row had follows it.
  const indexOf = useMemo(() => new Map(rows.map((row, index) => [row.key, index])), [rows]);
  const aliasOf = useMemo(() => new Map(rows.flatMap((row) => (row.aliases ?? []).map((alias) => [alias, row.key] as const))), [rows]);
  const rowIndex = useCallback((key: string) => indexOf.get(key) ?? indexOf.get(aliasOf.get(key) ?? ""), [indexOf, aliasOf]);
  // Every row a span covers, as indexes; recomputed when the rows or the spans move, not on every scroll.
  const drawn = useMemo(() => {
    const spans = held === null ? keep : [...keep, [held, held] as const];
    const indexes: number[] = foot === null ? [] : [foot];
    for (const [from, to] of spans) {
      const first = from === null ? 0 : rowIndex(from);
      const last = to === null ? rows.length - 1 : rowIndex(to);
      if (first === undefined || last === undefined) continue;
      for (let index = Math.min(first, last); index <= Math.max(first, last); index += 1) indexes.push(index);
    }
    return indexes;
  }, [keep, held, foot, rowIndex, rows.length]);
  const rangeExtractor = useCallback((range: Range) => {
    if (drawn.length === 0) return defaultRangeExtractor(range);
    return [...new Set([...defaultRangeExtractor(range), ...drawn])].sort((a, b) => a - b);
  }, [drawn]);
  // The library draws the list again for each row it measures; rows drawn together, a selection's or a scroll's, are measured
  // together and drawn once, still before they are painted.
  const redraw = useReducer((times: number) => times + 1, 0)[1];
  const waiting = useRef(false);
  const onChange = useCallback((_: unknown, now: boolean) => {
    if (!now || waiting.current) return;
    waiting.current = true;
    queueMicrotask(() => {
      waiting.current = false;
      flushSync(redraw);
    });
  }, []);
  const virtualizer = useVirtualizer<HTMLElement, Element>({
    useFlushSync: false,
    onChange,
    enabled,
    count: rows.length,
    getScrollElement: scroller,
    estimateSize: estimate,
    getItemKey: useCallback((index: number) => rows[index]?.key ?? index, [rows]),
    rangeExtractor,
    overscan: OVERSCAN,
    paddingStart: pad,
    paddingEnd: pad,
    scrollMargin: margin,
    anchorTo: "end",
    scrollEndThreshold: followsEnd ? AT_END : Number.NEGATIVE_INFINITY,
  });
  // A row above the viewport that changes height (an image that arrives late, words that wrap again) moves the
  // scroll by as much, whichever way the reader scrolls, so what they read stays put: a row measured for the first
  // time when its top is above the viewport, a row measured again when the whole of it is. The library's own rule
  // skips the second while scrolling up, which let the reading line move.
  virtualizer.shouldAdjustScrollPositionOnItemSizeChange = (item, _delta, instance) => !still?.(instance.isScrolling) && keepsReadingPlace(item, instance);
  // What the rows no longer hold (a page let go, a thread read anew) is forgotten, so the measured heights stay as
  // many as the rows.
  useEffect(() => {
    for (const key of virtualizer.itemSizeCache.keys()) if (!indexOf.has(key as string)) virtualizer.itemSizeCache.delete(key);
  }, [indexOf, virtualizer]);
  return { virtualizer, indexOf, aliasOf, rowIndex };
}
