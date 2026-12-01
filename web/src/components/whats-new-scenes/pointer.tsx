// The pointer a scene moves to what it presses, and the ring of the press.
import { MousePointer2Icon } from "lucide-react";
import { useLayoutEffect, useState, type RefObject } from "react";

/** At `left`/`top` (percent of the scene), shown while `shown`, ringing once `pressed`. */
export function ScenePointer({ left, top, shown, pressed }: { left: number; top: number; shown: boolean; pressed: boolean }) {
  return (
    <span className="wns-glide pointer-events-none absolute z-10 flex text-foreground" style={{ left: `${left}%`, top: `${top}%`, opacity: shown ? 1 : 0 }}>
      {pressed ? <span className="wns-press absolute size-(--size-icon) rounded-full border border-primary" /> : null}
      <MousePointer2Icon className="size-(--size-icon) fill-foreground" />
    </span>
  );
}

export type PointerPlace = { left: number; top: number };

/**
 * Where the part `target` (a selector inside `scene`) stands at the moment
 * `at`, in percent of the scene, a little inside it so the pointer's tip lands
 * on it: its words, and so its place, follow the language and the width.
 * `fallback` until a part has been measured (a still picture in a test has no
 * layout); with `target` null the pointer stays where it last was.
 */
export function usePointerAt(scene: RefObject<HTMLElement | null>, target: string | null, fallback: PointerPlace, at: number): PointerPlace {
  const [place, setPlace] = useState(fallback);
  useLayoutEffect(() => {
    const measure = () => {
      if (target === null || !scene.current) return;
      const root = scene.current.getBoundingClientRect();
      const part = scene.current.querySelector(target)?.getBoundingClientRect();
      if (!part || root.width === 0 || root.height === 0) return;
      const left = ((part.left + part.width * 0.6 - root.left) / root.width) * 100;
      const top = ((part.top + part.height * 0.4 - root.top) / root.height) * 100;
      setPlace((was) => (Math.abs(was.left - left) < 0.5 && Math.abs(was.top - top) < 0.5 ? was : { left, top }));
    };
    measure();
    // A part a list draws after its rows are measured (a conversation's row) stands in its place a frame later.
    const frame = requestAnimationFrame(measure);
    return () => cancelAnimationFrame(frame);
  }, [scene, target, at]);
  return place;
}
