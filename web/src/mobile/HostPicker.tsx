import { useId, useRef, useState, type ReactNode } from "react";
import { ChevronDownIcon, Settings2Icon } from "lucide-react";
import { DeviceTile } from "../components/device-tile";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { Separator } from "../components/ui/separator";
import { Sheet, SheetContent, SheetTitle, SheetTrigger } from "../components/ui/sheet";
import { useInterfaceTranslation } from "../i18n/translator";
import { openAddress } from "./connection";
import { DemoHostPanel, SamplePill } from "./Demo";
import { HostList } from "./HostList";
import { hostLink, type PairedHost } from "./hosts";
import type { Presence } from "./presence";
import { headName, machinesName } from "./protocol";
import { openSettings, outOfReach, quietRetry, setListScope, usePhone } from "./store";

/** The title's own face, the name and the chevron that says it opens, for a scene that shows the phone (What's new) too. */
export function HostPickerFace({ name, mark }: { name: string; mark?: ReactNode }) {
  return <>
    <span className="min-w-0 truncate">{name}</span>
    {mark}
    <ChevronDownIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
  </>;
}

/**
 * The 에이전트 list's title, one press that opens the device sheet: the open computer's name (without `.local`), or 모든 기기 while the list
 * holds every computer's (`gathers`, a phone that gathers two or more); its accessible name is the full `name + devices`. The sheet is one for
 * both: 모든 기기 first where there is one, each computer with a check on what is shown, the open one's devices under it, 기기 추가, and
 * Settings last, which the demo has too.
 */
export function HostPicker({ name, activeRoom, gathers = false, presence, defaultOpen = false }: { name: string; /** The room of the computer being viewed, when the page address does not name it (the gallery). */ activeRoom?: string | null; /** Whether the phone gathers every computer's list, so 모든 기기 is a choice. */ gathers?: boolean; /** What the other computers say, while the list behind the sheet watches them. */ presence?: Readonly<Record<string, Presence>>; defaultOpen?: boolean }) {
  const { t } = useInterfaceTranslation();
  const active = usePhone();
  const room = activeRoom ?? active.room;
  const all = gathers && active.listScope === "all";
  // The computer's own counts: the groups' counts also hold its devices' rows, which the rows under it say.
  const local = active.devices.find((device) => device.local);
  const [open, setOpen] = useState(defaultOpen);
  const trigger = useRef<HTMLButtonElement>(null);
  const stateId = useId();
  const choose = (host: PairedHost) => {
    setOpen(false);
    if (gathers && host.room === room) setListScope("one");
    else openAddress(hostLink(host, undefined, gathers));
  };
  return <Sheet open={open} onOpenChange={setOpen}>
    {all ? null : <span id={stateId} className="sr-only">{t(active.connected ? "mobile.connected" : quietRetry(active) ? "mobile.relay.connecting" : "mobile.disconnected")}</span>}
    <SheetTrigger asChild><Button ref={trigger} variant="ghost" aria-label={all ? t("mobile.gather.all") : machinesName(name, active.devices)} aria-describedby={all ? undefined : stateId}
      className="h-auto min-h-(--size-touch-target) max-w-full justify-start gap-xs px-none py-none text-[length:inherit] font-semibold text-foreground" data-phone-host-picker={all ? "all" : "one"}>
      <HostPickerFace name={all ? t("mobile.gather.all") : headName(name) || "hide"} mark={active.demo ? <SamplePill /> : null} />
    </Button></SheetTrigger>
    <SheetContent side="bottom" returnFocusTo={() => trigger.current} aria-describedby={undefined} data-phone-device-sheet="true" onOpenAutoFocus={(event) => {
      // The sheet takes the keyboard rather than its first row, which comes once the saved computers are read.
      event.preventDefault();
      (event.currentTarget as HTMLElement).focus();
    }}>
      <SheetTitle className="sr-only">{t("mobile.relay.devices")}</SheetTitle>
      {active.demo ? <DemoHostPanel /> : <HostList t={t} choose={choose} machines={active.devices} activeRoom={room} active={{ online: !outOfReach(active), lastSeen: null, needs: local?.needs_you, working: local?.working }}
        presence={all ? presence : undefined} all={gathers ? { chosen: all, choose: () => { setOpen(false); setListScope("all"); } } : undefined} />}
      <Separator className="my-sm" />
      <RowButton className="-mx-xl min-h-(--size-touch-target) w-auto gap-md rounded-none px-xl py-sm text-title" data-phone-settings-open="true" onClick={() => { setOpen(false); openSettings(); }}>
        <DeviceTile icon={Settings2Icon} />
        <span className="min-w-0 flex-1 truncate">{t("mobile.settings.title")}</span>
      </RowButton>
    </SheetContent>
  </Sheet>;
}
