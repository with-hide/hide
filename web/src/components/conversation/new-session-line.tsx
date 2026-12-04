// A new session a conversation's turn started (option B of the activity lines, operator 2026-12-04): a node on the
// message's rail marked with that session's agent logo, its name and `새 세션`, as a session's conversation and a bot's
// thread draw it alike. The name is the screen's own chip, which opens the session and shows its card on hover; `trail`
// is what a screen adds at the line's end (Desk's state word and one action for a start that has no session yet).

import type { ComponentPropsWithRef, ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { RailItem, type RailLink } from "./rail";

/** It takes the props and the ref a hint's trigger hands it, so the command that started the session shows on hover. */
export function NewSessionLine({ name, agent, link, trail, ...rest }: { name: ReactNode; agent: string | null; link: RailLink; trail?: ReactNode } & Omit<ComponentPropsWithRef<"div">, "children">) {
  const { t } = useInterfaceTranslation();
  return (
    <RailItem data-desk-thread-line="hide" data-desk-hide-part="spawn" {...rest} mark={{ agent }} link={link}>
      <p className="flex min-w-0 items-baseline gap-xs">
        <span className="min-w-0 max-w-1/2 shrink truncate font-semibold text-subtle-foreground" data-new-session="true">{name}</span>
        <span className="shrink-0">{t("desk.part.spawned")}</span>
        {trail}
      </p>
    </RailItem>
  );
}
