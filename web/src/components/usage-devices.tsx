// What each machine used of a day, and how old a machine's numbers are when it
// is away; the core counts every machine and says which ones are away.
import type { TFunction } from "i18next";
import type { UsageDeviceAmount, UsageDeviceState } from "../generated/hided-ws";
import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { ageWords } from "../overviewLens";
import type { Peer } from "../pairing";
import { machineName, windowDeviceId } from "../screenMachine";
import type { Device } from "../snapshot";
import { useShellStore } from "../store";
import { compactTokens } from "../usageHistory";
import { DeviceChip } from "./device-chip";
import { useMinuteClock } from "./elapsed";
import { UsageCost } from "./usage-amount";

/** A counted machine by the name this window gives it: this one's own, a device's, or a paired machine's; its id once neither lists it. */
export function usageDeviceName(id: string, devices: readonly Device[] | undefined, peers: readonly Peer[] | undefined, t: TFunction<"translation">): string {
  if (id === windowDeviceId(devices) || devices?.some((device) => device.id === id)) return machineName(devices, id, t);
  return peers?.find((peer) => peer.device_id === id)?.name ?? id;
}

/** Names the machines the ledger counts, for a line or a row that shows one. */
export function useUsageDeviceName(): (id: string) => string {
  const { t } = useInterfaceTranslation();
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const peers = useShellStore((s) => s.rest?.navigator?.peers);
  return (id) => usageDeviceName(id, devices, peers, t);
}

/** A counted machine's mark and name: a laptop for this one, a server for every other. */
export function UsageDeviceLabel({ device, others }: { device: string; others: readonly UsageDeviceState[] | undefined }) {
  const name = useUsageDeviceName();
  return <DeviceChip variant="inline" local={!others?.some((state) => state.device === device)} label={name(device)} />;
}

/**
 * Under a day's amount: one row per counted machine, this one first and the
 * others in the core's order, with what it used that day. Every day draws the
 * same rows, so hovering a day never moves the calendar under the pointer.
 * Nothing while the ledger counts this machine alone.
 */
export function UsageDeviceSplit({ own, amounts, states }: { own: string; amounts: readonly UsageDeviceAmount[] | undefined; states: readonly UsageDeviceState[] | undefined }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  if (!states?.length) return null;
  const machines = [own, ...states.map((state) => state.device).filter((device) => device !== own)];
  return <div className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-md gap-y-xxs" role="group" aria-label={t("usage.devices.split")} data-usage-devices="true">
    {machines.map((device) => {
      const amount = amounts?.find((row) => row.device === device)?.amount;
      return <div key={device} className="contents" data-usage-device={device}>
        <UsageDeviceLabel device={device} others={states} />
        {amount?.calls ? <>
          <span className="text-right font-mono text-caption text-foreground"><UsageCost amount={amount} /></span>
          <span className="text-right font-mono text-caption text-muted-foreground">{compactTokens(amount.new_tokens, language)}</span>
        </> : <span className="col-span-2 text-right text-caption text-muted-foreground">{t("usage.history.noData")}</span>}
      </div>;
    })}
  </div>;
}

/** One dim line per counted machine whose numbers are not current, away or failing, with the time they are from; never a banner. */
export function UsageDevicesAsOf({ states }: { states: readonly UsageDeviceState[] | undefined }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const name = useUsageDeviceName();
  const now = useMinuteClock();
  const old = states?.filter((state) => state.as_of_ms !== undefined && (state.away || state.failed)) ?? [];
  if (!old.length) return null;
  return <div className="flex min-w-0 flex-col gap-xxs">
    {old.map((state) => <span key={state.device} className="text-micro text-muted-foreground" data-usage-device-as-of={state.device}>{t("usage.devices.asOf", { device: name(state.device), ago: ageWords(language, now - state.as_of_ms!, t) })}</span>)}
  </div>;
}
