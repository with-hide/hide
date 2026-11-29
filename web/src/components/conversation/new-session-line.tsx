// A new session a conversation's turn started (mockup v3 section 8): `＋ 새 세션` and the session's name, one line with
// no box, as a session's conversation and Desk's draw it alike. The name is the screen's own chip, which opens the
// session and shows its card on hover; `trail` is what a screen adds at the line's end (Desk's state word and one
// action for a start that has no session yet).

import { PlusIcon } from "lucide-react";
import type { ComponentPropsWithRef, ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";

export function NewSessionLine({ name, trail, className, ...rest }: { name: ReactNode; trail?: ReactNode } & ComponentPropsWithRef<"p">) {
  const { t } = useInterfaceTranslation();
  return (
    <p {...rest} className={cn("flex min-w-0 items-center gap-xs text-body text-muted-foreground", className)} data-desk-thread-line="hide" data-desk-hide-part="spawn">
      <PlusIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="shrink-0">{t("desk.part.spawned")}</span>
      {name}
      {trail}
    </p>
  );
}
