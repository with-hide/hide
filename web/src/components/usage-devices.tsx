// What each machine used of a day, and how old a machine's numbers are when it
// is away; the core counts every machine and says which ones are away.
import type { TFunction } from "i18next";
import type { UsageDay, UsageDeviceAmount, UsageDeviceState } from "../generated/hided-ws";
import { peerName } from "../guestWork";
import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { ageWords } from "../overviewLens";
import { machineName, windowDeviceId } from "../screenMachine";
import type { SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { compactTokens } from "../usageHistory";
import { DeviceChip } from "./device-chip";
import { useMinuteClock } from "./elapsed";
import { UsageCost } from "./usage-amount";

/** A counted machine by the name this window gives it: this one's own, a device's, or a paired machine's; its id once neither lists it. */
export function usageDeviceName(id: string, rest: SnapshotRest | null | undefined, t: TFunction<"translation">): string {
  const devices = rest?.navigator?.devices;
  if (id === windowDeviceId(devices) || devices?.some((device) => device.id === id)) return machineName(devices, id, t);
  return peerName(rest, id);
}

/** Names the machines the ledger counts, for a line or a row that shows one. */
export function useUsageDeviceName(): (id: string) => string {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  return (id) => usageDeviceName(id, rest, t);
}

/**
 * Every machine a period counts, each once: this one first, then each one Hide
 * still knows, then any other that used a day of the period (one removed from
 * Hide, whose days still count). One machine alone means no split to show.
 */
export function countedMachines(own: string, states: readonly UsageDeviceState[] | undefined, days: readonly UsageDay[]): string[] {
  const machines = [own];
  const add = (device: string) => { if (!machines.includes(device)) machines.push(device); };
  for (const state of states ?? []) add(state.device);
  for (const day of days) for (const row of day.devices ?? []) add(row.device);
  return machines;
}

/** A counted machine's mark and name: a laptop for this one, a server for every other. */
export function UsageDeviceLabel({ device, local }: { device: string; local: boolean }) {
  const name = useUsageDeviceName();
  return <DeviceChip variant="inline" local={local} label={name(device)} />;
}

/**
 * Under a day's amount: one row per machine the period counts
 * (`countedMachines`), with what it used that day. Every day of the period
 * draws the same rows, so hovering a day never moves the calendar under the
 * pointer. Nothing while the period counts this machine alone.
 */
export function UsageDeviceSplit({ machines, amounts }: { machines: readonly string[]; amounts: readonly UsageDeviceAmount[] | undefined }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  if (machines.length < 2) return null;
  return <div className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-md gap-y-xxs" role="group" aria-label={t("usage.devices.split")} data-usage-devices="true">
    {machines.map((device) => {
      const amount = amounts?.find((row) => row.device === device)?.amount;
      return <div key={device} className="contents" data-usage-device={device}>
        <UsageDeviceLabel device={device} local={device === machines[0]} />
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
