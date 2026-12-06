// A list's rows drawn again only when their own data changes (mission-132 bot-typing): a parent passes its handlers
// as inline functions, new on each of its renders, so a row memoized on its props would draw again every time. A row
// wrapped in `memo(Row, sameData)` treats two functions as the same prop, and calls each handler through `useSteady`,
// which always reaches the newest one; a value that is not a function still has to be the same value.

import { useCallback, useRef } from "react";

/**
 * Whether a memoized row's props hold the same data: every value the same, a function counting as the same function
 * whatever its identity, and a handler given or left out still telling apart. A row compared so calls its handlers
 * through `useSteady`, never one it was rendered with.
 */
export function sameData<P extends object>(before: P, after: P): boolean {
  const keys = Object.keys(before) as (keyof P)[];
  if (keys.length !== Object.keys(after).length) return false;
  return keys.every((key) => {
    const one = before[key];
    const other = after[key];
    return Object.is(one, other) || (typeof one === "function" && typeof other === "function");
  });
}

/** `handler` as one function for the component's life that calls the newest `handler`; none while none is given. */
export function useSteady<A extends unknown[], R>(handler: ((...args: A) => R) | undefined): ((...args: A) => R) | undefined {
  const latest = useRef(handler);
  latest.current = handler;
  const steady = useCallback((...args: A) => latest.current!(...args), []);
  return handler ? steady : undefined;
}
