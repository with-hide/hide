import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { ChevronDownIcon, LaptopIcon, LayoutDashboardIcon, PlusIcon, RepeatIcon, SearchIcon, WaypointsIcon, XIcon } from "lucide-react";
import { BotFace } from "./bot-mark";
import type { FrontTitle } from "../devices";
import { cn } from "../lib/utils";
import { DeviceLinkGlyph, type DeviceLink } from "./device-link";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Kbd } from "./ui/kbd";
import { RowButton } from "./ui/row-button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from "./ui/dropdown-menu";
import { Hint } from "./ui/tooltip";
import { StatusMark } from "./status-mark";
import { HideBotFace } from "../AgentMark";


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

/** A tool the hidden rail's menu lists, with its grey number. */
export type MenuTool = { connection: string; name: string; turn: number };

/** What the top-line name opens while the rail is hidden: the way to every device and back to the rail. */
export type DeviceMenu = {
  devices: readonly MenuDevice[];
  frontId: string;
  /** The tools connected at Act, listed apart under the devices (PRD hide-external-control B44), and the one in front, if any. */
  tools: readonly MenuTool[];
  toolFront: string | null;
  onSelectTool: (connection: string) => void;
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

/**
 * The top of the sidebar under the window's top row (PRD
 * sidebar-titlebar-refresh D-08): one line of `새 에이전트`, the start panel
 * with its chord, and Search with the ⌘K chord as bound, half each, then the
 * shared Overview row and, where the host can pick a folder, the `미션` row
 * (PRD mission-screen B1) with the `자동화` row under it (PRD automations B1),
 * with the lists directly below. Add project is the `+` on the project list's
 * own head, not a row here (operator decision 2026-12-02). Drawn from what the
 * caller reads out of the stores, so a test renders it without them.
 */
export function SidebarHeader({
  overview,
  desk,
  missions,
  automations,
  start,
  compact = false,
  searchChord,
  onSearch,
}: {
  compact?: boolean;
  /** The Overview's row: no number, since the device rail, a project's chip and the 태스크 list's 내 차례 band carry the one 내 차례 count. */
  overview?: { selected: boolean; chord: string | null; onOpen: () => void };
  /**
   * Hide Bot's row (PRD hide-bot-threads D-01, D-16, B1, B10; desk-2-ui D-32), drawn only while Settings › Labs › Hide Bot has it on:
   * the Hide face, the name and, while a thread holds a reply no window has read, one dot; a thread that asks goes to 내 차례 instead.
   * While Hide Bot is in front the row is selected and marked `켜짐`, a ✕ shows on hover, and a press leaves for `leaveTo`, the tab
   * in front before it.
   */
  desk?: { selected: boolean; unread: boolean; chord: string | null; leaveTo?: string | null; off?: readonly string[] | null; onOpen: () => void };
  /** The mission screen's row (B1): selected while the screen shows, with no number of its own. `off` is why the device in front cannot use a row, its lines (`directDevice.ts`). */
  missions?: { selected: boolean; chord: string | null; off?: readonly string[] | null; onOpen: () => void };
  /** The automation screen's row (PRD automations B1): selected while the screen shows, its count the runs not looked at. */
  automations?: { selected: boolean; count: number; off?: readonly string[] | null; onOpen: () => void };
  /** The start panel's half of the top line, absent where no agent can be started (a tool's cell); Search then takes the line. */
  start?: { chord: string | null; onOpen: () => void };
  searchChord: string | null;
  onSearch: () => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      {/* Two halves of one line, each dropping its keycap before its words (`HalfWords`); where even
          the words do not fit both, New agent keeps its words and Search gives way. */}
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
      {overview ? (
        <Hint label={t("overview.title")} shortcut={overview.chord}>
          <button type="button" aria-current={overview.selected ? "page" : undefined} data-sidebar-overview="true" onClick={overview.onOpen}
            className={`flex h-(--size-tab-strip) shrink-0 items-center gap-sm px-md text-body outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring ${desk || missions || automations ? "" : "border-b border-border"} ${overview.selected ? "bg-selected text-foreground" : "text-subtle-foreground hover:bg-accent"}`}>
            <LayoutDashboardIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
            <span className="min-w-0 flex-1 truncate text-left">{t("overview.title")}</span>
            {overview.chord && !compact ? <Kbd className="sidebar-command-keycap">{overview.chord}</Kbd> : null}
          </button>
        </Hint>
      ) : null}
      {desk ? (
        <Hint
          {...(desk.selected
            ? { label: [t("desk.leave.hint"), desk.leaveTo ? t("desk.leave.to", { place: desk.leaveTo }) : null].filter(Boolean).join(" · ") }
            : rowHint(desk.unread && !desk.off ? `${t("desk.name")} · ${t("desk.list.unread")}` : t("desk.name"), desk.off))}
          shortcut={desk.chord}
        >
          <RowButton aria-current={desk.selected ? "page" : undefined} aria-label={desk.selected ? `${t("desk.name")} · ${t("desk.sidebar.on")} · ${t("desk.leave")}` : undefined} data-sidebar-desk="true" data-desk-sidebar-row="true" data-desk-sidebar-on={desk.selected ? "true" : undefined} aria-disabled={desk.off ? true : undefined} onClick={desk.off ? undefined : desk.onOpen}
            className={cn(OFF_ROW, "group/desk h-(--size-tab-strip) shrink-0 gap-sm rounded-none px-md py-0 text-body", desk.selected ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
            <HideBotFace />
            <span className="min-w-0 flex-1 truncate text-left">{t("desk.name")}</span>
            {desk.unread && !desk.off ? <StatusMark mark="unread" className="text-agent-working" data-desk-sidebar-unread="true" /> : null}
            {desk.selected ? <Badge variant="success" data-desk-sidebar-on-mark="true">{t("desk.sidebar.on")}</Badge> : null}
            {desk.selected ? <XIcon aria-hidden="true" className="hidden size-(--size-icon-sm) shrink-0 text-muted-foreground group-hover/desk:block group-focus-visible/desk:block" data-desk-sidebar-leave="true" /> : null}
          </RowButton>
        </Hint>
      ) : null}
      {missions ? (
        <Hint {...rowHint(t("missionScreen.title"), missions.off)} shortcut={missions.off ? null : missions.chord}>
          <RowButton aria-current={missions.selected ? "page" : undefined} aria-disabled={missions.off ? true : undefined} data-sidebar-missions="true" onClick={missions.off ? undefined : missions.onOpen}
            className={cn(OFF_ROW, "h-(--size-tab-strip) shrink-0 gap-sm rounded-none px-md py-0 text-body", !automations && "border-b border-border", missions.selected ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
            <WaypointsIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
            <span className="min-w-0 flex-1 truncate text-left">{t("missionScreen.title")}</span>
            {missions.chord && !compact ? <Kbd className="sidebar-command-keycap">{missions.chord}</Kbd> : null}
          </RowButton>
        </Hint>
      ) : null}
      {automations ? (
        <Hint {...rowHint(automations.count > 0 && !automations.off ? t("automationScreen.rowHint", { count: automations.count }) : t("automationScreen.title"), automations.off)}>
          <RowButton aria-current={automations.selected ? "page" : undefined} aria-disabled={automations.off ? true : undefined} data-sidebar-automations="true" onClick={automations.off ? undefined : automations.onOpen}
            className={cn(OFF_ROW, "h-(--size-tab-strip) shrink-0 gap-sm rounded-none px-md py-0 text-body border-b border-border", automations.selected ? "bg-selected text-foreground hover:bg-selected" : "text-subtle-foreground")}>
            <RepeatIcon aria-hidden="true" className="size-(--size-icon) shrink-0" />
            <span className="min-w-0 flex-1 truncate text-left">{t("automationScreen.title")}</span>
            {automations.count > 0 && !automations.off ? <span data-automations-count={automations.count} className="text-caption tabular-nums text-subtle-foreground">{automations.count}</span> : null}
          </RowButton>
        </Hint>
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
        <DropdownMenuRadioGroup value={menu.toolFront === null ? menu.frontId : ""} onValueChange={menu.onSelect}>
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
        {menu.tools.length > 0 ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuRadioGroup value={menu.toolFront ?? ""} onValueChange={menu.onSelectTool} aria-label={t("devices.rail.tool")}>
              {menu.tools.map((tool) => (
                <DropdownMenuRadioItem key={tool.connection} value={tool.connection} data-device-menu-tool={tool.connection}>
                  <BotFace name={tool.name} size="line" />
                  <span className="min-w-0 flex-1 truncate">{tool.name}</span>
                  <span className="shrink-0 text-caption text-muted-foreground">{tool.turn > 0 ? t("devices.rail.toolTurn", { count: tool.turn }) : t("devices.rail.tool")}</span>
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </>
        ) : null}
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

