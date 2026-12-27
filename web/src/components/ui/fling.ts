// How fast a finger moves something along its one axis, for what a finger pulls or slides and lets go of (`sheet-pull.ts`, the
// phone's pages): a fling ends the move it was making wherever it was let go.

/** A fling, in px a millisecond over the last `FLING_MS`; a tap whose finger slips a little is never one. */
const FLING_SPEED = 0.5;
const FLING_PX = 30;
const FLING_MS = 100;
/** How far a finger goes before its direction, or that it is no tap, is known. */
export const SLOP = 5;

export class Trail {
  private spots: { at: number; time: number }[] = [];

  /** The moved thing stands at `at` px from its place. */
  add(at: number, time: number): void {
    this.spots = [...this.spots.filter((one) => time - one.time <= FLING_MS), { at, time }];
  }

  /** Whether letting go at `at` flings it on, away from its place. */
  flung(at: number, time: number): boolean {
    const first = this.spots.find((one) => time - one.time <= FLING_MS);
    return at > FLING_PX && first !== undefined && time > first.time && (at - first.at) / (time - first.time) > FLING_SPEED;
  }
}
