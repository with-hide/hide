// The one rule that places a mark leading a line of a conversation (the ● before the agent's words, the gray lines'
// marks): its centre at the first line's letters' centre, whatever the font, its size or the line height. The box is one
// capital letter high and stands on the first line's baseline, so its middle is the letters' middle; the row it leads
// aligns its items by their first baseline (`items-baseline`). A centred box one line high is not that: a font's
// letters sit above its line box's middle, and by a different amount at each size. A web view without the `cap` unit
// (WebKit before iOS 17.2, which the phone app still runs on) takes Inter's capital height, 1490 of its 2048 units.

import type { ReactNode } from "react";

/** A leading mark, centred on its row's first line of letters; the row aligns its items with `items-baseline`. */
export function LeadMark({ children }: { children: ReactNode }) {
  // Layout containment leaves the box no baseline of its own, so the row stands its bottom edge on the line's baseline
  // rather than the mark's bottom.
  return <span aria-hidden="true" className="flex h-[0.727em] shrink-0 items-center [contain:layout] supports-[height:1cap]:h-[1cap]" data-lead-mark="true">{children}</span>;
}
