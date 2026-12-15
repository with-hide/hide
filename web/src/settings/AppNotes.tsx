import { useEffect, useState } from "react";
import { Disclosure, Note, Row } from "../components/settings-rows";
import { Button } from "../components/ui/button";
import { hostBridge, type AppNotesRow } from "../host";
import { useInterfaceTranslation } from "../i18n/client";

/**
 * What Hide learned about each app while Ask with a hotkey worked in it, which the desktop app keeps
 * (`desktop/src/main/ask/notes/`): one quiet line under the switch, opening the list. Nothing is drawn while nothing is
 * kept, so the line never stands empty.
 */
export function AppNotes() {
  const { t } = useInterfaceTranslation();
  const [apps, setApps] = useState<readonly AppNotesRow[]>([]);
  const bridge = hostBridge()?.appNotes;
  // Which delete did not go through: an app's key, or `true` for all of them.
  const [failed, setFailed] = useState<string | true | null>(null);
  useEffect(() => bridge?.onList((kept) => { setApps(kept); setFailed(null); }), [bridge]);
  if (!bridge || apps.length === 0) return null;
  // The app tells the page what is left, so the list never says something is gone that is not.
  const forget = (key?: string) => void bridge.forget(key).then((done) => setFailed(done ? null : (key ?? true)));
  const notDeleted = <Note tone="warn" data-app-notes-failed="true">{t("settings.labs.appNotesFailed")}</Note>;
  return (
    <Disclosure title={t("settings.labs.appNotes", { count: apps.length })} data-app-notes="true">
      {apps.map((app) => (
        <Row
          key={app.key}
          label={app.name}
          detail={<>{app.lines.map((line) => <Note key={line}>{line}</Note>)}{app.tries > 0 ? <Note>{t("settings.labs.appNotesTries", { count: app.tries })}</Note> : null}{failed === app.key ? notDeleted : null}</>}
          data-app-notes-app={app.key}
        >
          <Forget label={t("settings.labs.appNotesForget")} name={t("settings.labs.appNotesForgetOne", { app: app.name })} onForget={() => forget(app.key)} />
        </Row>
      ))}
      <div className="flex items-center justify-end gap-md px-md py-sm">
        {failed === true ? notDeleted : null}
        <Forget label={t("settings.labs.appNotesForgetAll")} name={t("settings.labs.appNotesForgetAll")} onForget={() => forget()} data-app-notes-all="true" />
      </div>
    </Disclosure>
  );
}

/** A delete pressed twice in place, since what is forgotten does not come back; looking elsewhere puts it back. */
function Forget({ label, name, onForget, ...data }: { label: string; name: string; onForget: () => void } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const [sure, setSure] = useState(false);
  return (
    <Button
      size="sm"
      variant={sure ? "destructive" : "ghost"}
      aria-label={sure ? t("settings.labs.appNotesSure") : name}
      onBlur={() => setSure(false)}
      onClick={() => (sure ? (setSure(false), onForget()) : setSure(true))}
      data-app-notes-forget={sure ? "sure" : "first"}
      {...data}
    >
      {sure ? t("settings.labs.appNotesSure") : label}
    </Button>
  );
}
