// How long a computer has been out of reach, in the three steps the phone's screens tell apart (mission-177,
// docs/ui-behavior/phone-app.md): most losses end within a second or two, so one is told as a small dot first and in words only
// once it lasts. One clock per connection says the step; no screen keeps a timer of its own. A desktop window counts its
// own connection by the same clock (`web/src/ws.ts`), saying nothing for the first step.

/** The steps a lost connection goes through, in their order: a dot, "다시 연결하는 중", and the computer called off or asleep. */
export type Away = "retrying" | "reconnecting" | "unreachable";

/** How long a loss stays a dot: a retry over the relay, its handshake and the first list fit well inside it. */
export const QUIET_MS = 5_000;
/** How long after the loss the computer is said to be off or asleep. */
export const UNREACHABLE_MS = 30_000;

/** Says each step of one connection's loss as it is reached. */
export type AwayClock = {
  /** The connection is gone, or is first being made. A retry that fails while it is still gone starts nothing over. */
  lost: () => void;
  /** The computer itself said it takes no phone now: there is nothing to wait for. */
  refused: () => void;
  /** Connected, or nobody looks at the page or at this computer any more: the next loss counts from its own start. */
  rest: () => void;
};

export function awayClock(say: (away: Away) => void): AwayClock {
  let counting = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const rest = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    counting = false;
  };
  const step = (away: Away, ms: number, next?: () => void) => {
    timer = setTimeout(() => { timer = null; say(away); next?.(); }, ms);
  };
  return {
    lost() {
      if (counting) return;
      counting = true;
      say("retrying");
      step("reconnecting", QUIET_MS, () => step("unreachable", UNREACHABLE_MS - QUIET_MS));
    },
    refused() {
      rest();
      counting = true;
      say("unreachable");
    },
    rest,
  };
}
