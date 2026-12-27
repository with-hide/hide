// The mark on the model and the effort an agent runs when a start names none
// (operator 2026-12-26): one small dot, on the desktop and the phone, beside
// the name in a list and under it in the effort strip. What is chosen is a
// check or the lit cell, so the default stays in sight after another is picked.

import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { Hint } from "./ui/tooltip";

/** The dot, named `기본` aloud; `hint` says the same on a rest, for a menu a pointer reads. */
export function DefaultMark({ hint = false, className }: { hint?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  const name = t("desk.bar.default");
  const mark = (
    <span role="img" aria-label={name} className={cn("flex size-(--size-icon) shrink-0 items-center justify-center", className)} data-default-mark="true">
      <span className="size-(--size-rail-dot) rounded-full bg-muted-foreground" />
    </span>
  );
  return hint ? <Hint label={name} side="right">{mark}</Hint> : mark;
}
