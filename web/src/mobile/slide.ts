// How two of the phone's screens pass each other: the front one stands `out` of its place, 0 on it and 1 off to the right, and the one
// behind it follows a part of the way, dimmed by how much the front covers it. A finger places them (`place`), and a press or a finger
// let go runs them to one end (`run`).

/** How far the screen behind stands to the left while it is covered, as a share of its width. */
const BEHIND = 0.28;

export type Pair = { front: HTMLElement; back: HTMLElement; dim: HTMLElement };

const LOOKS = {
  front: (out: number) => ({ transform: `translateX(${out * 100}%)` }),
  back: (out: number) => ({ transform: `translateX(${(out - 1) * BEHIND * 100}%)` }),
  dim: (out: number) => ({ opacity: String(1 - out) }),
} satisfies Record<keyof Pair, (out: number) => Record<string, string>>;
const PARTS = Object.keys(LOOKS) as (keyof Pair)[];

/** How far out the front screen stands now, whatever moves it; null when nothing does. */
export function standsOut(front: HTMLElement): number | null {
  const { transform } = getComputedStyle(front);
  return transform && transform !== "none" ? new DOMMatrixReadOnly(transform).m41 / (front.offsetWidth || 1) : null;
}

export function place(pair: Pair, out: number): void {
  for (const part of PARTS) Object.assign(pair[part].style, LOOKS[part](out));
}

/** Takes off what `place` put on them: each stands where the page lays it out. */
export function unplace(pair: Pair): void {
  for (const part of PARTS) for (const property of Object.keys(LOOKS[part](0))) pair[part].style.removeProperty(property);
}

/** One of the page's motion tokens, in milliseconds; none with reduced motion, or where the browser animates nothing. */
export function motionMs(token: string): number {
  if (typeof document.documentElement.animate !== "function" || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return 0;
  return Number(getComputedStyle(document.documentElement).getPropertyValue(token)) * 1000;
}

export const glide = (): string => getComputedStyle(document.documentElement).getPropertyValue("--ease-glide").trim() || "ease-out";

/** Runs them to `out` from where they stand and calls `rest` there; the returned stop leaves them where they are. */
export function run(pair: Pair, from: number, out: number, rest: () => void): () => void {
  const duration = motionMs("--motion-page");
  if (duration === 0) {
    rest();
    return () => undefined;
  }
  const running = PARTS.map((part) => pair[part].animate([LOOKS[part](from), LOOKS[part](out)], { duration, easing: glide(), fill: "both" }));
  running[0]!.onfinish = () => {
    for (const one of running) one.cancel();
    rest();
  };
  return () => {
    running[0]!.onfinish = null;
    const at = standsOut(pair.front);
    if (at !== null) place(pair, at);
    for (const one of running) one.cancel();
  };
}
