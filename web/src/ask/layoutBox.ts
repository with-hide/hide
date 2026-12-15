/**
 * Where an element is laid out in its page, whatever transform is on it now: the card is told to the host while it still
 * unfolds from a smaller size, and `getBoundingClientRect` would give the size it has at that moment, for good.
 */
export function layoutBox(element: HTMLElement): { x: number; y: number; width: number; height: number } {
  let x = 0;
  let y = 0;
  for (let at: HTMLElement | null = element; at; at = at.offsetParent as HTMLElement | null) {
    x += at.offsetLeft + (at === element ? 0 : at.clientLeft);
    y += at.offsetTop + (at === element ? 0 : at.clientTop);
  }
  return { x, y, width: element.offsetWidth, height: element.offsetHeight };
}
