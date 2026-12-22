// How a key over the phone's terminal looks, on its rows and in the choice of them.

import { MoveIcon } from "lucide-react";
import { cn } from "../lib/utils";
import { ARROWS, keyLabel } from "./terminalKeys";

/** A key on the rows: at least a touch target wide and as wide as its word, whose size lets six stand side by side on a 320 px phone. */
export const KEY = "h-(--size-mobile-key) min-w-(--size-touch-target) touch-manipulation rounded-lg px-none font-mono text-micro font-normal active:fill-hovered";

/** The key's face, an arrow's sign and ✥ larger than a word. */
export function KeyFace({ name }: { name: string }) {
  if (name === ARROWS) return <MoveIcon aria-hidden="true" className="size-(--size-control-sm)" />;
  const label = keyLabel(name);
  return <span className={cn(/^[←↑→↓⇧]$/u.test(label) && "text-(length:--size-icon-lg)")}>{label}</span>;
}
