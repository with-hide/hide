// What an agent is handed of one read: the bounded view (`ActReadView`), cut
// to its byte cap, and how an element is named in an answer.

import { AgentDesktopError, type AdNode, type AdRect, type AdSnapshot } from "../agentDesktop";
import { buildBundle } from "../bundle";
import { withoutSecrets } from "./box";
import type { PickWindow } from "../pick";
import { ACT_READ_LIMITS, utf8Bytes, type ActReadView } from "./contract";

/** Builds a bounded `ActReadView` from a window + snapshot using the same caps as `AskBundle`. */
export function buildReadView(input: {
  readId: string;
  readAt: number;
  unit: "point" | "pixel";
  window: PickWindow;
  snapshot: AdSnapshot;
  displays: readonly AdRect[];
}): ActReadView {
  const bundle = buildBundle({
    kind: "window",
    unit: input.unit,
    capturedAt: input.readAt,
    readAt: input.readAt,
    window: input.window,
    frame: "visible",
    snapshot: { ...input.snapshot, tree: withoutSecrets(input.snapshot.tree) },
    displays: input.displays.length > 0 ? input.displays : [input.window.bounds],
    inFront: [],
    image: null,
    imageState: "failed",
    textState: "read",
  });
  return {
    readId: input.readId,
    readAt: input.readAt,
    unit: input.unit,
    app: bundle.app,
    window: { id: bundle.window.id, title: bundle.window.title, url: bundle.window.url },
    focus: bundle.focus,
    pieces: bundle.pieces.map((piece) => ({
      role: piece.role,
      text: piece.text,
      depth: piece.depth,
      ...(piece.ref === undefined ? {} : { ref: piece.ref }),
      ...(piece.value === undefined ? {} : { value: piece.value }),
      ...(piece.states === undefined ? {} : { states: piece.states }),
      visible: piece.visible,
    })),
    elements: bundle.elements.map((element) => ({
      ref: element.ref,
      role: element.role,
      name: element.name,
      ...(element.value === undefined ? {} : { value: element.value }),
      ...(element.states === undefined ? {} : { states: element.states }),
      actions: element.actions,
      visible: element.visible,
    })),
    complete: bundle.completeness.complete,
    lists: bundle.completeness.lists,
    dropped: { ...bundle.completeness.dropped },
  };
}

/** Room kept for the count of what was cut (`,"bytes":N`), which the answer carries too. */
const DROPPED_COUNT_BYTES = 24;

/**
 * Cuts `view` to `max` bytes of JSON, every byte it returns counted, the
 * count of what was cut included (principle 15): lines that did not show
 * go first, from the top, then elements that did not show, from the end,
 * then the oldest lines from the top and the last elements, the newest
 * lines at the bottom (a composer, the latest messages) kept longest; each
 * line or element cut is counted in `dropped.bytes`. A read whose own
 * description (its window, its lists) is past the cap alone throws: an
 * answer over the cap is never returned.
 */
export function fitReadView(view: ActReadView, max: number): ActReadView {
  const bytes = (value: unknown): number => utf8Bytes(JSON.stringify(value));
  if (bytes(view) <= max) return view;
  // Each line or element takes its JSON and the comma before the next.
  const pieces = view.pieces.map((item) => ({ item, size: bytes(item) + 1, keep: true }));
  const elements = view.elements.map((item) => ({ item, size: bytes(item) + 1, keep: true }));
  const order = [
    ...pieces.filter((entry) => !entry.item.visible),
    ...elements.filter((entry) => !entry.item.visible).reverse(),
    ...pieces,
    ...[...elements].reverse(),
  ];
  let total = bytes(view) + DROPPED_COUNT_BYTES;
  let cut = 0;
  let next = 0;
  const dropNext = (): boolean => {
    while (next < order.length) {
      const entry = order[next]!;
      next += 1;
      if (!entry.keep) continue;
      entry.keep = false;
      total -= entry.size;
      cut += 1;
      return true;
    }
    return false;
  };
  while (total > max && dropNext());
  const fitted = (): ActReadView => ({
    ...view,
    pieces: pieces.filter((entry) => entry.keep).map((entry) => entry.item),
    elements: elements.filter((entry) => entry.keep).map((entry) => entry.item),
    dropped: { ...view.dropped, bytes: (view.dropped.bytes ?? 0) + cut },
  });
  // The sizes above are counted entry by entry; the answer itself is measured, and cut further while it is still over.
  let out = fitted();
  while (bytes(out) > max) {
    if (!dropNext()) throw new AgentDesktopError("read", "read_too_large");
    out = fitted();
  }
  return out;
}

/** Human-readable short label for an element (used in `needs_physical` for the permission mini). */
export function elementLabel(node: AdNode | undefined, fallback: string): string {
  const raw = (node?.name || node?.description || node?.role || fallback).replace(/[\u200b\ufeff\s]+/g, " ").trim();
  return raw.slice(0, ACT_READ_LIMITS.nameChars) || fallback;
}
