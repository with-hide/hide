import { useLayoutEffect, useState, type RefObject } from "react";

/**
 * Whether the clamped block in `block` holds more than it shows, read while it is clamped (`folded`) and again as
 * its width moves, so a fold offers its `더 보기` only when something is folded away. `text` is what it holds: a new
 * one is read again.
 */
export function useOverflowing(block: RefObject<HTMLElement | null>, folded: boolean, text: string): boolean {
  const [long, setLong] = useState(false);
  useLayoutEffect(() => {
    const element = block.current;
    if (!element || !folded) return;
    const measure = () => setLong(element.scrollHeight > element.clientHeight);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [block, folded, text]);
  return long;
}
