import { FolderOpenIcon } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import type { Actions } from "./actions";
import { Button } from "./components/ui/button";
import { Dialog, DialogBody, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "./components/ui/dialog";
import { Input } from "./components/ui/input";
import { Hint } from "./components/ui/tooltip";
import { addFailure, answerOf } from "./gathered";
import { hostBridge } from "./host";
import { useInterfaceTranslation } from "./i18n/client";
import { windowDeviceId } from "./screenMachine";
import { useShellStore } from "./store";

/** The longest name a page takes, as the core cuts it (`MAX_NAME_CHARS`). */
const NAME_LIMIT = 120;

/**
 * `HTML이나 주소 붙이기`: one field for a web address or an HTML file's path,
 * with the system's own file picker in a desktop window of the device shown,
 * and a name when the page needs one. With `replace` it points a pinned page
 * whose file is gone at another, which keeps its place and its name.
 */
export function AddPageDialog({ deviceId, replace, actions, onClose }: { deviceId: string; replace?: string; actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const [what, setWhat] = useState("");
  const [name, setName] = useState("");
  const [requestId, setRequestId] = useState<string | null>(null);
  // What this window itself refused, before the core was asked.
  const [refused, setRefused] = useState<string | null>(null);
  const answer = useShellStore((s) => answerOf(s.rest?.dashboard, requestId));
  const picks = useShellStore((s) => hostBridge()?.pickPage !== undefined && windowDeviceId(s.rest?.navigator?.devices) === deviceId);
  const waiting = requestId !== null && answer === null;
  const reason = refused ?? answer?.reason ?? null;
  useEffect(() => {
    if (answer && !answer.reason) onClose();
  }, [answer, onClose]);
  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    if (waiting || !what.trim()) return;
    setRefused(null);
    const sent = await actions.addGathered(deviceId, what, { name: name.trim() || undefined, replace });
    if ("requestId" in sent) setRequestId(sent.requestId);
    else setRefused(sent.refused);
  };
  const title = t(replace ? "gathered.chooseAgain" : "gathered.add");
  return (
    <Dialog open onOpenChange={(open) => { if (!open) onClose(); }}>
      <DialogContent data-gathered-dialog={replace ?? "add"}>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription className="break-keep">{t("gathered.addNote")}</DialogDescription>
        </DialogHeader>
        <form onSubmit={(event) => void submit(event)}>
          <DialogBody className="flex flex-col gap-md">
            <Input
              autoFocus
              mono
              aria-label={t("gathered.addWhat")}
              aria-invalid={reason !== null || undefined}
              placeholder={t("gathered.addWhat")}
              value={what}
              spellCheck={false}
              autoComplete="off"
              onChange={(event) => { setWhat(event.target.value); setRefused(null); setRequestId(null); }}
              end={picks ? (
                <Hint label={t("gathered.pickFile")}>
                  <Button type="button" variant="row-action" size="icon-xs" onClick={() => void actions.pickGatheredFile().then((path) => { if (path) { setWhat(path); setRefused(null); setRequestId(null); } })} data-gathered-pick="true"><FolderOpenIcon /></Button>
                </Hint>
              ) : undefined}
              data-gathered-what="true"
            />
            {replace ? null : <Input aria-label={t("gathered.addName")} placeholder={t("gathered.addName")} maxLength={NAME_LIMIT} value={name} onChange={(event) => setName(event.target.value)} data-gathered-add-name="true" />}
            {reason ? <p role="alert" className="text-caption text-destructive" data-gathered-refused={reason}>{addFailure(reason, t)}</p> : null}
          </DialogBody>
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={onClose}>{t("common.cancel")}</Button>
            <Button type="submit" disabled={waiting || !what.trim()} data-gathered-submit="true">{replace ? t("gathered.chooseAgain") : t("gathered.addSubmit")}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
