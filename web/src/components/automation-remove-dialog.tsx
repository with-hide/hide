import { useInterfaceTranslation } from "../i18n/client";
import type { Automation } from "../snapshot";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "./ui/alert-dialog";

/**
 * An automation's delete confirm (PRD automations B27, design principle 6): what goes, its runs counted, and what
 * stays, with a run going said; no button is the default. The automation screen's `삭제` and a bot's 개요 row menu
 * (mission-134) open it.
 */
export function AutomationRemoveDialog({ automation, open, onOpenChange, onConfirm }: { automation: Automation; open: boolean; onOpenChange: (open: boolean) => void; onConfirm: () => void }) {
  const { t } = useInterfaceTranslation();
  const runs = automation.records.filter((record) => record.kind === "run").length;
  const going = automation.running || automation.records.some((record) => record.kind === "run" && record.opened);
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent data-automation-remove-confirm={automation.id}>
        <AlertDialogHeader>
          <AlertDialogTitle>{t("automationScreen.removeConfirm.title", { name: automation.name, count: runs })}</AlertDialogTitle>
          <AlertDialogDescription>
            {t("automationScreen.removeConfirm.body")}
            {going ? ` ${t("automationScreen.removeConfirm.running")}` : ""}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel data-automation-remove-cancel="true">{t("automationScreen.removeConfirm.cancel")}</AlertDialogCancel>
          <AlertDialogAction onClick={onConfirm} data-automation-remove-yes="true">{t("automationScreen.removeConfirm.confirm")}</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
