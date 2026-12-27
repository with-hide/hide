import { PinIcon } from "lucide-react";
import { cn } from "../lib/utils";

/**
 * The operator's pin, on a pinned project's button and on a pinned session's
 * row; `pinned` false is the button's outline that offers it. The button or the
 * row's own name reads the word, so the mark is not announced.
 */
export function PinMark({ pinned = true, className, ...data }: { pinned?: boolean; className?: string } & Record<`data-${string}`, string>) {
  return <PinIcon aria-hidden="true" className={cn("size-(--size-icon-sm)", pinned && "fill-current text-foreground", className)} {...data} />;
}
