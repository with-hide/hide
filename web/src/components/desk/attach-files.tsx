import { PaperclipIcon } from "lucide-react";
import { useRef, type ClipboardEvent } from "react";
import type { ComposerTray } from "../../deskComposer";
import { useInterfaceTranslation } from "../../i18n/client";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { Hint } from "../ui/tooltip";

/**
 * 📎 of a box that takes files, with the system's picker behind it: a session's, a bot's and the start panel's. `hint`
 * says why it is off when it is; `onPicked` gives the keyboard back to the box whose words go with the files.
 */
export function AttachFiles({ tray, className, disabled = false, hint, onPicked }: { tray: ComposerTray; className?: string; disabled?: boolean; hint?: string; onPicked?: () => void }) {
  const { t } = useInterfaceTranslation();
  const picker = useRef<HTMLInputElement>(null);
  return (
    <>
      <Hint label={hint ?? t("desk.composer.attach")}>
        <Button variant="ghost" size="icon-sm" className={className} disabled={disabled} aria-label={t("desk.composer.attach")} onClick={() => picker.current?.click()} data-desk-composer-attach="true"><PaperclipIcon /></Button>
      </Hint>
      <Input
        ref={picker}
        type="file"
        multiple
        hidden
        disabled={disabled}
        data-desk-composer-picker="true"
        onChange={(event) => {
          tray.add([...(event.target.files ?? [])]);
          event.target.value = "";
          onPicked?.();
        }}
      />
    </>
  );
}

/** A paste that carries files attaches them to `tray`; words paste as words. */
export function pasteFiles(tray: ComposerTray | null | undefined, event: ClipboardEvent<HTMLElement>): void {
  if (!tray || event.clipboardData.files.length === 0) return;
  event.preventDefault();
  tray.add([...event.clipboardData.files]);
}
