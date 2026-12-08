// The notice that a paired computer cannot be opened until one side updates
// (PRD device-connect-iroh B22, D-40), in the window's one toast stack and
// never in the strip over a screen. On the computer whose Hide is too old it
// says which computer waits, with Update now; it is also where another
// computer's ask is followed: a computer that opens this one may ask it to
// update, and then the app updates and restarts by itself. On the computer
// that waits it says the other one must update, with Ask to update. Only the
// desktop app updates itself, on its own window; a browser tab, the phone
// and another computer's view of this one show nothing. The press is
// `PeerUpdateAction`, which that computer's screen place offers too.

import { useCallback, useState } from "react";
import type { Actions } from "./actions";
import { Button } from "./components/ui/button";
import { Toast } from "./components/ui/toast";
import { useInterfaceTranslation } from "./i18n/client";
import { ownWindow, pairedMachines, type Peer } from "./pairing";
import { useShellStore } from "./store";
import { offersUpdate, updateNow, useAskedUpdate, useReportAppUpdates, useUpdateStatus, type AppUpdatePhase } from "./updates";

export function PeerUpdateNotice({ actions }: { actions: Actions }) {
  const status = useUpdateStatus();
  const own = useShellStore((s) => ownWindow(s.pairing));
  const daemon = useShellStore((s) => s.daemon?.pid ?? null);
  const peers = useShellStore((s) => pairedMachines(s.rest));
  // The computer whose notice was closed here, and for which side; another one, or the other side, shows again.
  const [closed, setClosed] = useState<string | null>(null);
  // This app's updates, for a computer that opens this one and may update it (with-hide/hide#3786).
  const report = useCallback((phase: AppUpdatePhase, unattended: boolean) => actions.pairing("app_update", { phase, unattended }), [actions]);
  useReportAppUpdates(report, own, daemon);
  const asking = own && status !== null ? peers.filter((peer) => peer.update === "here" || peer.update === "here_asked") : [];
  // An ask made while the two are connected, by that computer or by this
  // one keeping itself matched, is followed with no notice: the app updates
  // and restarts, and nothing is to be pressed here.
  useAskedUpdate(asking.some((peer) => peer.update === "here_asked"));
  const waiting = asking.filter((peer) => !peer.connected);
  // An ask already sent leaves the row's line to say so, and the notice goes.
  const there = own ? peers.filter((peer) => peer.update === "there") : [];
  const here = waiting[0];
  if (here && `here:${here.key}` !== closed) return <Notice peer={here} side="here" actions={actions} onClose={() => setClosed(`here:${here.key}`)} />;
  const peer: Peer | undefined = there[0];
  if (!peer || `there:${peer.key}` === closed) return null;
  return <Notice peer={peer} side="there" actions={actions} onClose={() => setClosed(`there:${peer.key}`)} />;
}

function Notice({ peer, side, actions, onClose }: { peer: Peer; side: "here" | "there"; actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Toast
      level="important"
      data-peer-update-notice={peer.device_id}
      data-peer-update-side={side}
      onDismiss={onClose}
      dismissLabel={t("workspace.dismiss")}
      actions={<PeerUpdateAction peer={peer} actions={actions} />}
    >
      {side === "here" ? t("pairing.notice.updateHere", { name: peer.name }) : t("pairing.notice.updateThere", { name: peer.name })}
    </Toast>
  );
}

/**
 * The press that answers which computer must update, the same in the corner
 * notice and on that computer's screen place (B22): `지금 업데이트` where this
 * computer must and its app can update itself, `업데이트를 받는 중` while it
 * does, `업데이트 요청` where the other must and was not asked yet. Nothing
 * in a window that is not this computer's own app, where the app does not
 * update itself (a build that is not a release, an app it cannot replace
 * where it stands), or once the ask was sent. Both presses are
 * `secondary`: the notice's warning edge is its one color (operator review
 * 2026-12-02).
 */
export function PeerUpdateAction({ peer, actions }: { peer: Peer; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const status = useUpdateStatus();
  const own = useShellStore((s) => ownWindow(s.pairing));
  if (!own) return null;
  if (peer.update === "there") {
    return (
      <Button variant="secondary" size="sm" data-peer-update-ask={peer.device_id} onClick={() => actions.pairing("update", { device: peer.key })}>
        {t("pairing.action.askUpdate")}
      </Button>
    );
  }
  if ((peer.update !== "here" && peer.update !== "here_asked") || status === null || status.phase.kind === "off") return null;
  return offersUpdate(status) ? (
    <Button variant="secondary" size="sm" data-peer-update-now="true" onClick={() => updateNow(status)}>{t("pairing.action.updateHere")}</Button>
  ) : (
    <span className="text-muted-foreground">{t("pairing.notice.updating")}</span>
  );
}
