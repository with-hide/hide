// Add device › SSH 서버 (PRD settings-cleanup D-19, B50 to B53; mission-127,
// Doop ⑥): the account's ssh config Hosts to choose from, each with the
// address ssh resolves it to. A Host's device is named after the Host, which
// ⋯ › 이름 바꾸기 changes later, and only that name and the alias are stored.
// Username, port and key stay in ssh's own config, so there is no input for
// them. On Windows this PC's WSL distributions are listed first, under the
// same consent (PRD wsl-device B4); a distribution's device takes the name
// the core gives it (D-20). The list is hided's (`status.ssh_hosts`), asked
// for when the dialog opens. What adding puts on a machine is one line link
// under the list.
//
// A chosen Host is asked, over an ssh that asks nobody, whether a Hide of
// its own runs there and, when none does, whether one can be started there
// (PRD device-connect-iroh B7; `addWay.ts`). Under the chosen row one card
// says what it was read as and holds its press: connected as a server where
// it can be (operator decision 2026-11-28), paired with the Hide it runs,
// which installs nothing there, or added and switched with a Hide started
// there, with `SSH로만 추가` beside it; one that cannot be says why in one
// line and is added over SSH. A chosen distribution is asked the same
// through wsl.exe (D-27), which starts it when it is off (B43): one whose own
// Hide runs is connected to, any other is added and used over WSL until its
// row connects it.

import { useEffect, useId, useState, type ReactNode } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "../components/ui/popover";
import type { Actions } from "../actions";
import { Button } from "../components/ui/button";
import { RadioGroup, RadioGroupItem } from "../components/ui/radio-group";
import { Note, Status } from "../components/settings-rows";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import type { Device } from "../snapshot";
import { chosenDistro, defaultDeviceName, hostChoices, pickableAliases, wslChoices, type HostChoice, type WslChoice } from "../sshHosts";
import { useShellStore } from "../store";
import { coreErrorText } from "../coreError";
import { refusalKey, sshLookLine, type PairingResult } from "../pairing";
import { useUiStore } from "../ui";
import { addWay, systemName, type AddWay, type HostAnswer } from "./addWay";
import { SwitchSteps } from "./DeviceWays";
import type { SwitchOutcome } from "./switchWays";
import { useRefusalSince } from "../errorSince";

const HOST_EXAMPLE = "Host studio\n  HostName studio.local\n  User you";

export function AddDevice({ actions, devices, helperRoot, cliDir, onClose, onShowDevice }: { actions: Actions; devices: Device[]; helperRoot: string | null; cliDir: string | null; onClose: () => void; onShowDevice?: (deviceId: string) => void }) {
  const { t } = useInterfaceTranslation();
  const hosts = useShellStore((s) => s.rest?.status?.ssh_hosts);
  const answered = useShellStore((s) => s.pairingResult);
  // What the chosen Host or distribution answered, and the press that
  // connects it as a server: a pairing with the Hide it runs, or a Hide
  // started there (`add_server`).
  const [look, setLook] = useState<{ alias: string; request: string; answer: HostAnswer } | null>(null);
  // `ended` is an `add_server` answer for a device it added and did not
  // switch, held until the snapshot lists that device, which hided may
  // send after the answer.
  const [pairing, setPairing] = useState<{ request: string; alias: string; verb: "pair" | "add_server"; refused: string | null; ended: PairingResult | null } | null>(null);
  useEffect(() => {
    if (!answered?.request_id) return;
    if ((answered.verb === "look_ssh" || answered.verb === "look_wsl") && answered.request_id === look?.request && !look.answer.answered) {
      const answer: HostAnswer = answered.ok
        ? { answered: true, looked: answered.looked ?? null, system: answered.system ?? null, leaves: answered.leaves ?? null, condition: answered.condition ?? null }
        : { answered: true, looked: null, system: null, leaves: null, condition: null };
      setLook({ ...look, answer });
    }
    if (answered.request_id !== pairing?.request || pairing.refused !== null || pairing.ended !== null) return;
    const refused = () => setPairing({ ...pairing, refused: answered.reason ?? "" });
    if (answered.verb === "pair_ssh" || answered.verb === "pair_wsl") {
      if (answered.ok) onClose();
      else refused();
    } else if (answered.verb === "add_server") {
      // A machine never added says why here; one added over SSH and not
      // switched opens its row, where the switch can be pressed again.
      if (answered.ok && answered.switch === "done") onClose();
      else if ((!answered.ok && answered.added !== true) || !onShowDevice) refused();
      else setPairing({ ...pairing, ended: answered });
    }
  }, [answered, look, pairing, onClose, onShowDevice]);
  // The added device's row opens once the snapshot lists it, before or
  // after the answer, with how the press ended.
  useEffect(() => {
    const ended = pairing?.ended;
    if (!ended || !onShowDevice) return;
    const device = devices.find((row) => row.id === ended.device_id) ?? devices.find((row) => row.ssh_alias === pairing.alias);
    if (!device) return;
    const outcome = serverAddOutcome(ended);
    if (outcome) useUiStore.getState().setSwitchOutcome(device.id, outcome);
    setPairing(null);
    onShowDevice(device.id);
  }, [pairing, devices, onShowDevice]);
  const [alias, setAlias] = useState<string | null>(null);
  // The core gives a new device its id (its machine's own, once it first
  // connects), so the dialog waits for the alias or distribution it added.
  const [submitted, setSubmitted] = useState<{ alias: string | null; distro: string | null; at: number } | null>(null);
  const error = useRefusalSince(submitted?.at ?? null, ["device."]);
  const choices = hostChoices(hosts?.hosts ?? []);
  const distributions = wslChoices(hosts?.wsl ?? []);
  const pickable = [...distributions.filter((choice) => choice.kind === "available").map((choice) => choice.value), ...pickableAliases(choices)];
  // The dialog opening is the one request: hided reads the config then, not on a timer.
  useEffect(() => {
    actions.listSshHosts();
  }, [actions]);
  // A Host that stopped being pickable while chosen (the list was read again) is no longer chosen.
  const chosen = alias !== null && pickable.includes(alias) ? alias : null;
  const distro = chosen === null ? null : chosenDistro(chosen);
  // A Host's device is named after the Host (Doop ⑥): there is no name to
  // write here, and ⋯ › 이름 바꾸기 renames it once it is listed; a
  // distribution's is the core's, and a pairing keeps the name that machine
  // gives itself.
  const name = chosen === null || distro !== null ? "" : defaultDeviceName(chosen);
  const added = submitted ? devices.some((device) => (submitted.distro !== null ? device.wsl_distro === submitted.distro : device.ssh_alias === submitted.alias)) : false;
  // An added device closes the dialog: its row is listed now.
  useEffect(() => {
    if (added) onClose();
  }, [added, onClose]);
  const answer: HostAnswer = look !== null && look.alias === chosen ? look.answer : { answered: false };
  // A Host's way (operator decision 2026-11-28); a distribution keeps the
  // form it had: connected to when its own Hide runs, else added.
  const way = chosen === null ? null : distro === null ? addWay(answer) : null;
  const looked = answer.answered ? answer.looked : null;
  const lookLine = distro === null ? null : sshLookLine(looked);
  const connects = way?.kind === "connect" || (distro !== null && looked?.state === "ready");
  const running = pairing !== null && pairing.refused === null;
  const pending = (submitted !== null && !added && error === null) || running;
  // Until the Host answered, a press would add a machine that runs its own
  // Hide as a helper device: the press waits for the answer.
  const looking = chosen !== null && !answer.answered;
  const blocked = pending || looking || chosen === null;
  // An added machine's row opens that device's row, where its 서버로 연결 is, when the dialog sits on Settings › Devices.
  const shown = (device: Device | undefined) => (device && onShowDevice ? () => onShowDevice(device.id) : null);
  const choose = (next: string) => {
    setAlias(next);
    setPairing(null);
    const picked = chosenDistro(next);
    const request = `look-${Date.now()}`;
    setLook({ alias: next, request, answer: { answered: false } });
    if (picked === null) actions.pairing("look_ssh", { alias: next, request_id: request });
    else actions.pairing("look_wsl", { distro: picked, request_id: request });
  };
  // Adding over SSH or wsl.exe is where the whole kit is agreed to, once
  // (PRD device-parity D-12): what Hide installs is the dialog's one-line
  // link (`설치되는 것 ›`). A device added so is used over that login until
  // the operator connects it as a server from its row (operator decision
  // 2026-11-24): the Add never ends without the device.
  const addOverLogin = () => {
    if (pending || looking || chosen === null) return;
    if (distro !== null) {
      setSubmitted({ alias: null, distro, at: Date.now() });
      actions.registerWslDevice(distro);
    } else {
      setSubmitted({ alias: chosen, distro: null, at: Date.now() });
      actions.registerDevice(name, chosen, { hostConsent: true });
    }
  };
  const submit = () => {
    if (blocked || chosen === null) return;
    const request = `pair-${Date.now()}`;
    if (connects) {
      setPairing({ request, alias: chosen, verb: "pair", refused: null, ended: null });
      if (distro !== null) actions.pairing("pair_wsl", { distro, request_id: request });
      else actions.pairing("pair_ssh", { alias: chosen, request_id: request });
      return;
    }
    // The press is the consent to Hide's helper and to a Hide started there, as the button says.
    if (way?.kind === "install") {
      setPairing({ request, alias: chosen, verb: "add_server", refused: null, ended: null });
      actions.pairing("add_server", { alias: chosen, name, request_id: request });
      return;
    }
    addOverLogin();
  };
  // Until hided has answered there is nothing to choose; an answer with no Host says what to add (B52).
  const reading = hosts === undefined || ((hosts.state === "idle" || hosts.state === "loading") && hosts.hosts.length === 0 && distributions.length === 0);
  if (reading) return <Note tone="pending" data-ssh-hosts-state="loading">{t("devices.hostsLoading")}</Note>;
  const unreadable = hosts.wsl_problem === "unreadable" ? <Note tone="warn" data-wsl-problem="unreadable">{t("devices.wsl.unreadable")}</Note> : null;
  if (choices.length === 0 && distributions.length === 0) return <>{unreadable}<NoHosts helperRoot={helperRoot} cliDir={cliDir} /></>;
  const server = way?.kind === "connect" || way?.kind === "install";
  const primary = way === null ? (connects ? t("pairing.add.connect") : t("common.add")) : way.kind === "install" ? t("pairing.add.installConnect") : way.kind === "ssh" ? t("pairing.add.connect") : t("devices.ways.server");
  // What the chosen Host or distribution is read as, and its one press with SSH alone beside it, under the chosen row (Doop ⑥).
  const card =
    chosen === null ? null : (
      <HostCard data-add-device-card={chosen}>
        {looking ? <Status tone="pending" data-ssh-look="looking">{t("pairing.ssh.looking")}</Status> : null}
        {lookLine ? <Status tone={lookLine.tone} data-ssh-look={looked?.state}>{t(lookLine.key)}</Status> : null}
        {way && way.kind !== "looking" ? <HostRead way={way} name={name} /> : null}
        {running && pairing?.verb === "add_server" ? <SwitchSteps name={name} current={devices.find((device) => device.ssh_alias === chosen)?.switch_step ?? "checking"} /> : null}
        {pairing?.refused != null ? <Note tone="warn" data-ssh-pair-refused={pairing.refused}>{t(refusalKey(pairing.refused) ?? "pairing.failed.ended")}</Note> : null}
        {error ? <Note tone="error" data-add-device-error="true" data-core-error={error.kind}>{coreErrorText(error, t)}</Note> : null}
        {looking ? null : (
          <div className="flex flex-wrap items-center gap-md">
            <Button disabled={blocked} onClick={submit} data-add-device={connects ? "connect" : way?.kind === "install" ? "server" : "true"}>
              {running ? t("pairing.ssh.connecting") : pending ? t("devices.adding") : primary}
            </Button>
            {/* The other way, SSH alone, as words beside the press (operator decision 2026-11-28). */}
            {server && !running ? (
              <Button variant="text" size="inline" disabled={pending} onClick={addOverLogin} data-add-device-over-ssh="true">
                {t("pairing.add.sshOnly")}
              </Button>
            ) : null}
          </div>
        )}
      </HostCard>
    );
  return (
    <div className="space-y-md" data-add-device-form="true">
      <p className="break-keep text-body text-muted-foreground">{t(distributions.length > 0 ? "devices.addDescriptionWsl" : "devices.addDescription")}</p>
      <RadioGroup
        value={chosen ?? ""}
        onValueChange={choose}
        aria-label={t("devices.hostsAria")}
        className="gap-none divide-y divide-border rounded-md border border-border bg-card"
        data-ssh-hosts-state={hosts.state}
      >
        {distributions.map((choice) => (
          <div key={choice.value}>
            <WslRow choice={choice} disabled={pending} onShow={shown(choice.kind === "added" ? devices.find((device) => device.wsl_distro === choice.distro) : undefined)} />
            {choice.value === chosen ? card : null}
          </div>
        ))}
        {choices.map((choice) => (
          <div key={choice.alias}>
            <HostRow choice={choice} disabled={pending} onShow={shown(choice.kind === "added" ? addedHost(devices, choice.alias, choice.name) : undefined)} />
            {choice.alias === chosen ? card : null}
          </div>
        ))}
      </RadioGroup>
      {unreadable}
      {hosts.truncated ? <Note>{t("devices.hostsTruncated", { count: hosts.hosts.length })}</Note> : null}
      <div className="flex flex-wrap items-baseline justify-between gap-x-md gap-y-xs">
        <Note data-ssh-hosts-hint="true">{t("devices.notListed")}</Note>
        <WhatInstalls helperRoot={helperRoot} cliDir={cliDir} />
      </div>
    </div>
  );
}

/**
 * How a pressed `add_server` that did not switch the device ends on its
 * row: another computer switched it first, or a step failed. A machine the
 * rule left, or one that has not connected yet, says so on the row's own
 * read and line.
 */
function serverAddOutcome(answered: PairingResult): SwitchOutcome | null {
  if (answered.ok) return answered.switch === "held" ? { kind: "held", by: answered.by ?? "", terminals: answered.terminals ?? null } : null;
  if (answered.reason === "added_not_connected" || answered.reason === "switch_running") return null;
  return { kind: "failed", reason: answered.reason ?? "" };
}

/** The card under the chosen Host's row (Doop ⑥): what it was read as and its one press, set in under the radio. */
export function HostCard({ children, ...data }: { children: ReactNode } & Record<`data-${string}`, string>) {
  return <div className="ml-[calc(var(--size-icon)+var(--spacing-md))] mr-md mb-sm space-y-sm rounded-md bg-secondary px-md py-sm" {...data}>{children}</div>;
}

/**
 * What the chosen Host was read as, in one line before the press (Doop ⑥):
 * its system and whether Hide is there, and what connecting it as a server
 * does; a Host that cannot be a server says why, as a fact to read, not a
 * warning (operator decision 2026-11-28).
 */
export function HostRead({ way, name }: { way: Exclude<AddWay, { kind: "looking" }>; name: string }) {
  const { t } = useInterfaceTranslation();
  const system = way.kind === "ssh" ? null : systemName(way.system);
  const read =
    way.kind === "connect"
      ? t(way.then === "start" ? "pairing.add.hasHideStopped" : way.then === "update" ? "pairing.add.hasHideOlder" : "pairing.add.hasHide")
      : way.kind === "install"
        ? t("pairing.add.noHide")
        : way.reason
          ? t(way.reason)
          : null;
  if (read === null) return null;
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-add-way={way.kind}>
      <p className="break-keep text-body text-foreground" data-add-way-read={way.kind}>{system ? `${system} · ${read}` : read}</p>
      {/* Said before the press, as the device row says it after (operator decision 2026-11-28). */}
      {way.kind === "connect" && way.signInAfterRestart ? (
        <Note tone="warn" data-add-way-restart="sign_in">
          {t("devices.ways.autoLoginOff", { device: name })}
        </Note>
      ) : null}
    </div>
  );
}

/** One Host: chosen with a radio, or dimmed with why it cannot be (B51, B52). */
export function HostRow({ choice, disabled, onShow }: { choice: HostChoice; disabled: boolean; onShow: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const note = useId();
  const unavailable = choice.kind !== "available";
  const reason = choice.kind === "added" ? t("pairing.ssh.addedOverSsh", { name: choice.name }) : choice.kind === "unresolved" ? t(choice.reason) : null;
  const address = choice.kind === "unresolved" ? null : choice.address;
  // A row with a button of its own is no label, which would hold two controls.
  const Outer = onShow ? "div" : "label";
  return (
    <Outer className={cn("flex items-start gap-md px-md py-sm", unavailable ? "cursor-not-allowed text-muted-foreground" : "cursor-pointer")} data-ssh-host={choice.alias} data-ssh-host-state={choice.kind}>
      <RadioGroupItem value={choice.alias} disabled={unavailable || disabled} aria-label={choice.alias} aria-describedby={reason ? note : undefined} className="mt-xxs" />
      <span className="flex min-w-0 flex-1 flex-col gap-xxs">
        <span className={cn("break-all text-subhead", unavailable ? "text-muted-foreground" : "text-foreground")}>{choice.alias}</span>
        {address ? <span className="break-all font-mono text-body text-muted-foreground">{address}</span> : null}
      </span>
      {reason ? (
        <span className="flex max-w-1/2 shrink-0 flex-col items-end gap-xxs text-right text-body text-muted-foreground">
          <span id={note} className="break-words break-keep" data-ssh-host-note={choice.alias}>
            {reason}
          </span>
          <AddedWay onShow={onShow} data-ssh-host-server={choice.alias} />
        </span>
      ) : null}
    </Outer>
  );
}

/**
 * The way from a machine this computer already reaches, over SSH or wsl.exe,
 * to Hide of its own there: that device's 서버로 연결, which this opens on its
 * row in Settings › Devices. Adding the machine again would only answer with
 * the helper this computer runs there (with-hide/hide issue 3007).
 */
function AddedWay({ onShow, ...data }: { onShow: (() => void) | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  if (!onShow) return null;
  return (
    <Button variant="text" size="inline" onClick={onShow} {...data}>
      {t("pairing.ssh.openServer")}
    </Button>
  );
}

/** One WSL distribution of this PC: chosen like a Host, or dimmed with why it cannot be (PRD wsl-device B4, B28). */
function WslRow({ choice, disabled, onShow }: { choice: WslChoice; disabled: boolean; onShow: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const note = useId();
  const unavailable = choice.kind !== "available";
  const reason = choice.kind === "added" ? t("devices.hostAdded", { name: choice.name }) : choice.kind === "unavailable" ? t(choice.reason) : null;
  const command = choice.kind === "unavailable" ? choice.command : null;
  const Outer = onShow ? "div" : "label";
  return (
    <Outer className={cn("flex items-start gap-md px-md py-sm", unavailable ? "cursor-not-allowed text-muted-foreground" : "cursor-pointer")} data-wsl-distro={choice.distro} data-wsl-distro-state={choice.kind}>
      <RadioGroupItem value={choice.value} disabled={unavailable || disabled} aria-label={choice.deviceName} aria-describedby={reason ? note : undefined} className="mt-xxs" />
      <span className="flex min-w-0 flex-1 flex-col gap-xxs">
        <span className={cn("break-all text-subhead", unavailable ? "text-muted-foreground" : "text-foreground")}>{choice.deviceName}</span>
        <span className="break-keep text-body text-muted-foreground">{t("devices.wsl.thisPc")}</span>
      </span>
      {reason ? (
        <span className="flex max-w-1/2 shrink-0 flex-col items-end gap-xxs text-right text-body text-muted-foreground">
          <span id={note} className="flex flex-col gap-xxs">
            <span className="break-words break-keep" data-wsl-distro-note={choice.distro}>{reason}</span>
            {/* The command the reason ends on, under it, wrapping only between its words. */}
            {command ? <span className="break-words font-mono text-subtle-foreground" data-wsl-command={choice.distro}>{command}</span> : null}
          </span>
          <AddedWay onShow={onShow} data-wsl-distro-server={choice.distro} />
        </span>
      ) : null}
    </Outer>
  );
}

/** What Hide puts on the device: three lines, said where the person agrees to them (B53). */
export function DeviceInstallTerms({ helperRoot, cliDir }: { helperRoot: string | null; cliDir: string | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <ul className="list-disc space-y-xs pl-md text-body text-subtle-foreground" data-add-device-installs="true">
      <li>{t("devices.install.helper", { root: helperRoot ?? t("devices.helperFolder"), cliDir: cliDir ?? t("devices.commandFolder") })}</li>
      <li>{t("devices.install.hooks")}</li>
      <li>{t("devices.install.remove")}</li>
    </ul>
  );
}

/** What adding a machine puts on it, behind one line link that opens the list (Doop ⑥; B53). */
function WhatInstalls({ helperRoot, cliDir }: { helperRoot: string | null; cliDir: string | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button variant="text" size="inline" className="shrink-0" data-add-device-installs-open="true">{t("devices.whatInstalls")} ›</Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-(--size-worktree-dialog) space-y-xs">
        <DeviceInstallTerms helperRoot={helperRoot} cliDir={cliDir} />
      </PopoverContent>
    </Popover>
  );
}

/** No Host to choose: only what to add to ~/.ssh/config, never a form (B52). */
function NoHosts({ helperRoot, cliDir }: { helperRoot: string | null; cliDir: string | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="space-y-sm" data-ssh-hosts-state="empty">
      <Note data-ssh-hosts-hint="true">{t("devices.noHosts")}</Note>
      <pre className="overflow-x-auto rounded-md border border-border bg-card px-md py-sm font-mono text-body text-subtle-foreground">{HOST_EXAMPLE}</pre>
      <div className="flex justify-end">
        <WhatInstalls helperRoot={helperRoot} cliDir={cliDir} />
      </div>
    </div>
  );
}

/** The device an added Host names: the one dialed by that alias, or the one the core named for reaching the same machine. */
function addedHost(devices: Device[], alias: string, name: string): Device | undefined {
  return devices.find((device) => device.ssh_alias === alias) ?? devices.find((device) => device.kind === "remote" && device.label === name);
}
