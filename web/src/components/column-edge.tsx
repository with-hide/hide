import { useRef, useState } from "react";
import { cn } from "../lib/utils";

/**
 * A column's right edge that drags its width (PRD sidebar-typography B10-B12): the sidebar's, and a Hide Bot thread's
 * list column's, so both drag by one rule. The pane divider's part: a `--size-resize-grab` hit area over the edge and a
 * `--size-resize-handle` line in the accent under the pointer and while dragging. The edge says only how far the
 * pointer travelled since the press (`onMove`); its owner turns that into a width within its bounds, draws the column
 * alone at it over what stands beside, and lands it once on release (`onLand`), so nothing beside the column, a
 * terminal above all, reflows per move. A double-click is the owner's `onReset`; a press that does not move lands
 * where it began. The owner's box is positioned, the edge straddling its right side.
 */
export function ColumnEdge({ label, onBegin, onMove, onLand, onCancel, onReset, ...data }: {
  label: string;
  onBegin: () => void;
  onMove: (travel: number) => void;
  onLand: () => void;
  onCancel: () => void;
  onReset: () => void;
} & { [mark: `data-${string}`]: string | undefined }) {
  const from = useRef<number | null>(null);
  const [active, setActive] = useState(false);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      {...data}
      className="group/edge absolute inset-y-0 z-30 flex w-(--size-resize-grab) cursor-col-resize justify-center"
      style={{ right: "calc(var(--size-resize-grab) / -2)" }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        from.current = event.clientX;
        setActive(true);
        onBegin();
      }}
      onPointerMove={(event) => {
        if (from.current === null) return;
        onMove(event.clientX - from.current);
      }}
      onPointerUp={(event) => {
        if (from.current === null) return;
        event.currentTarget.releasePointerCapture(event.pointerId);
        from.current = null;
        setActive(false);
        onLand();
      }}
      onPointerCancel={() => {
        from.current = null;
        setActive(false);
        onCancel();
      }}
      onDoubleClick={onReset}
    >
      <span aria-hidden="true" className={cn("h-full w-(--size-resize-handle) bg-primary opacity-0 group-hover/edge:opacity-100", active && "opacity-100")} />
    </div>
  );
}
