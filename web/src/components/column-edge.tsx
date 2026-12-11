import { useEffect, useRef, useState } from "react";
import { cn } from "../lib/utils";
import { holdShellDrag } from "../shellDrag";

/** One drag of a column's edge, as its owner reads the pointer's travel since the press. */
export type ColumnDrag = {
  /** The pointer moved `travel` pixels from the press: the owner's box takes the width it reaches, at once. */
  move: (travel: number) => void;
  /** The release: the owner stores the width once; a press that did not move lands a travel of 0, which changes nothing. */
  land: (travel: number) => void;
  /** The drag ended without a release (a cancel, a lost capture, the edge gone): the box goes back to where it began. */
  cancel: () => void;
};

/**
 * A column's right edge that drags its width (PRD sidebar-typography B10-B12): the sidebar's, and a list column's, so
 * every column drags by one rule (operator decision 2026-12-12, mission-148, Hide Bot thread 105): a `--size-resize-grab` hit
 * area over the edge and a `--size-resize-handle` line in the accent under the pointer and while dragging. The column's
 * own box takes the pointer's width as it moves (`ColumnDrag.move`), so what stands beside it follows live with no band
 * and no overlap, and the owner stores the width once, on release (`ColumnDrag.land`). From press to release the drag
 * holds the shell's drag mark (`holdShellDrag`): a browser View shows its still and a terminal keeps its grid until the
 * mark goes (`browserViews.ts`, `terminals.ts`), and it lets the mark go on release, on a cancel, when the pointer
 * capture is lost and when the edge unmounts mid-drag. A double-click is the owner's `onReset`. The owner's box is
 * positioned, the edge straddling its right side.
 */
export function ColumnEdge({ label, onBegin, onReset, ...data }: {
  label: string;
  /** Starts a drag at the press: the owner reads its start and bounds here. */
  onBegin: () => ColumnDrag;
  onReset: () => void;
} & { [mark: `data-${string}`]: string | undefined }) {
  const [active, setActive] = useState(false);
  const stop = useRef<(() => void) | null>(null);
  // A drag the edge leaves mid-way (its column unmounts, a fold swaps the edge) lets go of what it holds.
  useEffect(() => () => stop.current?.(), []);
  const drag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    stop.current?.();
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    const from = event.clientX;
    const owner = onBegin();
    const travel = (next: PointerEvent) => next.clientX - from;
    const move = (next: PointerEvent) => owner.move(travel(next));
    // The drag marks the root, so a page gives way to its still and a terminal keeps its grid while the box moves.
    const release = holdShellDrag("col-resize");
    const end = () => {
      stop.current = null;
      release();
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", cancel);
      target.removeEventListener("lostpointercapture", cancel);
      if (target.hasPointerCapture(event.pointerId)) target.releasePointerCapture(event.pointerId);
      setActive(false);
    };
    const up = (next: PointerEvent) => {
      if (stop.current !== cancel) return;
      end();
      owner.land(travel(next));
    };
    // A drag the system cancels, whose capture is lost, or whose edge goes, stores nothing and puts the box back.
    const cancel = () => {
      if (stop.current !== cancel) return;
      end();
      owner.cancel();
    };
    stop.current = cancel;
    setActive(true);
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", cancel);
    target.addEventListener("lostpointercapture", cancel);
  };
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      {...data}
      data-column-edge-dragging={active ? "true" : undefined}
      className="group/edge absolute inset-y-0 z-30 flex w-(--size-resize-grab) cursor-col-resize justify-center"
      style={{ right: "calc(var(--size-resize-grab) / -2)" }}
      onPointerDown={drag}
      onDoubleClick={onReset}
    >
      <span aria-hidden="true" className={cn("h-full w-(--size-resize-handle) bg-primary opacity-0 group-hover/edge:opacity-100", active && "opacity-100")} />
    </div>
  );
}
