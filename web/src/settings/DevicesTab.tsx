import { LaptopIcon, PlusIcon, ServerIcon, SmartphoneIcon, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Actions } from "../actions";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../components/ui/alert-dialog";
import { Button } from "../components/ui/button";
import { Dialog, DialogBody, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Group, Note, Row } from "../components/settings-rows";
import { RowButton } from "../components/ui/row-button";
import { latestDraft } from "../editor/draft";
import { useInterfaceTranslation } from "../i18n/client";
import { coreMachineName, isCoreMachine, machineName, registeredName, windowDeviceId, windowFirst } from "../screenMachine";
import { deviceRemovalLines, draftExported, kitRemovalLine, unstoredDeviceDrafts } from "../settings";
import type { Device } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { AddDevice } from "./AddDevice";
import { ComputerLinkDialog } from "./ComputerLink";
import { DeviceTile } from "../components/device-tile";
import { DeviceDetails } from "./DeviceDetails";
import { DeviceRow, type DeviceRowHandlers } from "./DeviceRow";
import { PeerRows } from "./PairingRows";
import { listedDevices, ownWindow } from "../pairing";
import { openPractice } from "../practice/channel";
import { PhoneGroup } from "./PhoneRows";
import { RenameDevice } from "./RenameDevice";
import { KitTerms } from "./MachineKit";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";

/** What Add device shows: its three choices (Doop ③), then the SSH server list (⑥) or the two ways two Hides pair (⑤); a phone goes to the QR window (④). */
type AddStep = "choose" | "ssh" | "hide";

export function DevicesTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const remote = useShellStore((s) => s.rest?.status?.remote);
  const [removing, setRemoving] = useState<Device | null>(null);
  const [allowing, setAllowing] = useState<Device | null>(null);
  const [revoking, setRevoking] = useState<Device | null>(null);
  const [details, setDetails] = useState<Device | null>(null);
  const [renaming, setRenaming] = useState<Device | null>(null);
  const [disconnecting, setDisconnecting] = useState(false);
  // The Add dialog and the step it shows; each step closes itself once what it added is listed or connected.
  const [adding, setAdding] = useState<AddStep | null>(null);
  // The QR window, which Add device › 폰 opens: the one way to pair a phone (operator review 2026-11-23).
  const [pairingPhone, setPairingPhone] = useState(false);
  const phonesRef = useRef<HTMLDivElement>(null);
  // The removal waits for the device's drafts to be stored (B26, B44).
  const [removalBusy, setRemovalBusy] = useState(false);
  const [actedAt, setActedAt] = useState<number | null>(null);
  const deviceError = useErrorSince(actedAt, ["device.", "remote.", "kit."]);
  // Each machine's kit is read once when this tab opens, so a part removed
  // by hand shows without a relaunch (B7).
  const live = useShellStore((s) => s.connection === "live");
  useEffect(() => {
    if (live) actions.checkKit();
  }, [actions, live]);
  const rows = windowFirst(devices);
  const own = windowDeviceId(devices);
  const windowIsNode = !isCoreMachine(devices, own);
  const coreName = coreMachineName(devices, t);
  const localHost = rows.find((device) => device.kind !== "remote")?.host ?? null;
  const localRoot = localHost?.helper_root ?? null;
  const localCliDir = localHost?.cli_dir ?? null;
  // A paired machine's row is its pairing's; its device has none of its own.
  const listed = listedDevices(rows);
  // Adding a machine is this computer's own window's to do (B52).
  const canAdd = useShellStore((s) => ownWindow(s.pairing));
  const registrations = useShellStore((s) => s.rest?.ui_state?.workspace_registrations);
  const editorTabs = useShellStore((s) => s.editor?.tabs);
  const recoveryDrafts = useShellStore((s) => s.recoveryDrafts);
  const exportedDrafts = useShellStore((s) => s.exportedDrafts);
  const bufferWarnings = useShellStore((s) => s.bufferWarnings);
  const released = draftExported(exportedDrafts, latestDraft);
  const removalLines = removing
    ? deviceRemovalLines(removing.id, registrations ?? [], editorTabs ?? [], recoveryDrafts, (tabId) => bufferWarnings.has(tabId) && released(tabId), t)
    : [];
  const unstored = removing ? unstoredDeviceDrafts(removing.id, editorTabs ?? [], bufferWarnings, released) : [];
  // Settings opened to add a device (the rail's `+`, Add a project's host
  // list) or to a phone's settings: done once.
  const request = useUiStore((s) => s.devicesRequest);
  useEffect(() => {
    if (!request || devices === undefined) return;
    useUiStore.getState().clearDevicesRequest();
    if (request === "phones") {
      phonesRef.current?.scrollIntoView({ block: "start" });
      return;
    }
    setAdding("choose");
  }, [request, devices]);
  // hided rechecks the phone checklist while a window shows the tab, this
  // machine's or a paired machine's view, and the pairing code ends with the
  // last one; showing it makes no code and voids none (B58). A restarted
  // daemon has forgotten it, so every live connection says so again.
  useEffect(() => {
    if (!live) return;
    actions.observeMobile(true);
    return () => actions.observeMobile(false);
  }, [actions, live]);
  // A row opened on how its device is connected is folded again when the tab closes, so the next opening reads its machine again.
  useEffect(() => () => useUiStore.getState().closeDevices(), []);
  const closeAdding = useCallback(() => setAdding(null), []);
  const handlers: DeviceRowHandlers = {
    onAct: () => setActedAt(Date.now()),
    onDetails: setDetails,
    onRename: setRenaming,
    onAllow: setAllowing,
    onRevoke: setRevoking,
    onRemove: setRemoving,
    onDisconnect: () => setDisconnecting(true),
  };
  const row = (device: Device) => (
    <DeviceRow
      key={device.id}
      device={device}
      status={remote?.find((line) => line.target_id === device.id)}
      place={{
        name: machineName(devices, device.id, t),
        own: device.id === own,
        windowIsNode,
        coreName,
      }}
      actions={actions}
      handlers={handlers}
    />
  );
  // One group of computers (Doop ①): this computer first, then the Hides it
  // is paired with and the devices it reaches over SSH or WSL; the phones
  // after it. One Add device above them adds any kind.
  const ownRows = listed.filter((device) => device.id === own);
  const otherRows = listed.filter((device) => device.id !== own);
  return (
    <>
      <div className="mb-lg flex items-start justify-between gap-md">
        <p className="min-w-0 break-keep text-body text-muted-foreground" data-devices-intro="true">
          {t("devices.intro")}{" "}
          <Button variant="text" size="inline" className="font-semibold text-foreground" onClick={() => openPractice("connect", true)} data-devices-try="true">
            {t("devices.introTry")} ›
          </Button>
        </p>
        {/* A paired machine's view adds no computer (B52), so its Add device is a phone's: the QR window (D-70, D-76). */}
        <Button
          variant="secondary"
          className="shrink-0"
          onClick={() => {
            if (!canAdd) return setPairingPhone(true);
            setAdding("choose");
          }}
          data-device-add-open="true"
        >
          <PlusIcon aria-hidden="true" />
          {t("devices.addTitle")}
        </Button>
      </div>
      <Group title={t("devices.section.computers")} data-device-section="computers">
        {ownRows.map(row)}
        <PeerRows actions={actions} />
        {otherRows.map(row)}
        {deviceError ? <Row label={<Note tone="error" data-device-error="true" data-core-error={deviceError.kind}>{coreErrorText(deviceError, t)}</Note>} /> : null}
      </Group>
      <div ref={phonesRef} className="scroll-mt-md">
        <PhoneGroup actions={actions} pairing={pairingPhone} onPair={() => setPairingPhone(true)} onPairingClose={() => setPairingPhone(false)} />
      </div>
      {renaming ? (
        <RenameDevice
          id={renaming.id}
          current={machineName(devices, renaming.id, t)}
          description={t("devices.renameDescription")}
          onSave={(name) => {
            setActedAt(Date.now());
            actions.renameDevice(renaming.id, name);
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
      {adding === "choose" && canAdd ? (
        <Dialog open onOpenChange={(next) => { if (!next) closeAdding(); }}>
          <DialogContent showCloseButton className="w-(--size-dialog-wide)" data-add-device-dialog="true">
            <DialogHeader>
              <DialogTitle>{t("devices.addTitle")}</DialogTitle>
            </DialogHeader>
            <DialogBody className="space-y-md">
              <p className="text-body text-muted-foreground">{t("devices.addQuestion")}</p>
              {/* Three choices from the start, the most used first (Doop ③). */}
              <div className="grid grid-cols-3 gap-sm" data-add-choose="true">
                <AddChoice
                  icon={SmartphoneIcon}
                  title={t("devices.addKind.phone")}
                  line={t("devices.addKind.phoneLine")}
                  onPick={() => {
                    closeAdding();
                    setPairingPhone(true);
                  }}
                  data-add-choice="phone"
                />
                <AddChoice icon={ServerIcon} title={t("devices.addKind.ssh")} line={t("devices.addKind.sshLine")} onPick={() => setAdding("ssh")} data-add-choice="ssh" />
                <AddChoice icon={LaptopIcon} title={t("devices.addKind.hide")} line={t("devices.addKind.hideLine")} onPick={() => setAdding("hide")} data-add-choice="hide" />
              </div>
            </DialogBody>
          </DialogContent>
        </Dialog>
      ) : null}
      {adding === "ssh" && canAdd ? (
        <Dialog open onOpenChange={(next) => { if (!next) closeAdding(); }}>
          <DialogContent showCloseButton className="w-(--size-dialog-wide)" data-add-device-dialog="ssh">
            <DialogHeader>
              <DialogTitle>{t("devices.addKind.ssh")}</DialogTitle>
            </DialogHeader>
            <DialogBody>
              <AddDevice
                actions={actions}
                devices={rows}
                helperRoot={localRoot}
                cliDir={localCliDir}
                onClose={closeAdding}
                onShowDevice={(id) => {
                  closeAdding();
                  useUiStore.getState().openDevice(id);
                }}
              />
            </DialogBody>
          </DialogContent>
        </Dialog>
      ) : null}
      {adding === "hide" && canAdd ? <ComputerLinkDialog actions={actions} onClose={closeAdding} /> : null}
      {disconnecting ? (
        <AlertDialog open onOpenChange={(next) => { if (!next) setDisconnecting(false); }}>
          <AlertDialogContent data-core-disconnect-confirm="true">
            <AlertDialogHeader>
              <AlertDialogTitle>{t("coreLink.disconnectTitle", { machine: coreName })}</AlertDialogTitle>
              <AlertDialogDescription>{t("coreLink.disconnectDescription", { machine: coreName })}</AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
              <AlertDialogAction data-core-disconnect-go="true" onClick={() => actions.coreLink("disconnect")}>
                {t("coreLink.disconnectGo")}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      ) : null}
      {details ? <DeviceDetails device={rows.find((device) => device.id === details.id) ?? details} onClose={() => setDetails(null)} /> : null}
      {allowing ? (
        <Dialog open onOpenChange={(next) => { if (!next) setAllowing(null); }}>
          <DialogContent data-device-host-allow-confirm={allowing.id}>
            <DialogHeader>
              <DialogTitle>{t("devices.installTitle", { name: registeredName(allowing) })}</DialogTitle>
            </DialogHeader>
            <DialogBody className="space-y-sm">
              {allowing.host?.state === "identity_changed" ? (
                <p className="text-body text-warning">
                  {t("devices.identityChangedDescription", { alias: allowing.ssh_alias ?? registeredName(allowing) })}
                </p>
              ) : null}
              <KitTerms helperRoot={allowing.host?.helper_root ?? localRoot} cliDir={allowing.host?.cli_dir ?? localCliDir} />
            </DialogBody>
            <DialogFooter>
              <Button variant="secondary" onClick={() => setAllowing(null)}>{t("devices.notNow")}</Button>
              <Button
                data-device-host-allow-go="true"
                onClick={() => {
                  setActedAt(Date.now());
                  actions.setDeviceHostConsent(allowing.id, true);
                  setAllowing(null);
                }}
              >
                {t("devices.allowInstall")}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      ) : null}
      {revoking ? (
        <AlertDialog open onOpenChange={(next) => { if (!next) setRevoking(null); }}>
          <AlertDialogContent data-device-host-revoke-confirm={revoking.id}>
            <AlertDialogHeader>
              <AlertDialogTitle>{t("devices.revokeTitle", { name: registeredName(revoking) })}</AlertDialogTitle>
              <AlertDialogDescription>{t("devices.revokeDescription", { alias: revoking.ssh_alias ?? registeredName(revoking) })}</AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>{t("devices.keepAllowed")}</AlertDialogCancel>
              <AlertDialogAction
                data-device-host-revoke-go="true"
                onClick={() => {
                  setActedAt(Date.now());
                  actions.setDeviceHostConsent(revoking.id, false);
                }}
              >
                {t("devices.revokeHelper")}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      ) : null}
      {removing ? (
        <AlertDialog open onOpenChange={(next) => { if (!next && !removalBusy) setRemoving(null); }}>
          <AlertDialogContent data-device-remove-confirm={removing.id}>
            <AlertDialogHeader>
              <AlertDialogTitle>{t("devices.removeTitle", { name: registeredName(removing) })}</AlertDialogTitle>
              <AlertDialogDescription>{t("devices.removeDescription", { alias: removing.ssh_alias ?? registeredName(removing) })}</AlertDialogDescription>
            </AlertDialogHeader>
            <p className="text-body text-subtle-foreground" data-device-remove-kit={removing.id}>
              {kitRemovalLine(removing, t)}
            </p>
            {removalLines.map((line) => (
              <p key={line} className="text-body text-subtle-foreground" data-device-remove-effect="true">
                {line}
              </p>
            ))}
            {unstored.length > 0 ? (
              <Note tone="warn" data-device-remove-unstored="true">
                {t("devices.unstored", { count: unstored.length, paths: unstored.join(", ") })}
              </Note>
            ) : null}
            <AlertDialogFooter>
              {/* A removal already storing drafts goes out when they land, so it
                  cannot be kept from here. Plain Button, not AlertDialogAction:
                  it has to stay open through the async removal. */}
              <Button variant="secondary" disabled={removalBusy} onClick={() => setRemoving(null)}>{t("devices.keepDevice")}</Button>
              <Button
                variant="destructive"
                disabled={unstored.length > 0 || removalBusy}
                data-device-remove-go="true"
                onClick={() => {
                  const target = removing;
                  setActedAt(Date.now());
                  setRemovalBusy(true);
                  // A draft that failed to store while it was flushed keeps
                  // the dialog open, where its note now names it.
                  void actions
                    .removeDevice(target.id)
                    .then((kept) => {
                      if (kept.length === 0) setRemoving((current) => (current?.id === target.id ? null : current));
                    })
                    .finally(() => setRemovalBusy(false));
                }}
              >
                {removalBusy ? t("devices.storingDrafts") : t("devices.removeNamed", { name: registeredName(removing) })}
              </Button>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      ) : null}
    </>
  );
}

/** One of Add device's three choices: its icon, its name and how it connects, the whole card one press. */
/** One of Add device's three choices: its tile, its name and one line; the What's new devices scene draws the same three. */
export function AddChoice({ icon, title, line, onPick, ...data }: { icon: LucideIcon; title: string; line: string; onPick: () => void } & Record<`data-${string}`, string>) {
  return (
    <RowButton className="h-full flex-col items-start gap-md rounded-md border border-border px-md py-md" onClick={onPick} {...data}>
      <DeviceTile icon={icon} />
      <span className="flex min-w-0 flex-col gap-xxs">
        <span className="text-subhead font-semibold text-foreground">{title}</span>
        <span className="break-keep text-body text-muted-foreground">{line}</span>
      </span>
    </RowButton>
  );
}
