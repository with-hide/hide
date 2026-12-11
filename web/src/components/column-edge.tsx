import { useEffect, useRef, useState } from "react";
import { DividerGrip } from "../LaneDivider";
import { cn } from "../lib/utils";
import { holdShellDrag } from "../shellDrag";

/** One drag of a column's edge, as its owner reads the pointer's travel since the press. */
export type ColumnDrag = {
  /** Where the column's right edge would land after `travel`, in pixels from the owner box's left edge. */
  guide: (travel: number) => number;
  /** Lands the drag on release; a press that did not move lands a travel of 0, which the owner reads as no change. */
  land: (travel: number) => void;
};

/**
 * A column's right edge that drags its width (PRD sidebar-typography B10-B12): the sidebar's, and a Hide Bot thread's
 * list column's, so both drag by one rule, the one every divider of the shell follows (operator decision 2026-12-12,
 * mission-148 option 1). At rest a `--size-resize-grab` hit area over the edge and a `--size-resize-handle` line in the
 * accent under the pointer. A drag moves a guide alone, drawn as a lane divider draws its own (`DividerGrip`), where the
 * owner says the edge would land, and the column takes its width once, on release (`ColumnDrag.land`): nothing beside
 * the column, a terminal or a page above all, reflows per move, and nothing is drawn over what stands beside it but the
 * guide. From press to release the drag holds the shell's drag mark (`holdShellDrag`), so a browser View the guide
 * crosses gives way to its still (`browserViews.ts`), and lets it go on release, on a cancel, when the pointer capture
 * is lost and when the edge unmounts mid-drag. A double-click is the owner's `onReset`. The owner's box is positioned,
 * the edge straddling its right side and the guide drawn inside it.
 */
export function ColumnEdge({ label, onBegin, onReset, ...data }: {
  label: string;
  /** Starts a drag at the press: the owner reads its start and bounds here. */
  onBegin: () => ColumnDrag;
  onReset: () => void;
} & { [mark: `data-${string}`]: string | undefined }) {
  const [guide, setGuide] = useState<number | null>(null);
  const cancel = useRef<(() => void) | null>(null);
  // A drag the edge leaves mid-way (its column unmounts, a fold swaps the edge) releases what it holds.
  useEffect(() => () => cancel.current?.(), []);
  const drag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    cancel.current?.();
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    const from = event.clientX;
    const owner = onBegin();
    const travel = (next: PointerEvent) => next.clientX - from;
    const move = (next: PointerEvent) => setGuide(owner.guide(travel(next)));
    // The drag marks the root, so a page the guide crosses gives way to its still.
    const release = holdShellDrag("col-resize");
    const end = () => {
      if (cancel.current !== end) return;
      cancel.current = null;
      release();
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", end);
      target.removeEventListener("lostpointercapture", end);
      if (target.hasPointerCapture(event.pointerId)) target.releasePointerCapture(event.pointerId);
      setGuide(null);
    };
    const up = (next: PointerEvent) => {
      if (cancel.current !== end) return;
      end();
      owner.land(travel(next));
    };
    cancel.current = end;
    setGuide(owner.guide(0));
    // A drag the system cancels, or whose capture is lost, lands nothing and leaves no guide behind.
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", end);
    target.addEventListener("lostpointercapture", end);
  };
  return (
    <>
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={label}
        {...data}
        data-column-edge-dragging={guide !== null ? "true" : undefined}
        className="group/edge absolute inset-y-0 z-30 flex w-(--size-resize-grab) cursor-col-resize justify-center"
        style={{ right: "calc(var(--size-resize-grab) / -2)" }}
        onPointerDown={drag}
        onDoubleClick={onReset}
      >
        <span aria-hidden="true" className={cn("h-full w-(--size-resize-handle) bg-primary opacity-0 group-hover/edge:opacity-100", guide !== null && "opacity-0 group-hover/edge:opacity-0")} />
      </div>
      {guide !== null ? (
        <div className="pointer-events-none absolute inset-y-0 z-40 flex w-sm -translate-x-1/2 justify-center" style={{ left: guide }} data-column-guide={guide}>
          <DividerGrip />
        </div>
      ) : null}
    </>
  );
}
