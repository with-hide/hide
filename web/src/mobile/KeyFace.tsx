// How a key over the phone's terminal looks, on its rows and in the choice of them.

import { Children, type ReactNode } from "react";
import { MoveIcon } from "lucide-react";
import { cn } from "../lib/utils";
import { ARROWS, keyLabel } from "./terminalKeys";

/** A key on the rows: at least a touch target wide and as wide as its word, whose size lets six stand side by side on a 320 px phone. */
export const KEY = "h-(--size-mobile-key) min-w-(--size-touch-target) touch-manipulation rounded-lg px-none font-mono text-micro font-normal active:fill-hovered";

export const GAP = "gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]";
const HALF = cn("grid flex-1 grid-cols-[repeat(3,minmax(max-content,1fr))]", GAP);

/**
 * Up to six keys in two halves, inside a wrapping row. A half's columns are equal until a word needs more, and the halves stand one
 * under the other once their words no longer fit side by side, as on a narrow phone with larger text, so no word is cut and no key
 * gets too small to press.
 */
export function KeyRow({ children }: { children: ReactNode }) {
  const keys = Children.toArray(children);
  return <><div className={HALF}>{keys.slice(0, 3)}</div>{keys.length > 3 ? <div className={HALF}>{keys.slice(3)}</div> : <div aria-hidden="true" className="flex-1" />}</>;
}

/** The key's face, an arrow's sign and ✥ larger than a word. */
export function KeyFace({ name }: { name: string }) {
  if (name === ARROWS) return <MoveIcon aria-hidden="true" className="size-(--size-control-sm)" />;
  const label = keyLabel(name);
  return <span className={cn(/^[←↑→↓⇧]$/u.test(label) && "text-(length:--size-icon-lg)")}>{label}</span>;
}
