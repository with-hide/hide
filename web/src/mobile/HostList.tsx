import { useEffect, useState, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { CheckIcon, LaptopIcon, LayersIcon, PlayIcon, PlusIcon, ServerIcon } from "lucide-react";
import { DeviceTile } from "../components/device-tile";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger } from "../components/ui/context-menu";
import { cn } from "../lib/utils";
import { tileMonogram } from "../tileMonogram";
import { leaveHostPush } from "./appPush";
import type { StartError } from "./StartScreens";
import { hostStore, onHostsChanged, removeHost, dropHostPush, ADD_DEVICE_LINK, HOST_LIST_LINK, type PairedHost } from "./hosts";
import { overLast, watchHost, type Presence } from "./presence";
import { Landing, DeviceIdentity } from "./Landing";
import { PHONE_PROTOCOL } from "./phoneVersion";
import { MovingOwl } from "../components/moving-owl";
import blink from "../../../site/public/assets/owls/owl-blink.svg";
import blinkStill from "../../../site/public/assets/owls/owl-blink-still.svg";
import { linkMark, type PhoneDevice } from "./protocol";

/** 모든 기기 as the list's first row: whether it is what is shown, and what its press does. */
type AllChoice = { chosen: boolean; choose: () => void };

/**
 * The computers this phone keeps, watched only while the list is open unless `presence` already says what each does. Never opens a detail
 * or sends an action. Each computer is one row: its name, then its counts or its state, and a check on the one being viewed; a long press
 * offers 컴퓨터 지우기 (docs/ui-behavior/phone-app/list.md). `card` draws the rows split by hairlines, as a Settings group's card does;
 * `all` leads them with 모든 기기 and draws each computer by the letters its rows wear in that list.
 */
export function HostList({ t, active, presence: known, all, machines = [], activeRoom = null, card = false, demo = false, choose }: { t: TFunction; active?: Presence; /** What each other computer says, from a list that watches them already. */ presence?: Readonly<Record<string, Presence>>; all?: AllChoice; /** The computer this page is open on, none on the start page. */ activeRoom?: string | null; /** The devices the computer being viewed reaches, drawn under its row (PRD mobile-companion-ui B9). */ machines?: readonly PhoneDevice[]; card?: boolean; /** Whether 체험해 보기 follows 기기 추가, as Settings offers it on a phone that has a computer (mission-131). */ demo?: boolean; /** What a press of a computer does: the start page opens it, a phone page switches to it (`openAddress`). */ choose: (host: PairedHost) => void }) {
  // Undefined while the list is read (the app reads each computer's secret from the Keychain), null when it cannot be read.
  const [hosts, setHosts] = useState<PairedHost[] | null | undefined>(undefined);
  const [error, setError] = useState(false);
  useEffect(() => {
    const read = () => void hostStore().list().then(setHosts, () => setHosts(null));
    read();
    return onHostsChanged(read);
  }, []);
  const [removing, setRemoving] = useState<PairedHost | null>(null);
  const [watched, setWatched] = useState<Record<string, Presence>>({});
  const presence = known ?? watched;
  const watches = known === undefined;
  useEffect(() => {
    let stops: (() => void)[] = [];
    const stop = () => { for (const close of stops) close(); stops = []; };
    // The device refused this phone: its row stays, without the credential, and is watched no more.
    const revoked = (room: string) => {
      void hostStore().revoke(room).catch(() => setError(true));
      void dropHostPush(room);
    };
    const followVisibility = () => {
      stop();
      if (watches && !document.hidden) stops = hosts?.filter((host): host is PairedHost & { credential: string } => host.room !== activeRoom && host.credential !== null).map((host) =>
        watchHost(host, (next) => { if (next.revoked) revoked(host.room); else setWatched((held) => ({ ...held, [host.room]: overLast(held[host.room], next) })); })) ?? [];
    };
    followVisibility();
    document.addEventListener("visibilitychange", followVisibility);
    return () => { stop(); document.removeEventListener("visibilitychange", followVisibility); };
  }, [hosts, activeRoom, watches]);
  if (hosts === undefined) return null;
  if (hosts === null) return <p role="alert">{t("mobile.relay.storage")}</p>;
  // 컴퓨터 지우기 is the row's long press (or right-click, or the menu key), so the row itself stays one press.
  const withMenu = (host: PairedHost, row: ReactNode) => <ContextMenu>
    <ContextMenuTrigger className="flex min-w-0 flex-col select-none [-webkit-touch-callout:none]">{row}</ContextMenuTrigger>
    <ContextMenuContent><ContextMenuItem variant="destructive" data-phone-host-remove={host.room} onSelect={() => setRemoving(host)}>{t("mobile.relay.remove")}</ContextMenuItem></ContextMenuContent>
  </ContextMenu>;
  // A Settings card's rows meet its edges and its hairlines, as its other rows do; the sheet's meet the sheet's.
  const rowBox = cn("w-auto rounded-none", card ? "px-md" : "-mx-xl px-xl");
  const row = cn("min-h-(--size-touch-target) gap-md py-sm", rowBox);
  const tile = (host: PairedHost) => <DeviceTile {...(all ? { letters: tileMonogram(host.name) } : { icon: LaptopIcon })} />;
  return <div className={cn("flex min-w-0 flex-col", card && "divide-y divide-border")}>
    {all ? <RowButton className={row} aria-pressed={all.chosen} data-phone-computer-choice="all" onClick={all.choose}>
      <DeviceTile icon={LayersIcon} /><DeviceLine name={t("mobile.gather.all")} />{all.chosen ? <Chosen t={t} /> : null}
    </RowButton> : null}
    {hosts.map((host) => {
      const state = host.room === activeRoom ? active : presence[host.room];
      const seen = state?.lastSeen ?? host.lastSeen;
      if (host.credential === null) return <div key={host.room} className="min-w-0" data-phone-host-revoked={host.room}>{withMenu(host, <div className={cn("flex min-w-0 flex-col py-sm", rowBox)}>
        <div className="flex min-w-0 items-center gap-md opacity-(--opacity-dimmed)">
          {tile(host)}
          <DeviceLine name={host.name} state={t("mobile.relay.revoked")} />
        </div>
        <span className="flex min-w-0 flex-col items-start pl-[calc(var(--size-control-lg)+var(--spacing-md))]">
          <span className="whitespace-normal break-keep text-body text-muted-foreground opacity-(--opacity-dimmed)">{t("mobile.relay.revokedReason")}</span>
          <Button variant="text" className="min-h-(--size-touch-target) px-none text-body" onClick={() => window.location.assign(ADD_DEVICE_LINK)}>{t("mobile.relay.reconnect")}</Button>
        </span>
      </div>)}</div>;
      // A computer that was connected keeps its counts through a short loss, as its rows do (`link.ts`).
      const up = state?.online === true || (state?.away === "retrying" && state.gathered !== undefined);
      const viewing = host.room === activeRoom && !all?.chosen;
      // A computer whose phone protocol differs says both versions in its state's place, in the colour that asks for its update.
      const said = state?.protocolMismatch !== undefined ? <span className="text-warning"><span className="sr-only">{t("mobile.relay.updateTitle")} · </span><span>{t("mobile.relay.versions", { app: PHONE_PROTOCOL, device: state.protocolMismatch })}</span></span>
        : up ? state?.needs === undefined ? t("mobile.relay.connecting") : <Counts t={t} needs={state.needs} working={state.working ?? 0} />
        : seen ? t("mobile.relay.lastSeen", { time: new Date(seen).toLocaleString([], { month: "numeric", day: "numeric", hour: "numeric", minute: "2-digit" }) }) : t("mobile.relay.neverSeen");
      return <div key={host.room} className="flex min-w-0 flex-col">
        {withMenu(host, <RowButton className={row} aria-pressed={all || activeRoom ? viewing : undefined}
          data-phone-host="true" data-phone-computer-choice={host.room} data-phone-host-viewing={viewing ? "true" : undefined} onClick={() => choose(host)}>
          {tile(host)}
          <DeviceLine name={host.name} state={said} />
          {viewing ? <Chosen t={t} /> : null}
        </RowButton>)}
        {host.room === activeRoom ? <ReachedDevices t={t} devices={machines} card={card} /> : null}
      </div>;
    })}
    {removing ? <div className="flex flex-col gap-sm px-md py-md">
      <p className="text-subhead">{t("mobile.relay.removeConfirm", { name: removing.name })}</p>
      <div className="flex gap-sm">
        <Button variant="secondary" className="min-h-(--size-touch-target)" onClick={() => setRemoving(null)}>{t("common.cancel")}</Button>
        <Button variant="destructive" className="min-h-(--size-touch-target)" data-phone-host-remove-confirm="true" onClick={() => {
          void leaveHostPush(removing.room).then(() => removeHost(removing.room)).then(() => {
            if (removing.room === activeRoom) location.assign("/");
            else setRemoving(null);
          }).catch(() => setError(true));
        }}>{t("mobile.relay.remove")}</Button>
      </div>
    </div> : null}
    <RowButton className={row} data-phone-add="true" onClick={() => window.location.assign(ADD_DEVICE_LINK)}>
      <DeviceTile icon={PlusIcon} /><DeviceLine name={t("mobile.relay.add")} />
    </RowButton>
    {demo ? <RowButton className={row} data-phone-demo-entry="true" onClick={() => window.location.assign(`/p/${PHONE_PROTOCOL}/?demo=1`)}>
      <DeviceTile icon={PlayIcon} /><DeviceLine name={t("mobile.demo.try")} />
    </RowButton> : null}
    {error ? <p role="alert">{t("mobile.relay.storage")}</p> : null}
  </div>;
}

/** The check at the end of the row that is shown, which says so to assistive technology. */
export function Chosen({ t }: { t: TFunction }) {
  return <span className="flex shrink-0 text-primary"><span className="sr-only">{t("mobile.devices.viewing")}</span><CheckIcon aria-hidden="true" className="size-(--size-icon)" /></span>;
}

/** A device row's words: its name, cut when long, with `mark` after it, and at the right its counts or its state, on a line under the name where they do not fit beside it. */
function DeviceLine({ name, mark, state }: { name: string; mark?: ReactNode; state?: ReactNode }) {
  return <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-sm">
    <span className="flex max-w-full min-w-0 grow items-center gap-xs text-title">
      <span className="min-w-0 truncate" data-phone-computer-name="">{name}</span>{mark}
    </span>
    {state ? <span className="min-w-0 break-keep text-body text-muted-foreground">{state}</span> : null}
  </span>;
}

/** How many wait on the person and how many work there, each only while there is one, the first in the hold colour; in the start page's own words too, whose catalog holds no desktop's. */
function Counts({ t, needs, working }: { t: TFunction; needs: number; working: number }) {
  return <span className="flex items-center gap-sm" data-phone-counts={`${needs}:${working}`}>
    {needs > 0 ? <span className="text-warning">{t("mobile.relay.needs", { count: needs })}</span> : null}
    {needs > 0 && working > 0 ? <span className="sr-only"> · </span> : null}
    {working > 0 ? <span>{t("mobile.relay.working", { count: working })}</span> : null}
  </span>;
}

/** The devices the computer being viewed reaches, set in under its row, dimmed while not connected (B9). */
function ReachedDevices({ t, devices, card }: { t: TFunction; devices: readonly PhoneDevice[]; card: boolean }) {
  const reached = devices.filter((device) => !device.local);
  if (reached.length === 0) return null;
  return <div className={cn("flex min-w-0 flex-col pl-xl", card && "px-md")} data-phone-devices="true">
    {reached.map((device) => {
      const mark = linkMark(device);
      return <div key={device.device_id} className={cn("flex min-h-(--size-touch-target) min-w-0 items-center gap-md py-xs", !device.connected && "opacity-(--opacity-dimmed)")} data-phone-device-row={device.device_id} data-connected={device.connected ? "true" : "false"}>
        <DeviceTile icon={ServerIcon} />
        <DeviceLine name={device.label ?? device.device_id} mark={mark ? <Badge variant="outline" data-phone-device-link={device.link}>{mark}</Badge> : null}
          state={device.connected ? <Counts t={t} needs={device.needs_you} working={device.working} /> : t("mobile.disconnected")} />
      </div>;
    })}
  </div>;
}

/** A chosen device while its bundle opens: the blinking owl holds the wait (the start page has no log, so a failed drawing goes to the console). */
export function DeviceConnecting({ t, name, error, onChoose }: { t: TFunction; name: string; error: StartError | null; onChoose: () => void }) {
  return <Landing>
    <MovingOwl motion={blink} still={blinkStill} scene="phone_connecting" className="size-(--size-brand-owl)"
      onUnavailable={(asset) => console.error(JSON.stringify({ event: "brand_owl.unavailable", scene: "phone_connecting", asset }))} />
    <DeviceIdentity name={name} />
    <p role="status" className="text-body text-muted-foreground">{t("mobile.relay.connecting")}</p>
    <Button variant="ghost" className="min-h-(--size-touch-target) text-body" onClick={onChoose}>{t("mobile.relay.choose")}</Button>
    {error ? <p role="alert" className="max-w-(--size-mobile-copy) text-body text-warning">{t(`mobile.relay.${error}`)}</p> : null}
  </Landing>;
}

/** `appBehind`: this is the iOS app and the computer speaks a newer protocol than any bundle inside it, so the app is what needs updating. */
export function VersionScreen({ t, name, protocol, app, appBehind = false }: { t: TFunction; name: string; protocol: number | null; app: string; appBehind?: boolean }) {
  return <Landing>
    <DeviceIdentity name={name} />
    <h1 className="max-w-(--size-mobile-copy) whitespace-normal break-keep text-headline font-semibold leading-relaxed">{t(appBehind ? "mobile.relay.updateAppTitle" : "mobile.relay.updateTitle")}</h1>
    <dl className="flex gap-xxl text-body text-muted-foreground" aria-label={t("mobile.relay.versions", { app, device: protocol ?? "?" })}>
      <div className="flex flex-col gap-xs"><dt>{t("mobile.relay.phoneVersion")}</dt><dd className="font-mono text-subtle-foreground">{app}</dd></div>
      <div className="flex flex-col gap-xs"><dt>{t("mobile.relay.deviceVersion")}</dt><dd className="font-mono text-subtle-foreground">{protocol ?? "?"}</dd></div>
    </dl>
    <Button variant="secondary" className="min-h-(--size-touch-target) px-xl text-subhead" onClick={() => window.location.assign(HOST_LIST_LINK)}>{t("mobile.relay.choose")}</Button>
  </Landing>;
}
