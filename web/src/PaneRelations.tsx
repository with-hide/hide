import { usePaneMove } from "./PaneMoveControls";
import { planOfPane } from "./plans";
import { useRef, useState } from "react";
import type { Actions } from "./actions";
import { Hint } from "./components/ui/tooltip";
import { EntryPointMenu, type MenuEntry } from "./components/entry-menu";
import { relationEntries, relationPending } from "./lineage";
import { agentReference, referenceText } from "./agentReference";
import { type AgentActionRefusal, type PaneFloorRefusal, type PaneRow } from "./snapshot";
import { agentActionReasonsEnglish } from "./i18n/resources/agentActionReasons";
import { useShellStore } from "./store";
import { copySelection, pasteClipboard, selectAllText } from "./terminals";
import { useUiStore } from "./ui";
import { translate, useInterfaceTranslation } from "./i18n/client";
import { splitLabel } from "./areaLayout";
import { isHtmlFile } from "./address";
import { revealHost } from "./host";
import type { TerminalContextLink } from "./terminalLinkProvider";
import type { RevealHost } from "./revealExternal";
import { archiveOffer, type ArchiveOffer } from "./archive";
import { agentsByPane, allAgents } from "./paneAgents";
import { pairLabelKey, type PairOffer } from "./pairView";
import { commandLabel } from "./shortcutLabels";

// The delegation tree where the operator works (PRD S6 D-07, B14-B16): a
// child pane's header returns to its parent, a parent's badge lists every
// direct child in a popover, and the pane menu lists parent and
// siblings, each moved to only by its explicit Open. Every move
// is one tracked focus; the control that asked shows it in flight, a failure
// is said in the window's corner with Retry (`relationAnswer.ts`), and a
// failure never splits the parent or makes a pane.

/**
 * A child pane's ancestors left of its title, root first (PRD
 * agent-hierarchy-screens D-14, B20): each name opens that pane. A narrow
 * pane drops the names and keeps each arrow, whose accessible name and
 * tooltip still say where it goes. A root pane has none.
 *
 * `names="always"` is a head that is no pane (Desk's session head, PRD
 * desk-2-ui B47): the pane's width query cannot reach it, so the names stay
 * and truncate with the title instead.
 */
export function AncestorPath({ pane, actions, names = "wide" }: { pane: PaneRow; actions: Actions; names?: "wide" | "always" }) {
  const ancestors = (pane.lineage_path ?? []).slice(0, -1);
  if (ancestors.length === 0) return null;
  return (
    <nav className="flex min-w-0 shrink items-center" data-pane-path={pane.id}>
      {ancestors.map((step) => <AncestorStep key={step.pane_id} pane={pane} step={step} actions={actions} names={names} />)}
    </nav>
  );
}

function AncestorStep({ pane, step, actions, names }: { pane: PaneRow; step: NonNullable<PaneRow["lineage_path"]>[number]; actions: Actions; names: "wide" | "always" }) {
  const { t } = useInterfaceTranslation();
  const pending = useRelationPending(pane.id, step.pane_id);
  const label = t("panes.relation.return", { name: step.label });
  return (
    <Hint label={label}>
      <button
        type="button"
        className="flex min-w-0 shrink items-center gap-xxs rounded-xs px-xxs outline-none hover:bg-accent hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50"
        aria-label={label}
        aria-busy={pending}
        data-pane-return={step.pane_id}
        disabled={pending}
        onClick={() => actions.followRelation(pane.id, step.pane_id, step.label)}
      >
        <span className={`min-w-0 max-w-(--size-pane-child-chip-max) truncate ${names === "always" ? "inline" : "hidden pane-wide:inline"}`}>{step.label}</span>
        <span aria-hidden="true" className="shrink-0 text-muted-foreground">{pending ? "…" : "›"}</span>
      </button>
    </Hint>
  );
}

type PaneMenuId =
  | `pane_move${string}`
  | `open:${string}`
  | "sleep_agent"
  | "archive_session"
  | "revisit"
  | "open_in_overview"
  | "open_plan"
  | "fork_agent"
  | "fork_agent_side"
  | "copy_reference"
  | "rename_session"
  | "mention"
  | "pair_view"
  | "close_pane"
  | "copy"
  | "paste"
  | "select_all"
  | "find"
  | "desk_terminal"
  | "split_right"
  | "split_down"
  | "toggle_zoom"
  | "link_open"
  | "link_source"
  | "link_external"
  | "link_copy"
  | "link_reveal";

/**
 * What the pane header offers about this pane (B16, B18): its relatives,
 * each opened only by choosing it, its reference (name and engine pane id) to copy, and closing it. Opening
 * the menu moves no focus and marks nothing read.
 */
/** 다시 볼 것 on a root agent's pane (PRD revisit-group D-08, B10): `star` offers the ★, `done` offers 다시 볼 것에서 빼기. */
export type RevisitOffer = "hidden" | "star" | "done";

/**
 * `overview`: the pane runs an agent, so `개요에서 보기` is offered (PRD pane-open-in-overview D-07).
 * `plan`: the pane's session has a plan, so `작업 단계` opens its map (PRD hide-plan B11).
 */
/**
 * `Rename…` on an agent pane, which turns the head's title into a field
 * (docs/ui-behavior/agent-panes.md): `ready` with the session known, `no_session`
 * drawn disabled while the agent has reported none, `hidden` on a shell.
 */
export type RenameOffer = "hidden" | "ready" | "no_session";

/**
 * What the pane's head moved into its menus (PRD lane-desk-pair-view B20,
 * B21): `mention`, the `@` list of an agent pane; `pair`, ◧, `off` to enter
 * pair view, on any pane (D-53), `on` on the pane in it to leave it.
 */
export type PaneHeadOffer = { mention: boolean; pair: PairOffer };

function pairEntry(pair: PairOffer): MenuEntry<PaneMenuId> {
  return {
    id: "pair_view", icon: "pair",
    label: translate(pairLabelKey(pair)),
    unavailable: null,
    shortcut: commandLabel("pair_view") || undefined,
  };
}

/** Why a disabled Sleep agent or Fork item is disabled, from the core's code; a code this build does not word falls back to the item's general line. */
function refusalText(reason: AgentActionRefusal | null | undefined, fallback: "panes.menu.sleepUnavailable" | "panes.menu.forkUnavailable"): string {
  const key = `agentActionRefusal.${reason}`;
  return reason && key in agentActionReasonsEnglish ? translate(key as keyof typeof agentActionReasonsEnglish) : translate(fallback);
}

export function paneMenuItems(pane: PaneRow, title: string, archive: ArchiveOffer = { kind: "hidden" }, revisit: RevisitOffer = "hidden", overview = false, plan = false, head?: PaneHeadOffer, terminal = false, rename: RenameOffer = "hidden"): MenuEntry<PaneMenuId>[] {
  const relationLabel = { parent: "panes.relation.parent", sibling: "panes.relation.sibling" } as const;
  // The head's `@` and ◧ lead the pane's own menu (B20, B21); a terminal's
  // menu draws ◧ with its layout items instead.
  const leading: MenuEntry<PaneMenuId>[] = [
    ...(head?.mention ? [{ id: "mention" as const, icon: "mention" as const, label: translate("panes.mention.button"), unavailable: null }] : []),
    ...(head && !terminal ? [pairEntry(head.pair)] : []),
  ];
  const items: MenuEntry<PaneMenuId>[] = [...leading, ...relationEntries(pane).map((entry, index) => ({
    id: `open:${entry.paneId}` as const,
    label: translate(relationLabel[entry.relation], { name: entry.label }),
    icon: "terminal" as const, group: "relations" as const, menuLabel: translate(`menus.${entry.relation}`, { name: entry.label }),
    unavailable: null, separated: index === 0 && leading.length > 0,
  }))];
  // Sleep agent (PRD agent-sleep B15): offered on a local agent pane that is
  // awake, disabled with the core's reason when this agent cannot sleep now.
  const agentActions: MenuEntry<PaneMenuId>[] = [];
  if (pane.sleep_action) {
    agentActions.push({
      id: "sleep_agent", menuLabel: translate("menus.sleep"), icon: "sleep",
      label: translate("panes.menu.sleep"),
      unavailable: pane.sleep_action.available ? null : refusalText(pane.sleep_action.reason, "panes.menu.sleepUnavailable"),
    });
  }
  // Archive session (PRD session-archive B1-B4, D-08): below Sleep agent on a
  // root agent's pane, disabled with why on a child, an unknown conversation
  // or a disconnected device; a shell, a Factory worker and Hide AI get none.
  const archiveEntry: MenuEntry<PaneMenuId> | null = archive.kind === "offered" ? { id: "archive_session", icon: "archive", label: translate("archive.menu.archive"), unavailable: archive.unavailable } : null;
  const revisitEntry: MenuEntry<PaneMenuId> | null = revisit === "hidden" ? null
    : { id: "revisit", icon: revisit === "done" ? "unstar" : "star", label: translate(revisit === "done" ? "taskLens.menu.revisitDone" : "taskLens.menu.revisit"), unavailable: null };
  if (revisitEntry && pane.sleep_action) agentActions.push(revisitEntry);
  if (archiveEntry && pane.sleep_action) agentActions.push(archiveEntry);
  // Fork agent and Fork agent to the side (PRD fork-operator-root B2, B3, D-03):
  // offered on an agent pane the core can fork, and both drawn disabled with the
  // core's reason on an agent that can fork but has not reported its conversation
  // yet; an agent with no fork command, a shell and a device pane get neither.
  if (pane.fork?.available || pane.fork?.reason) {
    const unavailable = pane.fork.available ? null : refusalText(pane.fork.reason, "panes.menu.forkUnavailable");
    agentActions.push(
      { id: "fork_agent", group: "fork", menuLabel: translate("menus.forkTab"), icon: "fork", label: translate("panes.menu.fork"), unavailable },
      { id: "fork_agent_side", group: "fork", menuLabel: translate("menus.forkSide"), icon: "split_right", label: translate("panes.menu.forkSide"), unavailable },
    );
  }
  if (revisitEntry && !pane.sleep_action) agentActions.push(revisitEntry);
  if (archiveEntry && !pane.sleep_action) agentActions.push(archiveEntry);
  // 개요에서 보기 (PRD pane-open-in-overview D-07, B11): first among an agent pane's own items, and nowhere else on the pane.
  if (plan) agentActions.unshift({ id: "open_plan", icon: "plan", label: translate("panes.menu.plan"), unavailable: null });
  if (overview) agentActions.unshift({ id: "open_in_overview", icon: "overview", label: translate("panes.menu.openInOverview"), unavailable: null });
  if (agentActions.length > 0) items.push(...agentActions.map((item, index) => (index === 0 ? { ...item, separated: items.length > 0 } : item)));
  if (rename !== "hidden") items.push({ id: "rename_session", icon: "rename", label: translate("panes.agent.rename"), unavailable: rename === "ready" ? null : translate("workspace.unavailable.noSession"), separated: items.length > 0 });
  items.push({ id: "copy_reference", icon: "copy", label: translate("panes.menu.copyReference"), unavailable: null, separated: items.length > 0 && rename === "hidden" });
  items.push({ id: "close_pane", menuLabel: translate("menus.closeTerminal"), icon: "close", label: translate("panes.close", { name: title }), unavailable: null, separated: true });
  return items;
}

/** What a right-click in the terminal knows when it opens. */
export type TerminalMenuContext = {
  /** The pane has a drag selection, so Copy has something to copy. */
  selection: boolean;
  zoomed: boolean;
  /** Panes in the tab, the zoomed one's hidden siblings included. */
  paneCount: number;
  /** The chords the registry and the terminal bind here; "" draws none. */
  chords: { copy: string; paste: string; find: string; splitRight: string; splitDown: string; zoom: string };
  /** The exact target right-clicked, retained even after the pointer leaves it. */
  link?: TerminalContextLink | null;
  reveal?: RevealHost;
  /**
   * The right-click landed on the pane's conversation rather than its terminal: no link, nothing that goes to the
   * program (Paste, Select all), and 터미널로 보기 with its chord. `range` is the selection inside the conversation
   * when the menu opened, which Copy hands back to the copy ⌘C runs.
   */
  conversation?: { terminalChord: string; range: Range | null };
};

/**
 * A right-click in the terminal: its link first, editing the text, then the tab's
 * layout around this pane, then everything the header menu offers. Over the pane's
 * conversation (`context.conversation`) the same menu keeps Copy and Find, offers
 * the terminal in its place, and leaves out what goes to the terminal's program.
 */
export function terminalMenuItems(pane: PaneRow, title: string, context: TerminalMenuContext, archive: ArchiveOffer = { kind: "hidden" }, revisit: RevisitOffer = "hidden", overview = false, plan = false, head?: PaneHeadOffer, rename: RenameOffer = "hidden"): MenuEntry<PaneMenuId>[] {
  const { chords } = context;
  const items: MenuEntry<PaneMenuId>[] = [];
  const { target, found } = context.link ?? {};
  if (target?.kind === "url") {
    items.push(
      { id: "link_open", icon: "record", label: translate("panes.menu.openInHide"), unavailable: null },
      { id: "link_external", icon: "external", label: translate("panes.menu.openDefaultBrowser"), unavailable: null },
      { id: "link_copy", icon: "copy", label: translate("panes.menu.copyLink"), unavailable: null },
    );
  } else if (target?.kind === "path" && found) {
    const html = found.kind === "file" && isHtmlFile(found.real);
    items.push({ id: "link_open", icon: "record", label: translate(html ? "documents.openInBrowser" : "common.open"), unavailable: null });
    if (html && context.link?.sourceInHide) items.push({ id: "link_source", icon: "source", label: translate("panes.menu.openSource"), unavailable: null });
    items.push({ id: "link_external", icon: "external", label: translate("panes.menu.openDefaultApp"), unavailable: null });
    const host = context.reveal === undefined ? revealHost() : context.reveal;
    if (host) items.push({ id: "link_reveal", icon: "external", label: translate(host.label), unavailable: null });
    items.push({ id: "link_copy", icon: "copy", label: translate("workspace.menu.copyPath"), unavailable: null });
  }
  const editingStart = items.length;
  const { conversation } = context;
  if (context.selection) items.push({ id: "copy", icon: "copy", label: translate("common.copy"), unavailable: null, shortcut: chords.copy });
  if (!conversation) {
    items.push(
      { id: "paste", icon: "paste", label: translate("panes.menu.paste"), unavailable: null, shortcut: chords.paste },
      { id: "select_all", icon: "select", label: translate("panes.menu.selectAll"), unavailable: null },
    );
  }
  items.push({ id: "find", icon: "find", label: translate("panes.menu.find"), unavailable: null, shortcut: chords.find });
  if (conversation) items.push({ id: "desk_terminal", icon: "terminal", label: translate("panes.conversation.showTerminal"), unavailable: null, shortcut: conversation.terminalChord || undefined });
  items.push(
    { id: "split_right", icon: "split_right", label: splitLabel("right"), unavailable: null, separated: true, shortcut: chords.splitRight },
    { id: "split_down", icon: "split_down", label: splitLabel("down"), unavailable: null, shortcut: chords.splitDown },
    {
      id: "toggle_zoom", menuLabel: translate(context.zoomed ? "menus.unzoom" : "menus.zoom"), icon: context.zoomed ? "unzoom" : "zoom",
      label: context.zoomed ? translate("panes.unzoom") : translate("panes.menu.zoom"),
      // Pair view leaves the tab's zoom as it is (D-16), so the item says why rather than doing nothing.
      unavailable: head?.pair === "on" ? translate("panes.menu.pairZoom") : context.zoomed || context.paneCount > 1 ? null : translate("panes.menu.onlyPane"),
      shortcut: chords.zoom,
    },
    ...(head ? [pairEntry(head.pair)] : []),
  );
  if (editingStart > 0) items[editingStart] = { ...items[editingStart]!, separated: true };
  const paneItems = paneMenuItems(pane, title, archive, revisit, overview, plan, head, true, rename).map((item, index) => (index === 0 ? { ...item, separated: true } : item));
  return [...items, ...paneItems];
}

/**
 * A pane whose split right the core's pane floor refuses (`refusal`, from
 * the snapshot's `pane_floor`) offers Split right and Fork agent to the side
 * disabled, with the reason; the core refuses both for the same pane
 * (`Runtime::split_right_floor`). Split down is the height's.
 */
export function refuseNarrowSplits(items: MenuEntry<PaneMenuId>[], refusal: PaneFloorRefusal | undefined): MenuEntry<PaneMenuId>[] {
  if (!refusal) return items;
  const reason = translate(refusal === "unmeasured" ? "panes.menu.splitUnmeasured" : "panes.menu.splitTooNarrow");
  return items.map((item) => (item.id === "split_right" || item.id === "fork_agent_side") && item.unavailable === null ? { ...item, unavailable: reason } : item);
}

/**
 * Copy over a conversation's selection: the selection the right-click found is put back (the menu took the focus)
 * and copied by the browser's own copy, so the copy listeners ⌘C reaches decide what lands on the clipboard
 * (a message's own Markdown, or every message a selection runs across, `useBrowserSelection` in `thread-view.tsx`).
 */
function copyRange(range: Range) {
  const selection = document.getSelection();
  if (!selection) return;
  selection.removeAllRanges();
  selection.addRange(range);
  if (!document.execCommand("copy")) useShellStore.getState().noteDiagnostic("conversation menu: the browser refused the copy");
}

/** Where the menu opened, and what a terminal right-click knew then; its items are drawn from the pane as it is now. */
type MenuOpen = { x: number; y: number; terminal: TerminalMenuContext | null };


export function usePaneMenu(pane: PaneRow, title: string, actions: Actions, head?: PaneHeadOffer, onMention?: () => void, onRename?: () => void) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState<MenuOpen | null>(null);
  const afterClose = useRef<(() => void) | null>(null);
  const move = usePaneMove();
  const select = (id: PaneMenuId) => {
    if (move?.select(id)) return;
    if (id.startsWith("link_")) {
      const link = open?.terminal?.link;
      if (!link) return;
      const { target, found } = link;
      if (id === "link_copy") {
        if (target.kind === "url") return actions.copyText(target.url, "terminal link");
        if (found) return actions.copyText(found.real, "terminal path");
        return;
      }
      if (target.kind === "url") return actions.openLink(target.url, id === "link_external", pane.id);
      if (!found) return;
      if (id === "link_reveal") return actions.revealExternal(found.real);
      return actions.openTerminalPath(found, target.line, target.column, id === "link_external", id === "link_source" ? "source" : "auto", pane.id);
    }
    switch (id) {
      case "copy_reference": {
        const state = useShellStore.getState();
        const agent = agentsByPane(allAgents(state.agents, state.rest?.status?.remote)).get(pane.id);
        return actions.copyText(agent ? agentReference(agent) : referenceText(title, pane.id), "pane reference");
      }
      case "close_pane":
        return actions.closePane(pane.id);
      case "mention":
        return onMention?.();
      case "rename_session":
        return onRename?.();
      case "pair_view":
        return actions.togglePairView(pane.id);
      case "sleep_agent":
        return actions.sleepAgent(pane.id);
      case "archive_session":
        return actions.archiveSession(pane.id);
      case "open_in_overview":
        return actions.openPaneInOverview(pane.id);
      case "open_plan": {
        const shown = planOfPane(useShellStore.getState().rest, pane.id);
        return shown ? actions.openPlan(shown.session) : undefined;
      }
      case "revisit":
        return revisit === "done" ? actions.finishRevisit(pane.id) : actions.starSession(pane.id);
      case "fork_agent":
        return actions.forkPane(pane.id, "tab");
      case "fork_agent_side":
        return actions.forkPane(pane.id, "side");
      case "copy": {
        const range = open?.terminal?.conversation?.range;
        if (range) return copyRange(range);
        void copySelection(pane.id, "pane menu");
        return;
      }
      case "paste":
        void pasteClipboard(pane.id, "pane menu");
        return;
      case "select_all":
        return selectAllText(pane.id);
      // The right-click focused this pane; each command still names it. The find bar takes the keyboard, so it opens
      // once the menu has handed the keyboard back.
      case "find":
        afterClose.current = () => actions.openFind(pane.id);
        return;
      case "desk_terminal":
        return actions.togglePaneConversation(pane.id);
      case "split_right":
        return actions.split("right", pane.id);
      case "split_down":
        return actions.split("down", pane.id);
      case "toggle_zoom":
        return actions.toggleZoom(pane.id);
    }
    const target = relationEntries(pane).find((entry) => `open:${entry.paneId}` === id);
    if (target) actions.followRelation(pane.id, target.paneId, target.label);
  };
  // The name, the fork and sleep availability and the relatives change while a
  // menu is open (the session's label arrives after its first turn), and the
  // menu says what the header says now.
  const archive = useArchiveOffer(pane.id, open !== null);
  const revisit = useRevisitOffer(pane.id, open !== null);
  const overview = useShellStore((s) => open !== null && agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).has(pane.id));
  const plan = useShellStore((s) => open !== null && planOfPane(s.rest, pane.id) !== null);
  const rename = useShellStore((s): RenameOffer => {
    if (open === null || !onRename) return "hidden";
    const agent = agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).get(pane.id);
    return agent ? (agent.session_id ? "ready" : "no_session") : "hidden";
  });
  const floor = useShellStore((s) => (open === null ? undefined : s.rest?.pane_floor?.split_right[pane.id]));
  const items = refuseNarrowSplits(open === null ? [] : open.terminal ? terminalMenuItems(pane, title, open.terminal, archive, revisit, overview, plan, head, rename) : paneMenuItems(pane, title, archive, revisit, overview, plan, head, false, rename), floor);
  if (move?.mutationBlocked(pane.id)) {
    for (const item of items) if (["close_pane", "split_right", "split_down", "toggle_zoom", "sleep_agent", "archive_session", "fork_agent", "fork_agent_side"].includes(item.id)) item.unavailable = t("menus.paneMove.busy");
  }
  if (open && move) items.splice(Math.max(0, items.length - 1), 0, ...move.menu(pane.id) as MenuEntry<PaneMenuId>[]);
  const menu = <EntryPointMenu title={title} label={t("panes.menu.aria", { name: title })} items={items} onSelect={select} at={open} onClose={() => setOpen(null)} onClosed={() => {
    const run = afterClose.current;
    afterClose.current = null;
    run?.();
  }} />;
  return {
    menu,
    open: open !== null,
    openAt: (x: number, y: number) => setOpen({ x, y, terminal: null }),
    openTerminalAt: (x: number, y: number, context: TerminalMenuContext, link?: Promise<TerminalContextLink | null>) => {
      const opened = { x, y, terminal: context };
      setOpen(opened);
      void link?.then((resolved) => {
        // A late filesystem answer must not reopen a dismissed or newer menu.
        setOpen((current) => current === opened ? { ...opened, terminal: { ...context, link: resolved } } : current);
      }).catch((error: unknown) => useShellStore.getState().noteDiagnostic(`terminal menu: the link check failed: ${String(error)}`));
    },
  };
}

/** `세션 보관` for this pane's agent, read only while its menu is open. */
function useArchiveOffer(paneId: string, open: boolean): ArchiveOffer {
  const { t } = useInterfaceTranslation();
  // A string, so a snapshot that moves nothing of the offer leaves the menu alone.
  const offer = useShellStore((s) => {
    if (!open) return "hidden";
    const agent = agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).get(paneId);
    const found = archiveOffer(s.rest, agent, t);
    return found.kind === "hidden" ? "hidden" : `offered:${found.unavailable ?? ""}`;
  });
  if (offer === "hidden") return { kind: "hidden" };
  const reason = offer.slice("offered:".length);
  return { kind: "offered", unavailable: reason || null };
}

/** 다시 볼 것 for this pane's agent: only a root the operator owns, read only while its menu is open. */
function useRevisitOffer(paneId: string, open: boolean): RevisitOffer {
  return useShellStore((s) => {
    if (!open) return "hidden";
    const agent = agentsByPane(allAgents(s.agents, s.rest?.status?.remote)).get(paneId);
    if (!agent || agent.hide_ai || agent.delegated || agent.lineage_parent_pane_id) return "hidden";
    return agent.revisit?.starred ? "done" : "star";
  });
}

/** Whether the focus asked from `sourcePaneId` for `targetPaneId` is in flight. */
export function useRelationPending(sourcePaneId: string, targetPaneId: string | null): boolean {
  return useUiStore((s) => relationPending(s.relation, sourcePaneId, targetPaneId));
}
