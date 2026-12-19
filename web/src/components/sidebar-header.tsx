import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { ChevronDownIcon, LaptopIcon, LayoutDashboardIcon, PlusIcon, RepeatIcon, SearchIcon, WaypointsIcon } from "lucide-react";
import type { FrontTitle } from "../devices";
import { cn } from "../lib/utils";
import { DeviceLinkGlyph, type DeviceLink } from "./device-link";
import { SidebarSectionHead, type SidebarSectionMenuProps } from "./sidebar-section";
import { Button } from "./ui/button";
import { Kbd } from "./ui/kbd";
import { RowButton } from "./ui/row-button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from "./ui/dropdown-menu";
import { Hint } from "./ui/tooltip";


/** A row a device in front cannot use: dimmed in its place, its reason in the hint by pointer or keyboard. It stays `aria-disabled` rather than `disabled`, whose button takes no pointer events and so could show none. */
const OFF_ROW = "aria-disabled:opacity-(--opacity-disabled) aria-disabled:hover:bg-transparent";

/** The hint of a row of the sidebar's head: its name, or why it is off. */
function rowHint(name: string, off: readonly string[] | null | undefined): { label: string; content?: ReactNode } {
  return off ? { label: [name, ...off].join(", "), content: <span className="whitespace-pre-line">{off.join("\n")}</span> } : { label: name };
}

/**
 * A top-line half's words and keycap. Once both no longer fit, the keycap wraps
 * onto a second line the half's height cuts off, so a narrow sidebar or large
 * text loses the keycap before a letter of the words; the words then truncate.
 */
function HalfWords({ words, keycap }: { words: string; keycap: ReactNode }) {
  return (
    <span className="flex h-full min-w-0 flex-1 flex-wrap content-start items-center justify-between gap-x-xs overflow-hidden">
      <span className="flex h-full min-w-0 items-center"><span className="truncate">{words}</span></span>
      {keycap ? <span className="flex h-full items-center">{keycap}</span> : null}
    </span>
  );
}

/** A device the hidden rail's menu lists; `link` is null for the window's own machine. */

export type MenuDevice = { id: string; label: string; link: DeviceLink | null; connected: boolean };

/** What the top-line name opens while the rail is hidden: the way to every device and back to the rail. */
export type DeviceMenu = {
  devices: readonly MenuDevice[];
  frontId: string;
  onSelect: (deviceId: string) => void;
  /** Null in another machine's view, which pairs nothing and has no rail (PRD device-connect-iroh B20, B52). */
  onAddDevice: (() => void) | null;
  onShowRail: (() => void) | null;
};

/** The smaller word after the device's name, with the rail mark's glyph when it says how the device is reached. */
function TitleNote({ title }: { title: FrontTitle }) {
  if (!title.note) return null;
  return (
    <span className="flex shrink-0 items-baseline gap-xxs text-caption text-muted-foreground">
      {title.link ? <DeviceLinkGlyph link={title.link} className="size-(--size-icon-sm) self-center" /> : null}
      {title.note}
    </span>
  );
}

/**
 * The device in front (`This Mac`, `mini SSH`) as the window's top row
 * draws it over the rail and the sidebar (PRD sidebar-titlebar-refresh B17,
 * B21). While the rail is hidden the name is a menu that lists the devices,
 * Add device and Show rail, since the rail is no longer the way to another
 * device.
 */
export function DeviceTitle({ rail, title, deviceMenu }: { rail: boolean; title: FrontTitle; deviceMenu: DeviceMenu }) {
  if (!rail) return <HiddenRailMenu title={title} menu={deviceMenu} />;
  return (
    <span className="flex min-w-0 flex-1 items-baseline gap-sm">
      <span className="min-w-0 truncate text-subhead font-semibold text-foreground" data-sidebar-title-name="true">
        {title.name}
      </span>
      <TitleNote title={title} />
    </span>
  );
}

export type SidebarShortcutsProps = {
  compact?: boolean;
  /** The Overview's row: no number, since the device rail, a project's chip and the 태스크 list's 내 차례 band carry the one 내 차례 count. */
  overview?: { selected: boolean; chord: string | null; onOpen: () => void };
  /** The mission screen's row (B1): selected while the screen shows, with no number of its own. `off` is why the device in front cannot use a row, its lines (`directDevice.ts`). */
  missions?: { selected: boolean; chord: string | null; off?: readonly string[] | null; onOpen: () => void };
  /** The automation screen's row (PRD automations B1): selected while the screen shows, its count the runs not looked at. */
  automations?: { selected: boolean; count: number; off?: readonly string[] | null; onOpen: () => void };
  /** Folded to its head row only (mission-170). */
  folded?: boolean;
  /** Section `⋯` menu actions; absent in standalone fixtures. */
  sectionMenu?: SidebarSectionMenuProps;
  className?: string;
};

/**
 * The top line of the sidebar under the window's top row (operator decision
 * 2026-12-02): `새 에이전트` and `검색`, half each. Always stays pinned above
 * the movable sidebar sections.
 */
export function SidebarTopLine({
  start,
  searchChord,
  onSearch,
}: {
  /** The start panel's half of the top line, absent where no agent can be started; Search then takes the line. */
  start?: { chord: string | null; onOpen: () => void };
  searchChord: string | null;
  onSearch: () => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    /* Two halves of one line, each dropping its keycap before its words (`HalfWords`); where even
       the words do not fit both, New agent keeps its words and Search gives way. */
    <div className="flex shrink-0 gap-xs px-sm pt-sm pb-xs" data-sidebar-top-line="true">
      {start ? (
        <Button variant="secondary" data-sidebar-start-agent="true" onClick={start.onOpen} className="h-(--size-sidebar-search) min-w-min flex-1 basis-0 justify-start px-sm">
          <PlusIcon aria-hidden="true" className="size-(--size-icon-sm)" />
          <HalfWords words={t("taskLens.newAgent")} keycap={start.chord ? <Kbd data-sidebar-start-agent-chord={start.chord}>{start.chord}</Kbd> : null} />
        </Button>
      ) : null}
      <button
        type="button"
        data-sidebar-search="true"
        onClick={onSearch}
        className="flex h-(--size-sidebar-search) min-w-0 flex-1 basis-0 items-center gap-sm rounded-sm border border-border bg-background px-sm text-left text-body text-muted-foreground outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring"
      >
        <SearchIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
        <HalfWords words={t("common.search")} keycap={searchChord ? <Kbd data-sidebar-search-chord={searchChord}>{searchChord}</Kbd> : null} />
      </button>
    </div>
  );
}

/**
 * The sidebar's `바로가기` section (mission-170): Overview, Missions and
 * Automations under a movable/foldable/hideable section head.
 */
export function SidebarShortcuts({
  overview,
  missions,
  automations,
  compact = false,
  folded = false,
  sectionMenu,
  className,
}: SidebarShortcutsProps) {
  const { t } = useInterfaceTranslation();
  return (
    <section
      aria-label={t("sidebar.section.shortcuts")}
      data-sidebar-section="shortcuts"
      data-sidebar-section-folded={folded ? "true" : undefined}
      className={cn("flex shrink-0 flex-col", !folded && "pb-xs", className)}
    >
      <SidebarSectionHead section="shortcuts" folded={folded} menu={sectionMenu} />
      {folded ? null : (
        <>
          {overview ? (
            <Hint label={t("overview.title")} shortcut={overview.chord}>
              <button type="button" aria-current={overview.selected ? "page" : undefined} data-sidebar-overview="true" onClick={overview.onOpen}
                className={`flex h-(--size-tab-strip) shrink-0 items-center gap-sm px-md text-body outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring ${overview.selected ? "bg-selected text-foreground" : "text-subtle-foreground hover:bg-accent"}`}>
                <LayoutDashboardIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
                <span className="min-w-0 flex-1 truncate text-left">{t("overview.title")}</span>
                {overview.chord && !compact ? <Kbd className="sidebar-command-keycap">{overview.chord}</Kbd> : null}
              </button>
            </Hint>
          ) : null}
          {missions ? (
            <Hint {...rowHint(t("missionScreen.title"), missions.off)} shortcut={missions.off ? null : missions.chord}>
              <RowButton aria-current={missions.selected ? "page" : undefined} aria-disabled={missions.off ? true : undefined} data-sidebar-missions="true" onClick={missions.off ? undefined : missions.onOpen}
                className={cn(OFF_ROW, "h-(--size-tab-strip) shrink-0 gap-sm rounded-none px-md py-0 text-body", missions.selected ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
                <WaypointsIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
                <span className="min-w-0 flex-1 truncate text-left">{t("missionScreen.title")}</span>
                {missions.chord && !compact ? <Kbd className="sidebar-command-keycap">{missions.chord}</Kbd> : null}
              </RowButton>
            </Hint>
          ) : null}
          {automations ? (
            <Hint {...rowHint(automations.count > 0 && !automations.off ? t("automationScreen.rowHint", { count: automations.count }) : t("automationScreen.title"), automations.off)}>
              <RowButton aria-current={automations.selected ? "page" : undefined} aria-disabled={automations.off ? true : undefined} data-sidebar-automations="true" onClick={automations.off ? undefined : automations.onOpen}
                className={cn(OFF_ROW, "h-(--size-tab-strip) shrink-0 gap-sm rounded-none px-md py-0 text-body", automations.selected ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
                <RepeatIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
                <span className="min-w-0 flex-1 truncate text-left">{t("automationScreen.title")}</span>
                {automations.count > 0 && !automations.off ? <span data-automations-count={automations.count} className="text-caption tabular-nums text-subtle-foreground">{automations.count}</span> : null}
              </RowButton>
            </Hint>
          ) : null}
        </>
      )}
    </section>
  );
}

/**
 * The top of the sidebar under the window's top row (PRD
 * sidebar-titlebar-refresh D-08): top line (`SidebarTopLine`) plus optional
 * shortcuts (`SidebarShortcuts`). Kept as one composite for tests and gallery
 * scenes that render them together.
 */
export function SidebarHeader({
  overview,
  missions,
  automations,
  start,
  compact = false,
  searchChord,
  onSearch,
}: SidebarShortcutsProps & {
  start?: { chord: string | null; onOpen: () => void };
  searchChord: string | null;
  onSearch: () => void;
}) {
  return (
    <>
      <SidebarTopLine start={start} searchChord={searchChord} onSearch={onSearch} />
      {overview || missions || automations ? (
        <SidebarShortcuts overview={overview} missions={missions} automations={automations} compact={compact} className="border-b border-border" />
      ) : null}
    </>
  );
}

/** The device name as a menu while the rail is hidden: every device, Add device, and the way to show the rail again. */
export function HiddenRailMenu({ title, menu }: { title: FrontTitle; menu: DeviceMenu }) {
  const { t } = useInterfaceTranslation();
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          aria-label={t("sidebar.switchDevice", { name: `${title.name}${title.note ? ` ${title.note}` : ""}` })}
          data-sidebar-device-menu="true"
          className="flex min-w-0 flex-1 items-baseline gap-sm rounded-sm text-left outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          <span className="min-w-0 truncate text-subhead font-semibold text-foreground" data-sidebar-title-name="true">
            {title.name}
          </span>
          <TitleNote title={title} />
          <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 self-center text-muted-foreground" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" aria-label={t("sidebar.devices")} data-device-menu="true">
        <DropdownMenuRadioGroup value={menu.frontId} onValueChange={menu.onSelect}>
          {menu.devices.map((device) => {
            return (
              <DropdownMenuRadioItem key={device.id} value={device.id} data-device-menu-item={device.id}>
                {device.link ? <DeviceLinkGlyph link={device.link} /> : <LaptopIcon aria-hidden="true" />}
                <span className="min-w-0 flex-1 truncate">{device.label}</span>
                {device.connected ? null : <span className="shrink-0 text-caption text-muted-foreground">{t("devices.state.unavailable")}</span>}
              </DropdownMenuRadioItem>
            );
          })}
        </DropdownMenuRadioGroup>
        {menu.onAddDevice || menu.onShowRail ? <DropdownMenuSeparator /> : null}
        {menu.onAddDevice ? (
          <DropdownMenuItem data-device-menu-add="true" onSelect={menu.onAddDevice}>
            <PlusIcon aria-hidden="true" />
            {t("sidebar.addDevice")}
          </DropdownMenuItem>
        ) : null}
        {menu.onShowRail ? (
          <DropdownMenuItem data-device-menu-show-rail="true" onSelect={menu.onShowRail}>
            {t("sidebar.showRail")}
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** A tab's hint exists only to show the switch chord, so a tab without one has none. */

