// Settings › Devices' rows for the Hides this computer is paired with (PRD
// device-connect-iroh B1, B21, B24-B27, B50, B51; mission-127): one row per
// paired machine with its state, and in its menu its name, how the two are
// connected, who opens whom and each direction stopped or removed on its
// own. The link that shares this computer is Add device › Hide가 있는
// 컴퓨터's (`ComputerLink.tsx`). hided owns every value (`pairing.ts`); a
// press sends one `pairing_*` event.

import { MonitorIcon, MoreHorizontalIcon, ServerIcon } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { Actions } from "../actions";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../components/ui/alert-dialog";
import { Button } from "../components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../components/ui/dropdown-menu";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { Note, Row, Status } from "../components/settings-rows";
import { computerName } from "../computers";
import { useUiStore } from "../ui";
import { Hint } from "../components/ui/tooltip";
import { useInterfaceTranslation } from "../i18n/client";
import { guestPaneCount, machinesWithOwnRow, ownWindow, pairedMachines, peerState, type Direction, type PairRequest, type Peer } from "../pairing";
import { useShellStore } from "../store";
import { DeviceNotCarriedLine } from "./DeviceSwitch";
import { DeviceWays, WayBadge } from "./DeviceWays";
import { DeviceListRow } from "./DeviceListRow";
import { peerLine } from "./rowLines";
import { useDeviceSwitch } from "./switchWays";
import { useFirewall } from "./firewall";
import { machineSystem, systemName } from "./agentRows";
import { PeerDetails } from "./DeviceDetails";
import { RenameDevice } from "./RenameDevice";

/** The time now, read again each second while `ticking`. */
export function useNow(ticking: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!ticking) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [ticking]);
  return now;
}

/** The four words two people compare, each with its place, so "the same order" can be checked. */
export function PairWords({ words }: { words: readonly string[] }) {
  const { t } = useInterfaceTranslation();
  return (
    <ol aria-label={t("pairing.words.aria")} className="flex flex-wrap gap-sm" data-pair-words={words.join(" ")}>
      {words.map((word, index) => (
        <li key={`${index}-${word}`} className="flex items-baseline gap-xs rounded-md border border-border bg-card px-md py-sm">
          <span className="text-title font-semibold text-foreground">{word}</span>
          <span className="text-caption text-muted-foreground tabular-nums">{index + 1}</span>
        </li>
      ))}
    </ol>
  );
}

/**
 * One paired machine, drawn as every device is (`DeviceListRow`,
 * mission-127): its system and `● 연결됨`, or the problem as the warning
 * sentence with the one action it offers on this computer's own window
 * (`peerLine`), and ⋯ with Rename, Connection details and each direction's
 * pause and removal. An ask names the machine by its connection id: a
 * device id is what a machine says of itself, and two rows can say the
 * same one.
 * A machine that was a device reached over SSH or WSL and was switched to
 * its own Hide (`Device.switched`) says `서버` beside its name and opens,
 * as a device's row does, on how it is connected; a machine paired by a
 * link has neither. While such a machine is not connected it is read once
 * over the login it was switched through, and a Mac nobody is logged in
 * to says that logging in connects it again.
 */
export function PeerRow({ peer, request, actions, own, onRemove, onDetails, onRename }: { peer: Peer; request: PairRequest | undefined; actions: Actions; own: boolean; onRemove: (peer: Peer, direction: Direction) => void; onDetails: (peer: Peer) => void; onRename: (peer: Peer) => void }) {
  const { t } = useInterfaceTranslation();
  const device = peer.device_id;
  const named = peer.key;
  // The machine's system, as the device the core made of it reports it, else
  // as its last hello said it (a machine that only opens this one has no
  // device); never this computer's own.
  const system = useShellStore((s) => {
    const machine = s.rest?.navigator?.devices?.find((row) => row.peer_key === peer.key);
    return (machine && machineSystem(machine)) || systemName(peer.system);
  });
  const switched = useShellStore((s) => s.rest?.navigator?.devices?.find((row) => row.peer_key === peer.key)?.switched === true);
  const step = useShellStore((s) => s.rest?.navigator?.devices?.find((row) => row.peer_key === peer.key)?.switch_step ?? null);
  const open = useUiStore((s) => switched && s.devicesOpen.includes(device));
  const server = own && switched;
  const switching = useDeviceSwitch(device, actions, server && (open || !peer.connected), open);
  // A switched distribution of this PC is reached inside the one machine
  // (`path: local`), which sleeps with this computer; the snapshot names no
  // distro for a paired machine, so one that is not connected reads as SSH.
  const direct = peer.path === "local" ? "wsl" : "ssh";
  const signedOut = !peer.connected && switching.look?.state === "read" && switching.look.condition.kind === "signed_out";
  const say = peerLine(peer, system, request, signedOut, t);
  const act = (verb: "pause" | "resume" | "retry", direction?: Direction) => actions.pairing(verb, direction ? { device: named, direction } : { device: named });
  const ask = () => {
    if (request) actions.pairing("dismiss_request", { device: named });
    actions.pairing("request", { device: named });
  };
  const action = !own ? null : say.action === "retry" ? (
    <Button variant="secondary" size="sm" data-peer-retry={device} onClick={() => act("retry")}>{t("pairing.action.retry")}</Button>
  ) : say.action === "update_there" ? (
    <Button variant="secondary" size="sm" data-peer-update={device} onClick={() => actions.pairing("update", { device: named })}>{t("pairing.action.updateThere")}</Button>
  ) : say.action === "resume_outgoing" || say.action === "resume_incoming" ? (
    <Button variant="secondary" size="sm" data-peer-resume={device} onClick={() => act("resume", say.action === "resume_outgoing" ? "outgoing" : "incoming")}>{t("pairing.action.resume")}</Button>
  ) : say.action === "remove_outgoing" ? (
    <Button variant="secondary" size="sm" data-peer-forget={device} onClick={() => actions.pairing("remove", { device: named, direction: "outgoing" })}>{t("pairing.action.forget")}</Button>
  ) : say.action === "request" ? (
    <Button variant="secondary" size="sm" data-peer-request-go={device} onClick={ask}>
      {request ? t("pairing.action.requestAgain") : t("pairing.action.request", { name: peer.name })}
    </Button>
  ) : null;
  return (
    <DeviceListRow
      data-peer-row={device}
      data-peer-state={peerState(peer).key}
      data-peer-request={request?.state ?? ""}
      icon={switched ? ServerIcon : MonitorIcon}
      name={peer.name}
      badge={switched ? <WayBadge way="server" deviceId={device} /> : null}
      say={say}
      action={action ?? undefined}
      fold={
        !own
          ? undefined
          : !switched
            ? "none"
            : {
                open,
                onToggle: () => useUiStore.getState().toggleDeviceOpen(device),
                label: t(open ? "devices.ways.close" : "devices.ways.open", { name: peer.name }),
                body: <DeviceWays state={{ deviceId: device, name: peer.name, way: "server", direct, windows: false, connected: peer.connected, look: switching.look, step, pressed: false, onRead: switching.read, onSwitch: switching.press }} actions={actions} />,
              }
      }
      detail={<DeviceNotCarriedLine deviceId={device} />}
      menu={own ? <PeerMenu peer={peer} act={act} actions={actions} onRemove={onRemove} onDetails={onDetails} onRename={onRename} /> : undefined}
    />
  );
}

/** A paired machine's ⋯: Rename, Connection details, then each direction's pause and removal, parted by a line when both exist. */
function PeerMenu({ peer, act, actions, onRemove, onDetails, onRename }: { peer: Peer; act: (verb: "pause" | "resume" | "retry", direction?: Direction) => void; actions: Actions; onRemove: (peer: Peer, direction: Direction) => void; onDetails: (peer: Peer) => void; onRename: (peer: Peer) => void }) {
  const { t } = useInterfaceTranslation();
  const device = peer.device_id;
  return (
    <DropdownMenu>
      <Hint label={t("pairing.menu.aria", { name: peer.name })}>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon-sm" aria-label={t("pairing.menu.aria", { name: peer.name })} data-peer-menu={device}>
            <MoreHorizontalIcon />
          </Button>
        </DropdownMenuTrigger>
      </Hint>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onSelect={() => onRename(peer)} data-peer-rename={device}>{t("devices.renameMenu")}</DropdownMenuItem>
        <DropdownMenuItem onSelect={() => onDetails(peer)} data-peer-details={device}>{t("devices.detailsMenu")}</DropdownMenuItem>
        <DropdownMenuSeparator />
        {peer.opens != null && peer.opens !== "unpaired" && peer.opens !== "removing" ? (
          <>
            {peer.opens === "paused" ? (
              <DropdownMenuItem onSelect={() => act("resume", "outgoing")} data-peer-resume-outgoing={device}>{t("pairing.menu.resumeOutgoing")}</DropdownMenuItem>
            ) : (
              <DropdownMenuItem onSelect={() => act("pause", "outgoing")} data-peer-pause-outgoing={device}>{t("pairing.menu.pauseOutgoing")}</DropdownMenuItem>
            )}
            <DropdownMenuItem variant="destructive" onSelect={() => onRemove(peer, "outgoing")} data-peer-remove-outgoing={device}>{t("pairing.menu.removeOutgoing")}</DropdownMenuItem>
          </>
        ) : null}
        {peer.opens != null && peer.opened_by != null ? <DropdownMenuSeparator /> : null}
        {peer.opened_by != null ? (
          <>
            {peer.opened_by === "paused" ? (
              <DropdownMenuItem onSelect={() => act("resume", "incoming")} data-peer-resume-incoming={device}>{t("pairing.menu.resumeIncoming")}</DropdownMenuItem>
            ) : (
              <DropdownMenuItem onSelect={() => act("pause", "incoming")} data-peer-pause-incoming={device}>{t("pairing.menu.pauseIncoming")}</DropdownMenuItem>
            )}
            <DropdownMenuItem variant="destructive" onSelect={() => onRemove(peer, "incoming")} data-peer-remove-incoming={device}>{t("pairing.menu.removeIncoming")}</DropdownMenuItem>
          </>
        ) : null}
        {peer.opens === "unpaired" || peer.opens === "removing" ? (
          <DropdownMenuItem variant="destructive" onSelect={() => actions.pairing("remove", { device: peer.key, direction: "outgoing" })} data-peer-forget-menu={device}>{t("pairing.action.forget")}</DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * Windows lets same-network machines reach this PC directly only through
 * its firewall rules; while they are missing the line says the connection
 * goes through the relay, and [Allow] asks Windows again (B32).
 */
export function FirewallRow({ asking, onAllow }: { asking: boolean; onAllow: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Row
      data-pair-firewall="missing"
      label={
        <>
          <Status tone="warn">{t("pairing.firewall.blocked")}</Status>
          <Note>{t("pairing.firewall.caption")}</Note>
        </>
      }
    >
      <Button variant="secondary" size="sm" data-pair-firewall-allow="true" disabled={asking} onClick={onAllow}>
        {t("pairing.firewall.allow")}
      </Button>
    </Row>
  );
}

/**
 * What becomes of the work a removed machine ran on this computer (B26,
 * B60). It stays by default and shows on this computer's screen only; while
 * that machine has terminals here (`navigator.guest_panes`) the operator
 * may end them with the removal instead, which needs no connection to that
 * machine. With none there is nothing to end, and the one answer is said.
 */
function RemovedWork({ panes, end, onEnd }: { panes: number; end: boolean; onEnd: (end: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  if (panes === 0) {
    return (
      <div className="space-y-xs" data-peer-remove-work="keep">
        <div className="text-body text-subtle-foreground">{t("pairing.remove.workTitle")}</div>
        <div className="text-body text-foreground">{t("pairing.remove.workKeep")}</div>
        <Note>{t("pairing.remove.workKeepNote")}</Note>
      </div>
    );
  }
  const choices = [
    { value: "keep", label: t("pairing.remove.workKeep"), note: t("pairing.remove.workKeepNote") },
    { value: "end", label: t("pairing.remove.workEnd"), note: t("pairing.remove.workEndNote", { count: panes }) },
  ];
  return (
    <div className="space-y-xs" data-peer-remove-work={end ? "end" : "keep"}>
      <div className="text-body text-subtle-foreground">{t("pairing.remove.workTitle")}</div>
      <RadioGroup value={end ? "end" : "keep"} onValueChange={(value) => onEnd(value === "end")} aria-label={t("pairing.remove.workTitle")} className="gap-xs">
        {choices.map((choice) => (
          <label key={choice.value} className="flex cursor-pointer items-start gap-sm" data-peer-remove-choice={choice.value}>
            <RadioGroupItem value={choice.value} aria-label={choice.label} className="mt-xxs" />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className="text-body text-foreground">{choice.label}</span>
              <Note>{choice.note}</Note>
            </span>
          </label>
        ))}
      </RadioGroup>
    </div>
  );
}

/**
 * The paired machines' rows in Settings › Devices' one group of other
 * devices (B24, B52; operator review 2026-11-23): the firewall row while
 * Windows blocks direct connections, every paired machine with its actions,
 * and the windows its menu opens (details, rename, the confirm a removal
 * asks). The share window opens from this computer's own row.
 */
export function PeerRows({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const own = useShellStore((s) => ownWindow(s.pairing));
  const paired = useShellStore((s) => pairedMachines(s.rest));
  const listed = useMemo(() => machinesWithOwnRow(paired), [paired]);
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  // A machine goes by its one name (`computerName`), as on the rail, the
  // window's top row and its own screen.
  const peers = useMemo(
    () =>
      listed.map((peer) => {
        const name = computerName(devices, peer, t);
        return name !== peer.name ? { ...peer, name } : peer;
      }),
    [listed, devices, t],
  );
  const requests = useShellStore((s) => s.pairing?.requests);
  const sharing = useShellStore((s) => s.pairing?.offer != null);
  const [removing, setRemoving] = useState<{ peer: Peer; direction: Direction; end: boolean } | null>(null);
  const [details, setDetails] = useState<Peer | null>(null);
  const [renaming, setRenaming] = useState<Peer | null>(null);
  // The terminals the machine being removed runs on this computer.
  const removingPanes = useShellStore((s) => (removing ? guestPaneCount(s.rest, removing.peer.key) : 0));
  const opened = sharing || peers.length > 0;
  const firewall = useFirewall(own && opened);
  return (
    <>
      {own && opened && firewall.state === "missing" ? <FirewallRow asking={firewall.asking} onAllow={firewall.allow} /> : null}
      {peers.map((peer) => (
        <PeerRow
          key={peer.key}
          peer={peer}
          request={requests?.find((request) => request.key === peer.key)}
          actions={actions}
          own={own}
          onRemove={(target, direction) => setRemoving({ peer: target, direction, end: false })}
          onDetails={setDetails}
          onRename={setRenaming}
        />
      ))}
      {details ? <PeerDetails peer={peers.find((peer) => peer.key === details.key) ?? details} onClose={() => setDetails(null)} /> : null}
      {renaming ? (
        <RenameDevice
          id={renaming.device_id}
          current={renaming.name}
          chosen={renaming.named === true}
          description={t("devices.renameDescription")}
          onSave={(name) => actions.pairing("rename", { device: renaming.key, name })}
          onClose={() => setRenaming(null)}
        />
      ) : null}
      {removing ? (
        <AlertDialog open onOpenChange={(next) => { if (!next) setRemoving(null); }}>
          <AlertDialogContent data-peer-remove-confirm={`${removing.peer.device_id}:${removing.direction}`}>
            <AlertDialogHeader>
              <AlertDialogTitle>{t(removing.direction === "incoming" ? "pairing.remove.incomingTitle" : "pairing.remove.outgoingTitle", { name: removing.peer.name })}</AlertDialogTitle>
              <AlertDialogDescription className="break-keep">{t(removing.direction === "incoming" ? "pairing.remove.incomingDescription" : "pairing.remove.outgoingDescription")}</AlertDialogDescription>
            </AlertDialogHeader>
            {removing.direction === "incoming" ? (
              <RemovedWork panes={removingPanes} end={removing.end} onEnd={(end) => setRemoving({ ...removing, end })} />
            ) : null}
            <AlertDialogFooter>
              <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
              <AlertDialogAction
                data-peer-remove-go="true"
                onClick={() =>
                  actions.pairing("remove", {
                    device: removing.peer.key,
                    direction: removing.direction,
                    // Sent only when chosen while there is work to end.
                    ...(removing.direction === "incoming" && removing.end && removingPanes > 0 ? { end_work: true } : {}),
                  })
                }
              >
                {t("pairing.remove.go")}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      ) : null}
    </>
  );
}
