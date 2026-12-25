import { Loader2Icon } from "lucide-react";
import { cn } from "../lib/utils";
import { useInterfaceTranslation } from "../i18n/translator";
import { drawsCopy } from "./keptTalk";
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
 * `box` is a sheet's, on a fill of its own between the sheet's fields.
 */
export function ConnectionLine({ waiting = false, box = false, className }: { waiting?: boolean; box?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  const dim = usePhone(outOfReach);
  if (!dim && !waiting) return null;
  return (
    <div role="status" className={cn("flex shrink-0 items-center gap-sm px-xl py-sm text-body text-subtle-foreground", box && "rounded-lg bg-secondary px-md", className)} data-phone-unreachable={dim ? "true" : undefined} data-phone-list-state={dim ? undefined : "connecting"}>
      <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) shrink-0 animate-spin" />
      <span className="min-w-0 break-keep">{dim ? <OfflineText /> : t("mobile.relay.connecting")}</span>
    </div>
  );
}

/**
 * The line of a list screen, in a place of one line's height that is there with or without it, so no row moves as it comes and goes;
 * only what a long name wraps to takes more. The place lies in the head's own room below it and in the `md` of room that whatever
 * stands first under a list's head leaves over itself, so at the plain text size it adds nothing and larger text makes it larger.
 */
export function ListConnectionLine({ waiting }: { waiting?: boolean }) {
  return (
    <div className="-mt-sm -mb-md min-h-[max(1lh,var(--size-icon-lg))] shrink-0 text-body" data-phone-line-place="true">
      <ConnectionLine waiting={waiting} className="py-none" />
    </div>
  );
}

/**
 * The dot beside a screen's title while its computer is being reached and nothing needs saying yet: the one sign of a loss that ends by
 * itself, which moves nothing under it; over a conversation's kept copy it stands until the computer has said its own (`drawsCopy`). `on` is for a head that speaks for more than the open computer.
 */
export function LinkDot({ on }: { on?: boolean }) {
  const { t } = useInterfaceTranslation();
  const retrying = usePhone((s) => quietRetry(s) || (s.connected && drawsCopy(s)));
  if (!(on ?? retrying)) return null;
  return <span role="img" aria-label={t("mobile.relay.connecting")} className="size-(--size-status-mark) shrink-0 rounded-full bg-muted-foreground motion-safe:animate-working-pulse" data-phone-link-dot="true" />;
}
