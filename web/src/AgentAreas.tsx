import { movingTab } from "./paneMove";
import { PaneMoveProvider, PaneMovePreview, PaneMovePlus } from "./PaneMoveControls";
import { useMemo, useState } from "react";
import type { Actions } from "./actions";
import { AreaEmpty } from "./AreaEmpty";
import { createAreaTree, type AreaAdapter } from "./AreaTree";
import { AGENT_WORDS, agentMenu, remoteGroupReason, type AgentCommand, type AgentItem, type AgentLayout } from "./agentLayout";
import { noteAreaFrame } from "./areaFrames";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuShortcut, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { Hint } from "./components/ui/tooltip";
import { BotIcon, ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon, SquareTerminalIcon } from "lucide-react";
import { PaneCanvas } from "./PaneGrid";
import { commandLabel } from "./shortcutLabels";
import { localDeviceId, type Checkout } from "./snapshot";
import { useShellStore } from "./store";
import { AgentDraftTab, AgentTab } from "./TabBar";
import { AgentGroupSelector } from "./AgentGroupControls";
import { AgentTabStart } from "./AgentTabStart";
import { useGroupName } from "./groupTabs";
import type { MenuEntry } from "./components/entry-menu";
import { agentEntries, workspaceViewOf } from "./workspace";
import { areasOf } from "./areaLayout";
import { useKeyboardOwner } from "./viewFocus";
import { numberOf, numberedTabs } from "./numbering";
import { useUiStore } from "./ui";
import { useInterfaceTranslation } from "./i18n/client";
import { groupSymbol } from "./components/group-mark";
import { threadTabOf, useThreadTab, useThreadTabNames } from "./threadTabs";
import { BotFace, HideBotFace } from "./components/bot-mark";
import { deskOn } from "./desk";

const SharedAgentTree = createAreaTree<AgentItem>("agent");
/** `remoteBody` draws a device tab's panes: the tab an area shows, or `null` for the one its engine has in front. */
export function AgentAreas({ checkout, actions, deviceId, remoteBody }: { checkout: Checkout; actions: Actions; deviceId?: string; remoteBody?: (tabId: string | null) => React.ReactNode }) {
  const { t } = useInterfaceTranslation();
  const [renaming, setRenaming] = useState<string | null>(null);
  const saved = useShellStore((s) => workspaceViewOf(s.rest)?.agent_layout);
  const owner = useKeyboardOwner();
  // A ⌘ hold numbers the tabs ⌘n selects, the Agent area in use only (`numbering.ts`).
  const numberedHold = useUiStore((s) => s.hint === "tabs");
  const entries = agentEntries(checkout);
  const operations = useShellStore(s => s.rest?.status?.async_operations);
  const node = useShellStore((s) => localDeviceId(s.rest));
  const threadNames = useThreadTabNames(checkout);
  // A thread tab goes back to its thread only while Hide Bot is on, since its bot's room is where it goes.
  const deskShown = useShellStore((s) => deskOn(s.desk));
  const device = deviceId ?? node;
  const remote = device !== node;
  const remoteLayout = useMemo<AgentLayout>(() => ({
    root: { area: { id: "a1", active: checkout.active_tab_id, displays: agentEntries(checkout).map((entry) => ({ id: entry.source_id })) } },
    active_area: "a1", canvases: {}, limits: { areas: 1, depth: 0, displays: 64 }, display_count: agentEntries(checkout).length,
  }), [checkout]);
  // A device this core dials shows the one tab its engine has in front; a
  // node that dialed in arranges its tabs as this machine does, and the core
  // publishes its Agent areas only then.
  const single = remote && !saved;
  const layout = single ? remoteLayout : saved;
  if (!layout) return <AreaEmpty state="agent-layout-missing" text={t("panes.agent.waiting")} />;
  const workspace = { device_id: device, path: checkout.path };
  const tabNumbers = numberedHold ? numberedTabs(layout) : null;
  const tabNumber = (id: string) => tabNumbers ? numberOf(tabNumbers, id) : null;
  const isDraft = (id: string) => layout.drafts?.includes(id) ?? false;
  const groupName = layout.groups?.find((group) => group.id === (layout.group_id ?? null))?.name ?? t("groups.ungrouped");
  // A thread tab is named after its thread wherever the strip names it: measured, dragged and listed.
  const label = (id: string) => isDraft(id) ? t("groups.newTab") : threadNames.get(id) ?? entries.find((entry) => entry.source_id === id)?.label ?? id;
  const startForm = (tabId: string | null, areaId: string) => <AgentTabStart key={`${layout.group_id}\0${tabId}\0${areaId}`} workspace={workspace} target={{ group_id: layout.group_id ?? null, area_id: areaId, tab_id: tabId, add_pane: false }} groupName={groupName} actions={actions} />;
  const adapter: AreaAdapter<AgentItem> = {
    words: AGENT_WORDS,
    keyboardArea: owner.kind !== "none" && owner.workspace === checkout.id
      ? owner.kind === "agent" ? owner.areaId ?? null
        : owner.kind === "pane" ? areasOf(layout.root).find((area) => {
          const shown = layout.canvases[area.id] ?? area.active;
          return area.displays.some((tab) => tab.id === shown) && checkout.tabs.find((tab) => tab.id === shown)?.panes.some((pane) => pane.id === owner.paneId);
        })?.id ?? null : null
      : null,
    barAttributes: { "data-tab-bar": checkout.id, ...(remote ? { "data-remote-tab-bar": "true" } : {}) },
    barStart: layout.groups ? () => <AgentGroupSelector layout={layout} workspace={workspace} actions={actions} /> : undefined,
    splitUnavailable: single ? remoteGroupReason() : undefined,
    label: (item) => label(item.id),
    sameContent: (a, b) => a.id === b.id,
    shown: (area) => {
      const id = layout.canvases[area.id] ?? area.active;
      return id ? { id } : null;
    },
    tab: (item, interaction) => {
      if (isDraft(item.id)) return <AgentDraftTab id={item.id} interaction={interaction} actions={actions} number={tabNumber(item.id)} />;
      const entry = entries.find((row) => row.source_id === item.id);
      return entry ? <AgentTab entry={entry} checkout={checkout} renaming={renaming === item.id} onCancelRename={() => setRenaming(null)} interaction={interaction} actions={actions} number={tabNumber(item.id)} /> : null;
    },
    // A tab whose pane is alive always shows that pane, whatever its start's
    // receipt says; the start's progress and failure are the start notice's
    // and the tab's status (`WorkspaceNotices`), never a form over the terminal.
    body: (item, area) => isDraft(item.id) ? startForm(item.id, area.id) : <div className="relative flex min-h-0 flex-1 flex-col">
      <PaneMovePreview areaId={area.id} />
      {!remote && deskShown && threadTabOf(checkout, item.id) ? <ThreadTabCrumb checkout={checkout} tabId={item.id} actions={actions} /> : null}
      {remote ? remoteBody?.(single ? null : item.id) : <PaneCanvas key={item.id} tab={checkout.tabs.find((tab) => tab.id === item.id) ?? null} actions={actions} />}
    </div>,
    empty: (area) => layout.groups ? startForm(null, area.id) : <AreaEmpty state="no-agent-tab" text={t("panes.agent.noTab")}><Button variant="secondary" onClick={() => actions.createTab(area.id)} data-empty-new-tab="true">{t("panes.area.newTab")}</Button></AreaEmpty>,
    floating: (item) => <span className="truncate">{label(item.id)}</span>,
    menu: (id, geometry, sizes) => {
      // A thread tab is named after its thread, so it has no name of its own to give.
      const thread = threadTabOf(checkout, id) !== null;
      let items: MenuEntry[] = agentMenu({ workspace, remote: single, layout, geometry, sizes }, id).filter((item) => (!isDraft(id) || (item.id !== "rename_tab" && item.id !== "copy_name")) && !(thread && item.id === "rename_tab"));
      if (layout.groups) {
        items.splice(1, 0, { id: "group:new", label: t("groups.newWithTab"), unavailable: null }, { id: "group:move", label: t("groups.move"), unavailable: null, choices: layout.groups.map((group) => ({ id: `group:to:${group.id ?? ""}`, label: group.name ?? t("groups.ungrouped"), icon: groupSymbol(group), checked: group.id === (layout.group_id ?? null) })) });
        if (layout.group_id) items.splice(3, 0, { id: "group:remove", label: t("groups.remove"), unavailable: null });
      }
      if (movingTab(operations, id)) for (const item of items) if (item.id !== "copy_name") item.unavailable = t("menus.paneMove.busy");
      // Its first item goes back to its thread, in the words of the bot room's own post menu (Doop 'Bot group tab 12-04').
      if (thread && deskShown && items.length > 0) items = [{ id: "thread:open", label: t("deskBots.row.open"), unavailable: null }, { ...items[0]!, separated: true }, ...items.slice(1)];
      return items;
    },
    runMenu: (command, id) => {
      if (command === "thread:open") {
        const thread = threadTabOf(checkout, id);
        return void (thread && actions.openDeskThread(thread.thread, thread.bot ?? undefined));
      }
      if (command === "group:new") return useGroupName.getState().open({ workspace, groupId: null, name: "", tabId: id });
      if (command === "group:remove" || command.startsWith("group:to:")) return void actions.agentGroup(workspace, command === "group:remove" ? null : command.slice(9) || null, { action: "move", tab_id: id });
      if (command === "rename_tab") setRenaming(id);
      else actions.runAgentCommand(command as AgentCommand, id);
    },
    onMenuCloseAutoFocus: (event) => { if (renaming) event.preventDefault(); },
    focus: (id) => single ? actions.focusTab(id) : actions.agentLayout({ action: "focus", tab_id: id }),
    focusArea: (id) => { if (!single) actions.agentLayout({ action: "focus_area", area_id: id }); },
    move: (id, areaId, index) => {
      if (single) {
        const entry = entries.find((row) => row.source_id === id);
        const other = entries.filter((row) => row.source_id !== id);
        const before = other[index];
        const strip = checkout.strip.filter((row) => row.source_id !== id);
        const slot = before ? strip.findIndex((row) => row.id === before.id) : strip.length;
        if (entry) actions.reorderTab(entry.id, slot);
      } else actions.agentLayout({ action: "move", tab_id: id, area_id: areaId, index });
    },
    split: (id, areaId, edge) => actions.agentLayout({ action: "split", tab_id: id, area_id: areaId, edge, request_id: crypto.randomUUID() }),
    resize: (id, ratio) => actions.agentLayout({ action: "resize", split_id: id, ratio }),
    newTab: (areaId) => actions.createTab(areaId),
    newTabContent: <PaneMovePlus />,
    newTabMenu: (areaId) => <NewTabMenu onTerminal={() => actions.createTab(areaId)} onAgent={() => actions.openStartPanel()} />,
    newTabLabel: layout.groups ? t("groups.newTab") : t("panes.agent.newTabNamed", { label: checkout.next_tab_label }),
    tabListLabel: t("panes.agent.tabList"), actionsLabel: t("panes.agent.tabActions"),
    newTabShortcut: commandLabel("new_tab"),
    onDraw: (frame) => noteAreaFrame("agent", frame ? { ...frame, layout, workspace, remote: single } : null),
  };
  return <PaneMoveProvider key={`${device}\0${checkout.path}\0${layout.group_id ?? ""}`} checkout={checkout} layout={layout} deviceId={device} actions={actions}><SharedAgentTree layout={layout} adapter={adapter} /></PaneMoveProvider>;
}

/**
 * The way back from a thread tab to its thread: `<bot> › #n` above its panes, a ‹ showing while it is pointed at,
 * opening the thread in its bot's room (Doop 'Bot group tab 12-04'). A bot this window does not know yet draws Hide
 * Bot's face and the thread's number alone.
 */
function ThreadTabCrumb({ checkout, tabId, actions }: { checkout: Checkout; tabId: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const thread = useThreadTab(checkout, tabId);
  if (!thread) return null;
  const number = thread.tab.thread;
  return <div className="flex h-(--size-tab-strip) shrink-0 items-center border-b border-border px-xs" data-thread-tab-crumb={number}>
    <Button variant="row-action" size="sm" aria-label={`${t("deskBots.row.open")}: #${number}`} onClick={() => actions.openDeskThread(number, thread.tab.bot ?? undefined)} className="group min-w-0 gap-xs px-xs text-caption">
      <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100" />
      {thread.bot ? <BotFace bot={thread.bot} size="mark" /> : <HideBotFace className="size-(--size-agent-badge-compact)" />}
      {thread.bot ? <><span className="truncate">{thread.bot.name}</span><ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" /></> : null}
      <span className="shrink-0 tabular-nums">#{number}</span>
    </Button>
  </div>;
}

/**
 * The ▾ beside an Agent area's New tab: New tab itself opens a terminal at
 * once, and this names that and the agent start (⌘N), so starting an agent
 * can be found from the tab bar too.
 */
function NewTabMenu({ onTerminal, onAgent }: { onTerminal: () => void; onAgent: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <DropdownMenu>
      <Hint label={t("startPanel.newMenu")}>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon-xs" className="h-full shrink-0 rounded-none text-subtle-foreground" aria-label={t("startPanel.newMenu")} data-new-tab-menu="true">
            <ChevronDownIcon />
          </Button>
        </DropdownMenuTrigger>
      </Hint>
      <DropdownMenuContent align="start">
        <DropdownMenuItem onSelect={onTerminal} data-new-tab-menu-item="terminal">
          <SquareTerminalIcon />
          {t("startPanel.terminal")}
          <DropdownMenuShortcut>{commandLabel("new_tab")}</DropdownMenuShortcut>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={onAgent} data-new-tab-menu-item="agent">
          <BotIcon />
          {t("startPanel.startAgent")}
          <DropdownMenuShortcut>{commandLabel("start_agent")}</DropdownMenuShortcut>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
