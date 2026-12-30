import { ArrowLeftIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { Button } from "./ui/button";
import { DialogHeader, DialogTitle } from "./ui/dialog";
import { Hint } from "./ui/tooltip";

type Data = Record<`data-${string}`, string | undefined>;

/** The head of a dialog's second page: the way back to its first, its own title, and at the end what it is about. */
export function DialogPageHead({ title, onBack, backDisabled = false, back, children, ...data }: { title: string; onBack?: () => void; backDisabled?: boolean; back: Data; children?: ReactNode } & Data) {
  const { t } = useInterfaceTranslation();
  return (
    <DialogHeader className="flex-row items-center gap-xxs pl-md pr-xxxl" {...data}>
      <Hint label={t("common.back")}>
        <Button type="button" variant="ghost" size="icon-sm" aria-label={t("common.back")} disabled={backDisabled} onClick={onBack} {...back}>
          <ArrowLeftIcon />
        </Button>
      </Hint>
      <DialogTitle className="min-w-0 flex-1 truncate">{title}</DialogTitle>
      {children}
    </DialogHeader>
  );
}
