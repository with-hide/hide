import { Loader2Icon } from "lucide-react";
import { cn } from "../lib/utils";
import { useInterfaceTranslation } from "../i18n/translator";
import { outOfReach, quietRetry, usePhone } from "./store";

/** Why the computer is out of reach: the relay is busy, it is being reached again, or by now it has Hide off or sleeps (`link.ts`). */
export function OfflineText() {
  const { t } = useInterfaceTranslation();
  const name = usePhone((s) => s.macName);
  const error = usePhone((s) => s.relayError);
  const away = usePhone((s) => s.away);
  return t(error === "busy" ? "mobile.relay.busy" : away === "unreachable" ? "mobile.relay.offline" : "mobile.relay.reconnecting", { name });
}

/**
 * A screen's one status line: the computer is out of reach, or (`waiting`) nothing of it is here yet and its first list is on the way.
 * `box` is a sheet's, on a fill of its own between the sheet's fields. `list` is a list screen's: it stands in the room a list leaves
 * under its head, so the rows stay where they are as it comes and goes; only what a long name wraps to takes room.
 */
export function ConnectionLine({ waiting = false, box = false, list = false, className }: { waiting?: boolean; box?: boolean; list?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  const dim = usePhone(outOfReach);
  if (!dim && !waiting) return null;
  return (
    <div role="status" className={cn("flex shrink-0 items-center gap-sm px-xl py-sm text-body text-subtle-foreground", box && "rounded-lg bg-secondary px-md", list && "-mt-sm mb-[calc(var(--spacing-sm)_-_max(1lh,var(--size-icon-lg)))] min-h-[max(1lh,var(--size-icon-lg))] py-none", className)} data-phone-unreachable={dim ? "true" : undefined} data-phone-list-state={dim ? undefined : "connecting"}>
      <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) shrink-0 animate-spin" />
      <span className="min-w-0 break-keep">{dim ? <OfflineText /> : t("mobile.relay.connecting")}</span>
    </div>
  );
}

/**
 * The dot beside a screen's title while its computer is being reached and nothing needs saying yet: the one sign of a loss that ends by
 * itself, which moves nothing under it. `on` is for a head that speaks for more than the open computer.
 */
export function LinkDot({ on }: { on?: boolean }) {
  const { t } = useInterfaceTranslation();
  const retrying = usePhone(quietRetry);
  if (!(on ?? retrying)) return null;
  return <span role="img" aria-label={t("mobile.relay.connecting")} className="size-(--size-status-mark) shrink-0 rounded-full bg-muted-foreground motion-safe:animate-working-pulse" data-phone-link-dot="true" />;
}
