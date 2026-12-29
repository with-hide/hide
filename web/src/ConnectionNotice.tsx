// What the window waits on while its core does not answer, in the corner every
// notice stands in, so the screen under it never moves (docs/ui-behavior/workspace.md,
// Notices). `connection.ts` says the words and when they are said.

import { useSyncExternalStore } from "react";
import type { Actions } from "./actions";
import { Button } from "./components/ui/button";
import { Toast, TOAST_INFO_MS } from "./components/ui/toast";
import { connectionNote, noteShown } from "./connection";
import { useInterfaceTranslation } from "./i18n/client";
import { readViewer, subscribeViewer } from "./remoteView";
import { coreMachineName } from "./screenMachine";
import { FixCommand } from "./settings/FixCommand";
import { SignInPrompt } from "./settings/SignInPrompt";
import { useShellStore } from "./store";

export function ConnectionNotice({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const connection = useShellStore((s) => s.connection);
  const refused = useShellStore((s) => s.refused);
  const link = useShellStore((s) => s.coreLink);
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const away = useShellStore((s) => s.away);
  const keysUnsent = useShellStore((s) => s.keysUnsent);
  const setKeysUnsent = useShellStore((s) => s.setKeysUnsent);
  const shownAs = useSyncExternalStore(subscribeViewer, readViewer, () => null)?.name ?? null;
  const note = connectionNote({ connection, refused, link, coreMachine: coreMachineName(devices, t), shownAs }, t);
  if (!note) {
    // Keys lost just before the connection came back are still told long enough to read.
    return keysUnsent ? (
      <Toast key="unsent" level="info" timeout={TOAST_INFO_MS} onDismiss={() => setKeysUnsent(false)} dismissLabel={t("workspace.dismiss")} data-connection-notice="unsent">
        {t("shell.connection.keysUnsent")}
      </Toast>
    ) : null;
  }
  if (!noteShown(note, away, keysUnsent)) return null;
  const under = keysUnsent ? t("shell.connection.keysUnsent") : note.asks ? null : t("shell.connection.leaves");
  return (
    <Toast
      key="waiting"
      level={note.asks ? "important" : "info"}
      busy={!note.asks}
      className="pr-md"
      data-connection-notice="waiting"
      data-connection={note.kind}
      actions={
        note.action || note.command ? (
          <>
            {note.command ? <FixCommand command={note.command} what="ssh command" actions={actions} data-core-link-command={note.command} /> : null}
            {note.action === "reconnect" ? (
              <Button variant="secondary" size="sm" data-core-reconnect="true" onClick={() => actions.coreLink("reconnect")}>
                {t("coreLink.reconnect")}
              </Button>
            ) : null}
            {note.action === "retry" || note.action === "sign_in" ? (
              // A sign-in's Retry reads Sign in, as the device row's does: it starts the dial that may ask.
              <Button variant="secondary" size="sm" data-core-retry={note.action} onClick={() => actions.coreLink("retry")}>
                {note.action === "sign_in" ? t("devices.signIn.start") : t("common.retry")}
              </Button>
            ) : null}
          </>
        ) : null
      }
    >
      <div>{note.text}</div>
      {under ? <div className="text-muted-foreground">{under}</div> : null}
      {/* What ssh asks the dial the operator's connect or Retry started, as on a device's row (PRD system-ssh-device-link B33). */}
      {note.signIn ? (
        <div className="pt-xs" data-core-link-sign-in={note.signIn.kind}>
          <SignInPrompt id="core-link" wait={note.signIn} actions={actions} answer={(question, reply) => actions.answerCoreLinkSignIn(question, reply)} />
        </div>
      ) : null}
    </Toast>
  );
}
