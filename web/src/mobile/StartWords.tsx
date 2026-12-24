// Where the start sheet starts (docs/ui-behavior/phone-app.md): the line over
// the text, the project `›` the branch and the device only where it is another
// one, and the list each word turns the sheet to, which has a search field as
// the desktop panel's lists do.

import type { ReactNode } from "react";
import { CheckIcon, ChevronLeftIcon, FolderIcon, GitBranchIcon, LaptopIcon, ServerIcon } from "lucide-react";
import type { TFunction } from "i18next";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "../components/ui/command";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { systemMachineKey } from "../screenMachine";
import { WORD, WordMark } from "./AgentChoice";
import type { StartCatalog } from "./protocol";
import { startDevices, type StartDevice, type StartSelection } from "./start";

/** The list the sheet has turned to. */
export type PlaceListName = "project" | "branch";

/** A device's name as the lists say it: a registered device's own, the core's machine as its system calls it. */
function deviceName(t: TFunction<"translation">, label: string | null, catalog: StartCatalog | null): string {
  return label ?? t(systemMachineKey(catalog?.core_platform ?? ""));
}

function Word({ icon, children, onPress, disabled, ...marker }: { icon?: ReactNode; children: ReactNode; onPress: () => void; disabled?: boolean } & Record<`data-${string}`, string>) {
  return (
    <Button variant="ghost" disabled={disabled} onClick={onPress} className={WORD} {...marker}>
      {icon}
      <span className="min-w-0 truncate">{children}</span>
      <WordMark />
    </Button>
  );
}

/** Where the start goes: another device's name, the project, `›`, the branch. */
export function WhereWords({ selection, disabled, onOpen }: { selection: StartSelection; disabled: boolean; onOpen: (list: PlaceListName) => void }) {
  const { t } = useInterfaceTranslation();
  const { target, project } = selection;
  return (
    <div className="-mx-sm flex min-w-0 flex-wrap items-center" data-phone-start-where="true">
      {target && target.device_label !== null ? (
        <Word onPress={() => onOpen("project")} disabled={disabled} data-phone-start-device={target.device_id}>
          {/* Another device's start is told apart at a glance, as on the desktop panel. */}
          <span className="inline-flex min-w-0 items-center gap-xxs rounded-xs bg-device-remote px-xs text-primary-foreground">
            <ServerIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
            <span className="truncate">{target.device_label}</span>
          </span>
        </Word>
      ) : null}
      <Word icon={project ? <FolderIcon aria-hidden="true" className="text-muted-foreground" /> : null} onPress={() => onOpen("project")} disabled={disabled || !project} data-phone-start-project={project?.key ?? ""} data-phone-start-target={target?.id ?? ""}>
        {project?.label ?? t("mobile.start.noProject")}
      </Word>
      {project && target?.branch ? (
        <>
          <span aria-hidden="true" className="text-title text-muted-foreground">›</span>
          <Word icon={<GitBranchIcon aria-hidden="true" className="text-muted-foreground" />} onPress={() => onOpen("branch")} disabled={disabled} data-phone-start-branch={target.id}>
            {target.branch}
          </Word>
        </>
      ) : null}
    </div>
  );
}

/** A row of a list: a finger's height, lit while pressed rather than by the list's own highlight. */
const ROW = "min-h-(--size-touch-target) gap-md rounded-md px-sm text-title data-[selected=true]:bg-transparent active:bg-accent";

function Chosen() {
  return <CheckIcon aria-hidden="true" className="size-(--size-icon) text-primary" data-phone-start-chosen="true" />;
}

/** The list the sheet turned to, under its name and the way back; a pick or `‹` turns the sheet back. */
export function PlaceList({ list, catalog, selection, onPick, onBack }: { list: PlaceListName; catalog: StartCatalog | null; selection: StartSelection; onPick: (target: string) => void; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  const { target, project } = selection;
  const title = t(list === "project" ? "startPanel.project" : "startPanel.branch");
  return (
    <section aria-label={title} className="flex h-full min-h-0 flex-col gap-sm" data-phone-start-list={list}>
      <div className="flex shrink-0 items-center gap-xs">
        <Button variant="ghost" size="icon" aria-label={t("common.back")} className="-ml-sm size-(--size-touch-target) text-foreground" onClick={onBack} data-phone-start-list-back="true" data-phone-back="start-list">
          <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
        <h2 className="text-headline font-semibold text-foreground">{title}</h2>
      </div>
      <Command className="min-h-0 flex-1 bg-transparent">
        <CommandInput placeholder={t(list === "project" ? "startPanel.findProject" : "startPanel.findBranch")} wrapperClassName="h-(--size-touch-target) shrink-0 rounded-lg border-0 bg-input" className="text-title" data-phone-start-search={list} />
        <CommandList className="max-h-full min-h-0 flex-1 overscroll-contain px-none pt-xs">
          <CommandEmpty>{t("startPanel.noMatch")}</CommandEmpty>
          {list === "project" ? (
            <>
              {startDevices(catalog).map((row) => <DeviceProjects key={row.deviceId} device={row} name={deviceName(t, row.label, catalog)} chosen={project?.key ?? null} onPick={onPick} />)}
              {catalog?.omitted ? (
                <p className="px-sm py-sm text-body text-muted-foreground opacity-(--opacity-dimmed)" data-phone-start-targets-omitted={catalog.omitted}>
                  {t("mobile.start.targetsOmitted", { count: catalog.omitted })}
                </p>
              ) : null}
            </>
          ) : (
            <CommandGroup>
              {project?.targets.map((row) => (
                <CommandItem key={row.id} value={`${row.branch ?? row.place} ${row.id}`} onSelect={() => onPick(row.id)} className={ROW} data-phone-start-option={row.id}>
                  <GitBranchIcon aria-hidden="true" />
                  <span className="min-w-0 flex-1 truncate">{row.branch ?? row.place}</span>
                  {row.main ? <Badge variant="outline" className="text-caption font-normal text-muted-foreground">{t("startPanel.mainCheckout")}</Badge> : null}
                  {row.id === target?.id ? <Chosen /> : null}
                </CommandItem>
              ))}
            </CommandGroup>
          )}
        </CommandList>
      </Command>
    </section>
  );
}

/** One device's projects under its name; a device that is not connected is dimmed and none of its projects can be chosen. */
function DeviceProjects({ device, name, chosen, onPick }: { device: StartDevice; name: string; chosen: string | null; onPick: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  const Icon = device.label === null ? LaptopIcon : ServerIcon;
  return (
    <CommandGroup
      className={cn(!device.connected && "opacity-(--opacity-dimmed)")}
      heading={
        <span className="flex min-w-0 items-center gap-xs">
          <Icon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
          <span className="truncate">{device.connected ? name : t("startPanel.deviceOffline", { device: name })}</span>
        </span>
      }
      data-phone-start-device-group={device.deviceId}
    >
      {device.projects.map((project) => (
        <CommandItem
          key={project.key}
          value={`${name} ${project.label} ${project.key}`}
          disabled={!device.connected}
          onSelect={() => onPick(project.targets[0]!.id)}
          className={ROW}
          data-phone-start-option={project.key}
        >
          <FolderIcon aria-hidden="true" />
          <span className="min-w-0 flex-1 truncate">{project.label}</span>
          {project.targets.length > 1 ? <span className="shrink-0 text-body text-muted-foreground">{t("mobile.start.branches", { count: project.targets.length })}</span> : null}
          {project.key === chosen ? <Chosen /> : null}
        </CommandItem>
      ))}
    </CommandGroup>
  );
}
