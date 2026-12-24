import { ArrowDownIcon, ArrowRightIcon, MinusIcon, PlusIcon } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type PointerEvent, type ReactNode, type SyntheticEvent } from "react";
import { flushSync } from "react-dom";
import { Button } from "./components/ui/button";
import { ToggleGroup, ToggleGroupItem } from "./components/ui/toggle-group";
import { Hint } from "./components/ui/tooltip";
import { holdsCommandKey, keySystem } from "./host";
import { useInterfaceTranslation } from "./i18n/translator";
import { cn } from "./lib/utils";
import { clampMapZoom, mapFit, mapLayout, MAX_MAP_ZOOM, MIN_MAP_ZOOM, stepMapZoom } from "./missionMapZoom";
import type { MissionMapFlow } from "./snapshot";
import { anchoredScroll, GUTTER, wheelZoomFactor, type Point, type Size } from "./viewers/viewerZoom";

// The box a mission's map is drawn in (with-hide/hide-private
// docs/tasks-and-pr-list.md, A mission's map): it opens at 맞춤 and keeps fitting while the operator has not
// zoomed, so a panel opening beside it or a resized slot fits it again; a
// pinch or a wheel with ⌘ (Ctrl off macOS) zooms around the pointer, a
// drag from an empty spot moves the map, and ↓ → · − · % · + · 맞춤 sit at
// its lower right. A plain wheel scrolls as any box does. ↓ and → turn
// every mission's map to run down or across, and the turned map fits again.
// The phone's (`size="phone"`, public docs/ui-behavior/phone-app.md) opens at its own size from its top, its small cards
// readable as they are: a finger scrolls the box as any list, two fingers enlarge the map around them, and nothing stands over it.

/** How far a press moves before it is a drag rather than a press on the map. */
const DRAG_SLOP = 4;

/** A scale the eye cannot tell from another. */
const SCALE_EPSILON = 0.001;

type Measured = {
  /** The map's own size, which a transform does not change. */
  map: Size;
  /** The box's client size. */
  viewport: Size;
  /** The height a box sized by its map may grow to: the page's, so the panel follows under it. */
  cap: number;
  /** A horizontal scroll bar's height, which a box sized by its map adds to its own. */
  bar: number;
  /** How far up from the box's bottom the zoom buttons reach: the strip kept free under the map. */
  below: number;
};

/** The least room beside the phone's map before it scrolls sideways: a map a few pixels wider than its gutters leave stays still. */
const PHONE_SIDE = 4;

/** The phone's map fills the box it is given and has no buttons. */
const PHONE = { wide: true, page: null, flow: "down", onFlow: null } as const;

/**
 * `wide` is the slot's two-column layout, where the box takes the height
 * left beside the panel; in a narrow slot the box is as tall as its map,
 * up to `page`'s height, and the panel follows under it.
 */
export function MissionMapCanvas(props: { children: ReactNode } & ({ size?: undefined; wide: boolean; page: HTMLElement | null; flow: MissionMapFlow; onFlow: (flow: MissionMapFlow) => void } | { size: "phone" })) {
  const phone = props.size === "phone";
  const { wide, page, flow, onFlow } = props.size === "phone" ? PHONE : props;
  const side = phone ? PHONE_SIDE : GUTTER;
  const { t } = useInterfaceTranslation();
  const [box, boxRef] = useState<HTMLDivElement | null>(null);
  const content = useRef<HTMLDivElement>(null);
  const controls = useRef<HTMLDivElement>(null);
  const [measured, setMeasured] = useState<Measured | null>(null);
  // Null while the map fits; a scale once the operator zoomed it.
  const [chosen, setChosen] = useState<number | null>(null);

  useLayoutEffect(() => {
    const inner = content.current;
    const buttons = controls.current;
    if (!box || !inner) return undefined;
    const measure = () => {
      const frame = buttons?.offsetParent instanceof HTMLElement ? buttons.offsetParent.clientHeight : 0;
      const next: Measured = {
        map: { width: inner.offsetWidth, height: inner.offsetHeight },
        viewport: { width: box.clientWidth, height: box.clientHeight },
        cap: page?.clientHeight ?? box.clientHeight,
        bar: box.offsetHeight - box.clientHeight,
        below: buttons ? Math.max(0, frame - buttons.offsetTop) : 0,
      };
      setMeasured((old) => (old && sameMeasure(old, next) ? old : next));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    observer.observe(inner);
    if (page) observer.observe(page);
    return () => observer.disconnect();
  }, [box, page]);

  const room = measured ? { width: measured.viewport.width, height: wide ? measured.viewport.height : measured.cap } : null;
  const fit = measured && room && !phone ? mapFit(measured.map, room, measured.below) : 1;
  const scale = chosen ?? fit;
  const layout = measured ? mapLayout(measured.map, scale, measured.viewport, measured.below, side) : null;
  const height = !wide && layout && measured ? Math.min(layout.height + measured.bar, measured.cap) : null;
  const drawn = layout?.boxes[0];

  // The latest of each for the listeners, which outlive a render.
  const latest = useRef({ scale, measured, wide });
  useLayoutEffect(() => {
    latest.current = { scale, measured, wide };
  });

  /** Zooms to `target`, keeping the map under `pointer` (the box's middle when null) where it is. */
  const zoomTo = useCallback((target: number, pointer: Point | null) => {
    const { scale: now, measured: size, wide: bounded } = latest.current;
    // The phone's map is enlarged only: drawn smaller, its words would fall under the least size a phone shows.
    const next = phone ? Math.max(1, clampMapZoom(target)) : clampMapZoom(target);
    if (!box || !size || Math.abs(next - now) < SCALE_EPSILON) return;
    const before = mapLayout(size.map, now, size.viewport, size.below, side);
    const after = mapLayout(size.map, next, size.viewport, size.below, side);
    const view = { width: size.viewport.width, height: bounded ? size.viewport.height : Math.min(after.height, size.cap) };
    const at = pointer ?? { x: view.width / 2, y: Math.min(size.viewport.height, view.height) / 2 };
    const scroll = anchoredScroll(before, after, { x: box.scrollLeft, y: box.scrollTop }, at, view);
    // The new size and its scroll land in one frame, so the map never shows
    // at the new size from the old scroll position.
    flushSync(() => setChosen(next));
    box.scrollLeft = scroll.x;
    box.scrollTop = scroll.y;
  }, [box, phone, side]);

  const fitAgain = () => {
    flushSync(() => setChosen(null));
    if (!box) return;
    box.scrollLeft = 0;
    box.scrollTop = 0;
  };

  // A map turned the other way is another shape: it fits again from its start.
  const drawnFlow = useRef(flow);
  useLayoutEffect(() => {
    if (drawnFlow.current === flow) return;
    drawnFlow.current = flow;
    setChosen(null);
    if (!box) return;
    box.scrollLeft = 0;
    box.scrollTop = 0;
  }, [flow, box]);

  const ready = measured !== null;
  useEffect(() => {
    if (!box || !ready) return undefined;
    let factor = 1;
    let client: Point | null = null;
    let frame = 0;
    const onWheel = (event: WheelEvent) => {
      // A pinch arrives as a Ctrl wheel; ⌘ (Ctrl off macOS) with a wheel zooms too, and a plain wheel scrolls.
      if (!event.ctrlKey && !holdsCommandKey(event)) return;
      event.preventDefault();
      factor *= wheelZoomFactor(event.deltaY, event.deltaMode);
      client = { x: event.clientX, y: event.clientY };
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const rect = box.getBoundingClientRect();
        const pointer = client ? { x: client.x - rect.left - box.clientLeft, y: client.y - rect.top - box.clientTop } : null;
        const by = factor;
        factor = 1;
        zoomTo(latest.current.scale * by, pointer);
      });
    };
    box.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      box.removeEventListener("wheel", onWheel);
      cancelAnimationFrame(frame);
    };
  }, [box, ready, zoomTo]);

  const pannable = !!layout && !!measured && (layout.width > measured.viewport.width + 1 || layout.height > measured.viewport.height + 1);
  const pan = usePan(box, pannable);
  usePinch(box, phone, (factor, at) => zoomTo(latest.current.scale * factor, at));
  const percent = `${Math.round(scale * 100)}%`;
  return (
    <div className={cn("relative flex min-w-0 flex-col", wide && "min-h-0 flex-1")}>
      <div
        ref={boxRef}
        className={cn("min-h-0 min-w-0 flex-1 overflow-auto [overflow-anchor:none]", phone && "phone-safe-bottom touch-pan-x touch-pan-y overscroll-contain", pannable && (pan.dragging ? "cursor-grabbing select-none" : "cursor-grab"))}
        style={height != null ? { height } : undefined}
        data-mission-canvas={chosen === null ? "fit" : "zoomed"}
        data-mission-scale={scale.toFixed(2)}
        {...pan.handlers}
      >
        <div className="relative" style={layout ? { width: layout.width, height: layout.height } : undefined}>
          <div
            ref={content}
            className={cn("w-max origin-top-left", drawn && "absolute")}
            style={drawn ? { left: drawn.left, top: drawn.top, transform: Math.abs(scale - 1) < SCALE_EPSILON ? undefined : `scale(${scale})` } : undefined}
          >
            {props.children}
          </div>
        </div>
      </div>
      {onFlow ? <div ref={controls} role="group" aria-label={t("mission.zoom")} className="absolute bottom-sm right-sm flex items-center gap-xxs rounded-md border border-border/70 bg-raised p-xxs shadow-raised" data-mission-zoom={percent}>
        <ToggleGroup
          type="single"
          value={flow}
          onValueChange={(value) => {
            if ((value === "down" || value === "across") && value !== flow) onFlow(value);
          }}
          aria-label={t("mission.flow")}
          className="bg-transparent p-0"
          data-mission-direction={flow}
        >
          {/* The hint sits inside: as the item's own trigger its `data-state` would hide which way is on. */}
          <ToggleGroupItem value="down" className="px-xs" aria-label={t("mission.flow.down")} data-mission-direction-option="down">
            <Hint label={t("mission.flow.down")}>
              <span className="flex">
                <ArrowDownIcon />
              </span>
            </Hint>
          </ToggleGroupItem>
          {/* The hint sits inside: as the item's own trigger its `data-state` would hide which way is on. */}
          <ToggleGroupItem value="across" className="px-xs" aria-label={t("mission.flow.across")} data-mission-direction-option="across">
            <Hint label={t("mission.flow.across")}>
              <span className="flex">
                <ArrowRightIcon />
              </span>
            </Hint>
          </ToggleGroupItem>
        </ToggleGroup>
        <span aria-hidden="true" className="mx-xxs h-(--size-icon) w-(--size-hairline) bg-border" />
        <Button variant="ghost" size="icon-sm" aria-label={t("documents.zoomOut")} disabled={scale <= MIN_MAP_ZOOM + SCALE_EPSILON} onClick={() => zoomTo(stepMapZoom(scale, "out"), null)} data-mission-zoom-step="out">
          <MinusIcon />
        </Button>
        <Hint label={t("mission.zoom.hint", { key: keySystem() === "mac" ? "⌘" : "Ctrl" })}>
          <span className="min-w-(--size-control-lg) text-center text-caption font-semibold tabular-nums" aria-live="polite" data-mission-zoom-level="true">
            {percent}
          </span>
        </Hint>
        <Button variant="ghost" size="icon-sm" aria-label={t("documents.zoomIn")} disabled={scale >= MAX_MAP_ZOOM - SCALE_EPSILON} onClick={() => zoomTo(stepMapZoom(scale, "in"), null)} data-mission-zoom-step="in">
          <PlusIcon />
        </Button>
        <span aria-hidden="true" className="mx-xxs h-(--size-icon) w-(--size-hairline) bg-border" />
        <Button variant="ghost" size="sm" className="whitespace-nowrap" aria-pressed={chosen === null} onClick={fitAgain} data-mission-zoom-step="fit">
          {t("mission.zoom.fit")}
        </Button>
      </div> : null}
    </div>
  );
}

function sameMeasure(a: Measured, b: Measured): boolean {
  return a.map.width === b.map.width && a.map.height === b.map.height && a.viewport.width === b.viewport.width && a.viewport.height === b.viewport.height && a.cap === b.cap && a.bar === b.bar && a.below === b.below;
}

/**
 * Dragging from an empty spot moves the map under the pointer, as a hand tool
 * does. A press that moves less than `DRAG_SLOP` stays a press, so a press on
 * an empty spot still lets go of the pick; one that moved is no press at all.
 * A card, a button or the box's own scroll bar keeps its press.
 */
function usePan(box: HTMLDivElement | null, pannable: boolean) {
  const [dragging, setDragging] = useState(false);
  const from = useRef<{ pointer: number; x: number; y: number; left: number; top: number; moved: boolean } | null>(null);
  const swallow = useRef(false);
  const end = (event: PointerEvent<HTMLElement>) => {
    const start = from.current;
    if (start?.pointer !== event.pointerId) return;
    from.current = null;
    if (!start.moved) return;
    swallow.current = true;
    setDragging(false);
  };
  return {
    dragging,
    handlers: {
      onPointerDown: (event: PointerEvent<HTMLElement>) => {
        // Every press starts anew: a drag that ended outside the box left no click to swallow.
        swallow.current = false;
        if (!pannable || !box || event.button !== 0 || event.pointerType === "touch") return;
        const target = event.target as Element;
        if (target.closest("button, a, input, [data-mission-node]")) return;
        // A press past the box's client area is on its scroll bar.
        const rect = box.getBoundingClientRect();
        if (event.clientX - rect.left - box.clientLeft >= box.clientWidth || event.clientY - rect.top - box.clientTop >= box.clientHeight) return;
        from.current = { pointer: event.pointerId, x: event.clientX, y: event.clientY, left: box.scrollLeft, top: box.scrollTop, moved: false };
      },
      onPointerMove: (event: PointerEvent<HTMLElement>) => {
        const start = from.current;
        if (!start || start.pointer !== event.pointerId || !box) return;
        const dx = event.clientX - start.x;
        const dy = event.clientY - start.y;
        if (!start.moved) {
          if (Math.hypot(dx, dy) < DRAG_SLOP) return;
          start.moved = true;
          event.currentTarget.setPointerCapture(event.pointerId);
          setDragging(true);
        }
        box.scrollLeft = start.left - dx;
        box.scrollTop = start.top - dy;
      },
      onPointerUp: end,
      onPointerCancel: end,
      // The click a drag ends in is no press on the map.
      onClickCapture: (event: SyntheticEvent) => {
        if (!swallow.current) return;
        swallow.current = false;
        event.stopPropagation();
      },
    },
  };
}

/**
 * Two fingers enlarge what is between them and carry it along; one finger is the browser's own scroll, with its coast and its spring.
 * A pinch that begins while that scroll still runs is not the page's to take, so it waits for the fingers to be lifted. One change a
 * frame.
 */
function usePinch(box: HTMLDivElement | null, enabled: boolean, zoom: (factor: number, at: Point) => void) {
  const latest = useRef(zoom);
  useLayoutEffect(() => { latest.current = zoom; });
  useEffect(() => {
    if (!box || !enabled) return undefined;
    type Fingers = { spread: number; at: Point };
    let drawn: Fingers | null = null;
    let now: Fingers | null = null;
    let frame = 0;
    const read = (touches: TouchList): Fingers => {
      const [a, b] = [touches[0]!, touches[1]!];
      const rect = box.getBoundingClientRect();
      return { spread: Math.hypot(b.clientX - a.clientX, b.clientY - a.clientY), at: { x: (a.clientX + b.clientX) / 2 - rect.left, y: (a.clientY + b.clientY) / 2 - rect.top } };
    };
    const onFingers = (event: TouchEvent) => {
      drawn = now = event.touches.length === 2 ? read(event.touches) : null;
    };
    const onMove = (event: TouchEvent) => {
      if (!drawn || event.touches.length !== 2 || !event.cancelable) return;
      event.preventDefault();
      now = read(event.touches);
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (!drawn || !now) return;
        const from = drawn;
        drawn = now;
        if (from.spread > 0) latest.current(now.spread / from.spread, from.at);
        box.scrollLeft -= now.at.x - from.at.x;
        box.scrollTop -= now.at.y - from.at.y;
      });
    };
    box.addEventListener("touchstart", onFingers, { passive: true });
    box.addEventListener("touchend", onFingers, { passive: true });
    box.addEventListener("touchcancel", onFingers, { passive: true });
    box.addEventListener("touchmove", onMove, { passive: false });
    return () => {
      box.removeEventListener("touchstart", onFingers);
      box.removeEventListener("touchend", onFingers);
      box.removeEventListener("touchcancel", onFingers);
      box.removeEventListener("touchmove", onMove);
      cancelAnimationFrame(frame);
    };
  }, [box, enabled]);
}
