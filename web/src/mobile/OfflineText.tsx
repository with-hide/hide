import { Loader2Icon } from "lucide-react";
import { cn } from "../lib/utils";
import { useInterfaceTranslation } from "../i18n/translator";
import { hostedPhone } from "./relayRuntime";
import { noticeText, UNREACHABLE_NOTICE } from "./protocol";
import { usePhone } from "./store";

export function OfflineText() {
  const { t } = useInterfaceTranslation();
  const name = usePhone((s) => s.macName);
  const error = usePhone((s) => s.relayError);
  return hostedPhone() ? t(error === "busy" ? "mobile.relay.busy" : "mobile.relay.offline", { name }) : noticeText(t, UNREACHABLE_NOTICE);
}

/** A list's one status line: the computer is out of reach (`dim`), or its first list is on the way (`waiting`). */
export function ConnectionLine({ dim, waiting, className }: { dim: boolean; waiting: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  if (!dim && !waiting) return null;
  return (
    <div role="status" className={cn("flex items-center gap-sm px-xl py-sm text-body text-subtle-foreground", className)} data-phone-unreachable={dim ? "true" : undefined} data-phone-list-state={dim ? undefined : "connecting"}>
      <Loader2Icon aria-hidden="true" className="size-(--size-icon-lg) shrink-0 animate-spin" />
      <span>{dim ? <OfflineText /> : t("mobile.relay.connecting")}</span>
    </div>
  );
}
