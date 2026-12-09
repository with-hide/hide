// A new session a conversation's turn started (option D of the new-session line, operator 2026-12-04): a node on the
// message's rail marked ＋, the label `새 세션` first, then the session (a small agent logo and its name in the body
// colour), its project and `›`, so it stands out from the gray steps around it without a box; a session's conversation
// and a bot's thread draw it alike. The name is the screen's own chip (`SessionChip look="marked"`), which shows the
// session's card on hover; a press anywhere on the line goes to the session (`onPress`); `trail` is what a screen adds
// at the line's end (Desk's state word and one action for a start that has no session yet). The phone draws it at its
// own size (`size="phone"`), where its press reaches a finger's height.

import { ChevronRightIcon } from "lucide-react";
import type { ComponentPropsWithRef, ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { RowOverlayButton } from "../ui/row-button";
import { RailItem, type RailLink, type RailSize } from "./rail";

/**
 * `label` names the session for the line's press (its name as words); `project` is the project it works in, null when
 * the screen does not know it; without `onPress` (a start that has no session yet) the line presses to nothing. It takes
 * the props and the ref a hint's trigger hands it, so the command that started the session shows on hover.
 */
export function NewSessionLine({ name, label, project, onPress, link, trail, size = "desktop", className, ...rest }: { name: ReactNode; label: string; project: string | null; onPress?: () => void; link: RailLink; trail?: ReactNode; size?: RailSize } & Omit<ComponentPropsWithRef<"div">, "children">) {
  const { t } = useInterfaceTranslation();
  return (
    <RailItem data-desk-thread-line="hide" data-desk-hide-part="spawn" {...rest} className={cn("group/spawn relative", className)} mark="new" link={link} size={size}>
      {/* On the phone the line is the only way to the session, so it takes focus and a finger's height. */}
      {onPress ? <RowOverlayButton hover={false} tabIndex={size === "phone" ? undefined : -1} reach={size === "phone" ? "touch" : "row"} aria-label={t("desk.mention.open", { name: label })} onClick={onPress} /> : null}
      <p className={cn("relative flex min-w-0 items-baseline gap-xs", onPress && "pointer-events-none")}>
        <span className="shrink-0 font-semibold text-subtle-foreground" data-new-session-label="true">{t("desk.part.spawned")}</span>
        <span className="pointer-events-auto min-w-0 max-w-1/2 shrink truncate text-subtle-foreground" data-new-session="true">{name}</span>
        {project ? <span className="min-w-0 shrink truncate" data-new-session-project="true">{project}</span> : null}
        {onPress ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 self-center group-hover/spawn:text-subtle-foreground" /> : null}
        {trail ? <span className="pointer-events-auto flex shrink-0 items-baseline gap-xs">{trail}</span> : null}
      </p>
    </RailItem>
  );
}
