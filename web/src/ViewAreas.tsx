import { ExternalDisplay } from "./ExternalDisplay";
import { outsideFromScreen, useExternalGrant } from "./externalFiles";
import { Link2Icon, LoaderCircleIcon, XIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { Actions } from "./actions";
import { agentProductName } from "./agentAdapters";
import { createAreaTree, tabFit, type AreaAdapter, type AreaTabInteraction } from "./AreaTree";
import { AreaEmpty } from "./AreaEmpty";
import { BrowserDisplay } from "./BrowserDisplay";
import { focusBrowserDisplay, hostKey, useBrowserStore } from "./browserViews";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { Hint } from "./components/ui/tooltip";
import { hostBridge, revealHost } from "./host";
import { FileOpenedBy } from "./components/desk/file-opened-by";
import { CommentCount, FeedbackRow, ViewCommentsOff } from "./ViewComments";
import { focusTerminal } from "./terminals";
import { CardBody, DetailIcon, SessionTabMark, useCardTitle } from "./CardBody";
import { cardTitle } from "./cardTitle";
import { StatusMark } from "./components/status-mark";
import { DisplayEditor, DocumentKeeper, PendingDocumentHeader } from "./Editor";
import { useInterfaceTranslation } from "./i18n/client";
import { windowDeviceId } from "./screenMachine";
import { catalogWorkspaces, checkoutAtRoot, editorTabFor, frontCheckout, type SnapshotRest, type ViewDisplaySnapshot, type ViewLayoutSnapshot } from "./snapshot";
import { useShellStore } from "./store";
import { ViewKindMark } from "./viewMark";
import { caughtUp } from "./operatorFocus";
import { useUiStore } from "./ui";
import { commandLabel } from "./shortcutLabels";
import { keyboardInputRevision, noteDrawnViews, useKeyboardOwner } from "./viewFocus";
import { areasOf, displayIdentity, displayMenu, displayName, focusRequestArrived, isFixedDisplay, placeKey, shownDisplays, workspaceKey, showsSameDocument, VIEW_WORDS, type ViewMenuId, type ViewWorkspace } from "./viewLayout";
import { findArea, locateDisplay } from "./areaLayout";
import { GlanceBack } from "./components/desk/glance-panel";
import { DeskExpandButton, DeskPairButton, DeskWideButton, PairOthers } from "./DeskPairControls";
import { DESK_SCREEN, type DeskWorkspace } from "./deskDesk";
import { drawnPair, pairFolds } from "./pairView";
import { stripToClose } from "./stripClose";
import { workspaceViewOf } from "./workspace";

/**
 * The front Workspace's View areas, the lane's documents (PRD lane-two-columns
 * D-03). With no display the viewing column is not drawn, so these are on
 * screen only while a view is open or a file of this checkout is opening.
 */
export function ViewAreas({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const view = useShellStore((s) => workspaceViewOf(s.rest));
  if (!view) return null;
  const layout = view.layout;
  if (!layout) {
    return <AreaEmpty state="view-layout-missing" text={t("documents.view.noLayout")} />;
  }
  // Beside the file tree the empty desk is where a file the operator picks opens, at the desk's width, so a pick moves
  // nothing (mission-152, decision ㄱ); otherwise a desk drawn with no tab is one whose file is still on its way.
  if (layout.display_count === 0) {
    return view.explorer ? <AreaEmpty state="pick" text={t("desk.room.explorerEmpty")} /> : <AreaEmpty state="view-opening" text={t("documents.view.opening")} />;
  }
  // One tree per Workspace: a front that moves to another Workspace ends a
  // drag, a divider drag or a menu begun on this one, whose ids (a1, d2, s1)
  // name other views there (contract 4.1, B8).
  return <ViewTree key={workspaceKey({ device_id: view.device_id, path: view.path })} layout={layout} deviceId={view.device_id} path={view.path} actions={actions} />;
}

/** What Desk's own desk draws differently (PRD desk-own-desk D-01, D-16, B18, B40): its strip's `⤢` and `✕`, which hide the desk and leave its tabs. */
/** The desk's own ends: its `✕` and `⤢`, and `back`, `‹ 개요` at its first area's strip start while the desk stands in 개요's place. */
export type DeskTreeEnds = { onClose: () => void; expanded: boolean; onExpand: () => void; back?: (() => void) | null };

/**
 * Desk's own desk (PRD desk-own-desk D-01, B1-B6, B12): the same View areas
 * a Workspace's Agent tab draws, kept by the core under Desk's reserved
 * workspace. A file names the checkout it belongs to (`origin`), and its
 * project follows its name when another tab has the same name; a View here
 * takes no comments (non-goal).
 */
export function DeskViewAreas({ view, ends, actions }: { view: DeskWorkspace; ends: DeskTreeEnds; actions: Actions }) {
  return (
    <ViewCommentsOff value={true}>
      <ViewTree layout={view.layout} deviceId={view.device_id} path={view.path} actions={actions} desk={ends} />
    </ViewCommentsOff>
  );
}

const SharedViewTree = createAreaTree<ViewDisplaySnapshot>("view");
/**
 * An editor still on its way: a document or diff whose text is being read
 * (`Notice` in `Editor.tsx`), or a host whose editor its effect has yet to build.
 */
const READING = [
  '[data-editor-state="loading"]',
  '[data-editor-state="diff-loading"]',
  "[data-editor-codemirror]:not(:has(.cm-content))",
  "[data-patch-view]:not(:has(.cm-content))",
].join(", ");
/** The editor an open gives the keyboard: a Markdown Live body before its frontmatter pane, which keeps drawn until the operator clicks in it. */
const editorContent = (area: HTMLElement) => area.querySelector<HTMLElement>("[data-editor-body] .cm-content") ?? area.querySelector<HTMLElement>(".cm-content");
function ViewTree({ layout, deviceId, path, actions, desk = null }: { layout: ViewLayoutSnapshot; deviceId: string; path: string; actions: Actions; desk?: DeskTreeEnds | null }) {
  const { t } = useInterfaceTranslation();
  const owner = useKeyboardOwner();
  const frontId = useShellStore((s) => frontCheckout(s.rest)?.id ?? null);
  // The keyboard owner names Desk's room as a Workspace's screen names its checkout (`DESK_SCREEN`).
  const checkoutId = desk ? DESK_SCREEN : frontId;
  const workspace = useMemo(() => ({ device_id: deviceId, path }), [deviceId, path]);
  const key = workspaceKey(workspace);
  const [body, setBody] = useState<HTMLDivElement | null>(null);
  // A menu, the palette, a drop or an open moved the keyboard's place; once
  // the core shows it there, the keyboard follows, and this focus asks the core for
  // nothing (B20). A move of the active view resolves on the frame that
  // lands it, never on the one it was asked from. The keyboard goes there
  // once that frame's editors have settled, since an editor that moved to
  // a new area is built as it mounts (twice, in a development build), and
  // not when something else took the keyboard in between.
  // A file or diff still being read has no editor yet: its tab holds the
  // keyboard, and the editor takes it as it mounts unless the operator has
  // moved it by then. One watch per tree, ended when the read settles, by
  // the next arrival, or with the tree.
  // A card the operator opened is decided once, on the first frame that
  // includes the open (`caughtUp`, the rule a pane's focus follows): the
  // card in front of this desk takes the keyboard, after the pane the core
  // focused with it, and otherwise the claim ends, so a card that landed
  // where no desk draws it never takes the keys later. An earlier frame may
  // already show the same card in front and must not settle it.
  const request = useUiStore((s) => s.viewFocusRequest);
  const opens = useShellStore((s) => s.rest?.status?.browser_opens);
  const opensIncluded = useShellStore(caughtUp);
  const contentWatch = useRef<MutationObserver | null>(null);
  useEffect(() => () => contentWatch.current?.disconnect(), []);
  useEffect(() => {
    if (!request || !body) return;
    if ("card" in request) {
      if (!opensIncluded) return;
      if (!focusRequestArrived(request, key, layout, opens)) {
        useUiStore.getState().setViewFocusRequest(null);
        return;
      }
    } else if (!focusRequestArrived(request, key, layout, opens)) return;
    useUiStore.getState().setViewFocusRequest(null);
    const areaId = "areaId" in request ? request.areaId : layout.active_area;
    const revision = "revision" in request ? request.revision : undefined;
    const before = document.activeElement;
    requestAnimationFrame(() => {
      contentWatch.current?.disconnect();
      contentWatch.current = null;
      if (revision !== undefined && keyboardInputRevision() !== revision) return;
      const now = document.activeElement;
      if (now !== before && now !== null && now !== document.body) return;
      const area = body.querySelector<HTMLElement>(`[data-view-area-id="${CSS.escape(areaId)}"]`);
      if (!area) return;
      const browserId = area.querySelector<HTMLElement>("[data-browser-slot]")?.dataset.browserSlot;
      if (browserId) {
        focusBrowserDisplay(key, browserId);
        return;
      }
      // A session's tab hands the keys to its terminal, or to the box of the conversation over it.
      const session = "tab" in request && request.tab ? undefined : area.querySelector<HTMLElement>("[data-session-card]")?.dataset.sessionCard;
      if (session) {
        focusTerminal(session);
        return;
      }
      const tab = area.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
      const content = "tab" in request && request.tab ? null : editorContent(area);
      (content ?? tab)?.focus({ preventScroll: true });
      if (content || !tab || !area.querySelector(READING)) return;
      const waitingRevision = keyboardInputRevision();
      const watch = new MutationObserver(() => {
        const mounted = editorContent(area);
        if (keyboardInputRevision() !== waitingRevision || document.activeElement !== tab || (!mounted && !area.querySelector(READING))) watch.disconnect();
        else if (mounted) {
          watch.disconnect();
          mounted.focus({ preventScroll: true });
        }
      });
      watch.observe(area, { childList: true, subtree: true });
      contentWatch.current = watch;
    });
  }, [request, key, layout, body, opens, opensIncluded]);

  // One keeper per document on screen, however many displays show it.
  const documents = useMemo(
    () => [...new Set(shownDisplays(layout.root).flatMap((display) => (display.state === "open" && display.kind === "file" && display.tab_id ? [display.tab_id] : [])))],
    [layout.root],
  );


  // Focus mode (PRD lane-desk-pair-view D-41, D-42, D-60): the strip folds
  // every tab the left pane does not own, but for what the operator opened
  // since the mode came on, into one menu at its end; the ◧ beside ✕ only
  // enters it and is not drawn while it is on.
  const pair = useShellStore((s) => (desk ? null : drawnPair(workspaceViewOf(s.rest))));
  // B12: a file's project follows its name only while another tab of this desk has the same name.
  const projects = useShellStore((s) => (desk ? s.rest : null));
  const suffix = useMemo(() => (desk ? projectSuffixes(layout.root, projects, t) : null), [desk, layout.root, projects, t]);
  const front = findArea(layout.root, layout.active_area)?.active ?? null;
  // The core names the folded tabs (D-60); the strip leaves them out and nothing else.
  const inStrip = pair?.folded?.length ? (display: ViewDisplaySnapshot) => !pairFolds(pair, display.id) : undefined;
  const adapter: AreaAdapter<ViewDisplaySnapshot> = {
    words: VIEW_WORDS,
    inStrip,
    barStart: desk?.back ? (area) => (areasOf(layout.root)[0]?.id === area.id ? <span className="flex shrink-0 items-center pl-xxs" data-desk-back="true"><GlanceBack onBack={desk.back!} /></span> : null) : undefined,
    barEnd: inStrip ? (area) => <PairOthers hidden={area.displays.filter((display) => display.id !== area.active && !inStrip(display))} label={(display) => tabLabel(display, t)} actions={actions} /> : undefined,
    keyboardArea: owner.kind === "view" && owner.workspace === checkoutId ? owner.areaId : null,
    label: (display) => tabLabel(display, t),
    sameContent: showsSameDocument,
    tab: (display, interaction) => <DisplayTab display={display} workspace={workspace} interaction={interaction} actions={actions} project={suffix?.get(display.id) ?? null} />,
    body: (display) => (
      <div key={display.id} className="flex min-h-0 min-w-0 flex-1 flex-col">
        <DisplayBody display={display} workspace={workspace} actions={actions} />
        {desk ? null : <FeedbackRow display={display} workspace={workspace} actions={actions} />}
      </div>
    ),
    empty: () => <AreaEmpty state="no-view" text={t("documents.view.empty")} />,
    floating: (display) => <>{displayMark(display)}<span className={`truncate ${display.preview ? "italic" : ""}`}>{tabLabel(display, t)}</span></>,
    menu: (id, geometry, sizes) => [{ id: "new_tab", icon: "add", label: t("panes.area.newTab"), unavailable: null }, ...displayMenu(layout, geometry, sizes, id, { host: revealHost(), device: workspace.device_id, node: windowDeviceId(useShellStore.getState().rest?.navigator?.devices) }, stripToClose({ workspace, layout }, id))],
    runMenu: (id, displayId) => id === "new_tab" ? actions.openBrowser("", workspace, locateDisplay(layout.root, displayId)?.area.id) : actions.runViewMenu(id as ViewMenuId, displayId),
    focus: actions.focusView,
    focusArea: actions.focusViewArea,
    move: actions.moveView,
    split: actions.splitView,
    resize: actions.resizeViewSplit,
    newTab: (areaId) => actions.openBrowser("", workspace, areaId),
    newTabLabel: t("panes.area.newTab"),
    newTabShortcut: commandLabel("new_tab"),
    tabListLabel: t("documents.view.tabList"),
    actionsLabel: t("documents.view.actions"),
    // The desk's ✕ is the same part in focus mode, where it folds the desk as ⌘E does (`closeDocuments`, D-57, D-63); Expand stands beside it in both, and the ◧ is a way in only and is not drawn there (D-42).
    close: desk
      ? { label: t("desk.room.closePanel"), onClose: desk.onClose, attributes: { "data-desk-panel-close": "true" }, beside: <DeskWideButton expanded={desk.expanded} onExpand={desk.onExpand} /> }
      : { label: pair === null ? t("panes.lane.closeDocuments") : t("panes.lane.foldDesk", { chord: commandLabel("toggle_lane") }), onClose: actions.closeDocuments, attributes: { "data-lane-documents-close": "true" }, beside: <><DeskExpandButton />{pair === null ? <DeskPairButton displayId={front} actions={actions} /> : null}</> },
    onDraw: (frame) => noteDrawnViews(frame ? { ...frame, workspace } : null),
    onBody: setBody,
  };
  return <SharedViewTree layout={layout} adapter={adapter}>
    {documents.map((tabId) => <DocumentKeeper key={tabId} tabId={tabId} actions={actions} />)}
  </SharedViewTree>;
}

/** A display's body: its document or diff, or the state it is in (B16, contract 3). */
function DisplayBody({ display, workspace: desk, actions }: { display: ViewDisplaySnapshot; workspace: ViewWorkspace; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // A file on Desk's desk is its own checkout's document, named from that checkout's folder (PRD desk-own-desk B2).
  const workspace = display.origin ?? desk;
  const project = useShellStore((s) => (display.origin ? originProject(s.rest, display.origin) : null));
  const here = useShellStore((s) => display.origin?.device_id === windowDeviceId(s.rest?.navigator?.devices));
  const place = display.origin && project !== null ? { root: display.origin.path, project, here: here && hostBridge() !== null, line: <FileOpenedBy device={display.origin.device_id} path={display.path} actions={actions} /> } : undefined;
  if (display.kind === "browser") return <BrowserDisplay display={display} workspace={desk} actions={actions} />;
  if (display.kind === "external") return <ExternalDisplay display={display} workspace={desk} actions={actions} />;
  if (display.kind === "card") return display.card ? <CardBody item={display.card} ownerPane={display.owner_pane ?? null} actions={actions} /> : <AreaEmpty state="view-unavailable" text={display.reason ?? ""} />;
  if (display.state === "open") {
    return <DisplayEditor display={display} workspace={workspace} placeKey={placeKey(workspaceKey(desk), display)} actions={actions} place={place} />;
  }
  const retry = <Button variant="ghost" onPointerDown={(event) => event.stopPropagation()} onClick={() => actions.retryView(display.id)} data-retry-unavailable={display.id}>
    {t("common.retry")}
  </Button>;
  // A file of Desk's desk waits on its own device, and offers Retry there (PRD desk-own-desk B41).
  const state = display.state === "opening" ? <AreaEmpty state="view-opening" text={t("documents.view.openingNamed", { label: display.label })} /> : display.state === "waiting" ? <AreaEmpty state="view-waiting" text={display.reason ?? t("documents.view.waitingPath", { path: display.path })}>{display.origin ? retry : null}</AreaEmpty> : (
    <AreaEmpty state="view-unavailable" text={display.reason ? t("documents.view.unavailableReason", { path: display.path, reason: display.reason }) : t("documents.view.unavailable", { path: display.path })}>
      {/* Each button is one action on this view alone, like a tab's ×: its
          press does not also make the area active (one action, one event). */}
      <Button variant="secondary" data-keyboard-stays="true" onPointerDown={(event) => { event.preventDefault(); event.stopPropagation(); }} onClick={() => actions.closeView(display.id)} data-close-unavailable={display.id}>
        {t("documents.view.closeView")}
      </Button>
      {retry}
    </AreaEmpty>
  );
  return <>
    <PendingDocumentHeader display={display} actions={actions} place={place} />
    {state}
  </>;

}

/** One display's tab: its kind's mark, italic while a preview, its save marks, and its whole identity (B2, B21). */
export function DisplayTab({ display: sent, workspace, interaction, actions, project = null }: { display: ViewDisplaySnapshot; workspace?: ViewWorkspace; interaction: AreaTabInteraction; actions: Actions; /** The dim project after the name, on Desk's desk while another tab has the same name (PRD desk-own-desk B12). */ project?: string | null }) {
  // A card's name is the shell's to give (`cardTitle`): its short name on
  // the tab, its full name in the tab's tooltip (PRD lane-desk-pair-view D-30).
  const named = useCardTitle(sent.card ?? null, true);
  const full = useCardTitle(sent.card ?? null);
  const display = sent.kind === "card" ? { ...sent, label: named } : sent;
  const { selected, areaActive } = interaction;
  const fit = tabFit(selected, interaction.fit);
  const { t } = useInterfaceTranslation();
  const dirty = useShellStore((s) => editorTabFor(s.editor, display.tab_id)?.dirty ?? false);
  const saving = useShellStore((s) => display.tab_id !== null && s.savingTabs.has(display.tab_id));
  const tabOnly = useShellStore((s) => display.tab_id !== null && s.bufferWarnings.has(display.tab_id));
  // An outside file's tab is dimmed in a window that holds no grant for it
  // (PRD outside-path-in-hide B19), but for a file an agent opened, which
  // another machine's screen shows from that machine.
  const routed = display.kind === "external" && outsideFromScreen(display.external);
  const outside = useExternalGrant(display.external?.grant ?? "", display.kind === "external" && !routed);
  const elsewhere = display.kind === "external" && !routed && outside === null;
  const unavailable = display.state === "unavailable";
  const attached = useBrowserStore((s) => display.kind === "browser" && workspace !== undefined && s.attached[hostKey(workspaceKey(workspace), display.id)] === true);
  const state = saving ? t("documents.tabSaving") : dirty ? t("documents.unsaved") : null;
  const comments = display.comments ?? 0;
  // A View an agent opened that the operator has not looked at leads its tab with the 볼 것 mark (PRD unseen-agent-views B10); a tab only one mark wide shows it in its mark's place.
  const look = display.unseen ? <StatusMark mark="look" data-view-unseen={display.id} /> : null;
  const identity = [
    displayIdentity(sent.kind === "card" ? { ...sent, label: full } : display, t),
    project,
    display.unseen ? t("agents.mark.look") : null,
    display.opener ? [
      display.opener.pane_id ? display.opener.name : t("feedback.mark.closed", { name: display.opener.name }),
      t("feedback.mark.opened", { product: agentProductName(display.opener.provider) }),
    ].join(" · ") : null,
    state,
    tabOnly ? t("documents.tabOnly") : null,
    attached ? t("documents.agentAttached") : null,
    comments > 0 ? t("feedback.tab.comments", { count: comments }) : null,
    (display.not_delivered ?? 0) > 0 ? t("feedback.tab.notDelivered") : null,
  ].filter(Boolean).join(" · ");
  const name = displayName(display, t);
  const closeLabel = t("documents.closeView", { label: name });
  // A run's summary is fixed on its desk (operator choice 2026-11-24): the core refuses to close or move it, so its tab draws neither a close button nor a drag.
  const fixed = isFixedDisplay(sent);
  return (
    <Hint label={identity} reveals>
    <div
      role="tab"
      aria-selected={selected}
      aria-label={identity}
      tabIndex={0}
      // Only a View with an editor tab names it; a card or a page carries
      // none, so `[data-tab]` stays the Agent tabs' and the documents'.
      data-tab={display.tab_id ?? undefined}
      data-display={display.id}
      data-tab-kind={display.kind}
      data-preview={display.preview ? "true" : "false"}
      data-saving={saving ? "true" : "false"}
      data-tab-only={tabOnly ? "true" : "false"}
      data-unavailable={unavailable ? "true" : "false"}
      data-view-state={display.state}
      data-external={display.kind === "external" ? (elsewhere ? "elsewhere" : "held") : undefined}
      className={`group relative flex min-w-0 flex-1 cursor-default select-none items-center gap-xs ${fit.tab} text-caption outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring ${
        selected ? `text-foreground ${areaActive ? "bg-background" : "bg-secondary"}` : "text-subtle-foreground hover:bg-accent"
      } ${interaction.dragging ? "opacity-[var(--opacity-dimmed)]" : ""}`}
      onPointerDown={fixed ? undefined : interaction.press}
      onClick={() => {
        interaction.select();
      }}
      onDoubleClick={fixed ? undefined : () => actions.keepViewOpen(display.id)}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          interaction.select();
        }
      }}
    >
      {look && interaction.fit !== "marks" ? <span className="flex size-(--size-icon) shrink-0 items-center justify-center">{look}</span> : null}
      {sent.card?.kind === "session" && interaction.fit !== "marks" ? <SessionTabMark item={sent.card} /> : null}
      <span className={`relative flex size-(--size-icon) shrink-0 items-center justify-center ${unavailable || elsewhere ? "text-muted-foreground opacity-[var(--opacity-dimmed)]" : ""}`}>
        {interaction.fit === "marks" ? look ?? collapsedDisplayMark(display) : displayMark(display)}
        {interaction.fit === "marks" && (saving || dirty || tabOnly) ? (
          saving ? <LoaderCircleIcon aria-hidden="true" data-view-save-mark="saving" className="absolute size-(--size-icon) animate-spin bg-inherit text-muted-foreground" />
            : <span aria-hidden="true" data-view-save-mark={tabOnly ? "tab-only" : "dirty"} className="absolute right-0 top-0 size-(--size-tab-status-dot) rounded-full bg-warning" />
        ) : null}
      </span>
      {attached ? <Badge aria-hidden="true" data-browser-attached="true"><Link2Icon /></Badge> : null}
      <span data-tab-title="true" className={`min-w-0 flex-1 truncate ${fit.title} ${display.preview ? "italic" : ""} ${unavailable ? "text-muted-foreground line-through" : ""} ${elsewhere ? "text-muted-foreground opacity-[var(--opacity-dimmed)]" : ""}`}>
        {name}
        {project ? <span className="text-muted-foreground" data-desk-tab-project="true"> · {project}</span> : null}
        {saving ? <span className="text-muted-foreground"> {t("documents.tabSaving")}</span> : dirty ? <span className="text-warning"> ●</span> : null}
        {tabOnly ? <span className="text-muted-foreground"> {t("documents.tabOnly")}</span> : null}
      </span>
      {display.kind === "external" && fit.title !== "hidden" ? <ExternalBadge path={routed ? display.label : (outside?.path ?? null)} /> : null}
      <CommentCount display={display} />
      {fixed ? null : (
        <Hint label={closeLabel}>
          <Button
            variant="ghost"
            size="icon-sm"
            className={`${fit.close} shrink-0 hover:bg-accent hover:text-foreground focus-visible:visible group-hover:visible ${selected ? "visible" : "invisible"}`}
            aria-label={closeLabel}
            data-keyboard-stays="true"
            onPointerDown={(event) => { event.preventDefault(); event.stopPropagation(); }}
            onClick={(event) => {
              event.stopPropagation();
              actions.closeView(display.id);
            }}
          >
            <XIcon />
          </Button>
        </Hint>
      )}
      {selected && areaActive ? <span className="absolute inset-x-0 bottom-0 h-[var(--size-tab-indicator)] bg-primary" /> : null}
    </div>
    </Hint>
  );
}

/**
 * The one mark an outside file's tab carries (PRD outside-path-in-hide B1,
 * B11, D-04): "External", whose hint is the file's whole path in the window
 * that holds it, its name alone in another machine's screen, and that it is
 * shown only there in any other.
 */
function ExternalBadge({ path }: { path: string | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={path ?? t("documents.external.elsewhereTab")}>
      <Badge variant="secondary" className="shrink-0" data-external-badge={path ? "held" : "elsewhere"}>
        {t("documents.external.badge")}
      </Badge>
    </Hint>
  );
}

/**
 * The project each file display's name is followed by on Desk's desk (B12):
 * only where another file there has the same name and another checkout or
 * path, and then its checkout's project as the catalog names it.
 */
export function projectSuffixes(root: ViewLayoutSnapshot["root"], rest: SnapshotRest | null, t: Parameters<typeof cardTitle>[1]): Map<string, string> {
  // Every tab, not only each area's front one: two of one name side by side in one strip are told apart too.
  const files = areasOf(root).flatMap((area) => area.displays).filter((display) => display.kind === "file" && display.origin);
  const byName = new Map<string, ViewDisplaySnapshot[]>();
  for (const display of files) byName.set(displayName(display, t), [...(byName.get(displayName(display, t)) ?? []), display]);
  const projects = catalogWorkspaces(rest);
  const named = new Map<string, string>();
  for (const same of byName.values()) {
    if (new Set(same.map((display) => `${display.origin!.device_id}\u0000${display.origin!.path}\u0000${display.path}`)).size < 2) continue;
    for (const display of same) named.set(display.id, originProject(rest, display.origin!, projects));
  }
  return named;
}

/** The project a file on Desk's desk comes from, as the catalog names its checkout's project, else the checkout's folder name. */
function originProject(rest: SnapshotRest | null, origin: NonNullable<ViewDisplaySnapshot["origin"]>, projects = catalogWorkspaces(rest)): string {
  const place = checkoutAtRoot(rest, origin.device_id, origin.path);
  const project = projects.find((row) => row.id === place?.workspace && row.device_id === origin.device_id);
  return project?.label ?? origin.path.split("/").filter(Boolean).at(-1) ?? origin.path;
}

/** A display's name on its tab, a card's short one from what the shell holds of its subject. */
function tabLabel(display: ViewDisplaySnapshot, t: Parameters<typeof cardTitle>[1]): string {
  return display.kind === "card" ? cardTitle(useShellStore.getState(), t, display.card ?? null, true) : displayName(display, t);
}

/** A file's type mark, the diff's comparison mark or a card's own; never colour alone (D-15). */
export function displayMark(display: Pick<ViewDisplaySnapshot, "kind" | "label" | "card">) {
  if (display.kind === "card" && display.card) return <DetailIcon item={display.card} className="size-(--size-icon) shrink-0 text-muted-foreground" />;
  return <ViewKindMark kind={display.kind} label={display.label} />;
}

/** The minimum-density identity choice lives here so review can replace it without changing the fit curve. */
function collapsedDisplayMark(display: Pick<ViewDisplaySnapshot, "kind" | "label" | "card">) {
  return displayMark(display);
}
