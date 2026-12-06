// A connection request's arrival, one notice in the window's corner (PRD
// external-connections B22): `claude-code에서 연결을 요청했어요`, what it asks
// for, and 보기, which opens Settings › 외부 연결. It is keyed by the
// request's line, so a newer request of the same name changes its words and
// rings nothing again; it stays until it is seen, dismissed or the request
// goes. A request already waiting when the window first reads the list is
// its 내 차례 row alone.

import { useEffect, useState } from "react";
import type { Actions } from "../actions";
import { arrivedRequests, showRequestChanged, waitingRequests } from "../connectionRequests";
import { connectionWords, pressOutcome } from "../externalTools";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";
import { NOTICE_LIMIT, useUiStore } from "../ui";
import { ConnectionFace } from "./bot-mark";
import { Button } from "./ui/button";
import { Toast } from "./ui/toast";

export function ConnectionRequestToasts({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const read = useShellStore((s) => s.rest !== null);
  const waiting = useShellStore((s) => waitingRequests(s.rest));
  // The lines that stay quiet: those waiting at the first read, then each one seen or dismissed.
  const [quiet, setQuiet] = useState<ReadonlySet<string> | null>(null);
  if (read && quiet === null) setQuiet(new Set(waiting.map((request) => request.line)));
  useRefusalAnswer();
  if (quiet === null) return null;
  const hush = (line: string) => setQuiet(new Set([...quiet, line]));
  return arrivedRequests(waiting, quiet).slice(-NOTICE_LIMIT).map((request) => {
    const words = connectionWords(t, request);
    return (
      <Toast
        key={request.line}
        level="info"
        data-connection-notice={request.id}
        onDismiss={() => hush(request.line)}
        dismissLabel={t("workspace.dismiss")}
        actions={(
          <Button variant="text" size="inline" data-connection-notice-see={request.id} onClick={() => { hush(request.line); actions.openSettings("externalTools"); }}>
            {t("externalTools.ask.see")}
          </Button>
        )}
      >
        <span className="flex min-w-0 items-start gap-sm">
          <ConnectionFace name={request.name} size="row" />
          <span className="flex min-w-0 flex-col gap-xxs">
            <span className="font-medium text-foreground">{words.arrived}</span>
            <span className="text-muted-foreground">{words.line}</span>
          </span>
        </span>
      </Toast>
    );
  });
}

/** Says so when the request refused from its row had already been replaced (B23): the core then refused nothing. */
function useRefusalAnswer(): void {
  const press = useUiStore((s) => s.refusedRequest);
  const access = useShellStore((s) => s.access);
  useEffect(() => {
    if (!press || !access) return;
    const outcome = pressOutcome(press, access);
    if (outcome.kind === "waiting") return;
    if (outcome.kind === "changed") showRequestChanged(useUiStore.getState().showNotice);
    useUiStore.getState().setRefusedRequest(null);
  }, [press, access]);
}
