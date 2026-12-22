import { ChevronDownIcon, ChevronUpIcon, FolderIcon, HouseIcon, WaypointsIcon, XIcon } from "lucide-react";
import { useEffect, useId, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import type { Actions } from "./actions";
import { useInterfaceTranslation } from "./i18n/client";
import { statusText } from "./agentStatus";
import type { MessageKey } from "./i18n/catalogs";
import type { TFunction } from "i18next";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "./components/ui/alert-dialog";
import { Button } from "./components/ui/button";
import { Hint } from "./components/ui/tooltip";
import { Toast, TOAST_INFO_MS } from "./components/ui/toast";
import { Input } from "./components/ui/input";
import { useShellStore } from "./store";
import { editorTabFor, type SessionThreadFindSection } from "./snapshot";
import { focusTerminal } from "./terminals";
import { keyboardOwner } from "./viewFocus";
import { useUiStore, type Cycle } from "./ui";
import { deskFindName, findsIn, sameDeskFind, type DeskFind } from "./deskRoom";
import { markTone, markWords } from "./agentRow";
import { DeviceChip } from "./components/device-chip";
import { StatusMark } from "./components/status-mark";
import { Kbd } from "./components/ui/kbd";
import { visibleWindow, type CycleDetail, type CycleItem } from "./recent";
import type { SurfaceKind } from "./recent";
import { commandLabel } from "./shortcutLabels";
import { displayMark } from "./ViewAreas";
import { AgentMark } from "./AgentMark";
import { AutomationIcon } from "./components/automation-mark";
import { BotFace, HideBotFace } from "./components/bot-mark";
import { agentProductName } from "./agentAdapters";
import { closeScope, closeSheet, stopWorkCopy, subtreeTitle, type StopWork, type Subtree } from "./close";
import { RowMark, SubtreeList } from "./components/subtree-list";
import { STATE_PILL } from "./missionList";
import { composingKey } from "./keys";

const CYCLE_TITLE: Record<Cycle["kind"], MessageKey> = {
  area: "shell.recentViewTabs",
  places: "shell.recentPlaces",
  thread: "shell.recentThreadItems",
  panels: "shell.globalRecentPanels",
  projects: "shell.recentProjects",
};

const SURFACE_LABEL: Record<SurfaceKind, MessageKey> = {
  engine: "common.terminal",
  file: "shell.surface.file",
  diff: "shell.diff",
  browser: "shell.surface.browser",
  external: "shell.surface.file",
  card: "shell.surface.card",
};

function cycleDetail(detail: CycleDetail, t: TFunction<"translation">): string {
  switch (detail.kind) {
    case "surface":
      return `${detail.place ?? t("common.home")} · ${t(SURFACE_LABEL[detail.surface])}`;
    case "projects":
      return t("overview.projects", { count: detail.count });
    case "mission":
      return `${detail.project} · ${t("kind.mission")} · ${t(STATE_PILL[detail.status])}`;
    case "automation":
      return detail.unseen > 0 ? `${t("automationScreen.title")} · ${t("automationScreen.rowHint", { count: detail.unseen })}` : t("automationScreen.title");
    case "desk":
      // Under the bot's name, what it is, so the row keeps its two lines as every other row does; under a thread's
      // title, its bot, as its row in ⌘K names it.
      if (detail.opens) return detail.opens;
      if (detail.unread) return t("desk.list.unread");
      return detail.thread ? t("shell.recentThread", { bot: detail.bot?.name ?? t("desk.name") }) : t("desk.name");
    case "view":
      return t(SURFACE_LABEL[detail.surface]);
    case "text":
      return detail.text;
  }
}

/**
 * Recent Panels or Recent Projects while the chord's modifier is held: at
 * most nine rows around the highlight, which is what release commits
 * (docs/UI_BEHAVIOR.md, Recent navigation). It is a layer of the body, like
 * the palette and the menus, so a browser page it meets freezes under it
 * (`web/src/browserViews.ts`).
 */
export function CycleOverlay() {
  const { t } = useInterfaceTranslation();
  const cycle = useUiStore((s) => s.cycle);
  const uiState = useShellStore((s) => s.rest?.ui_state);
  if (!cycle) return null;
  const { start, rows } = visibleWindow(cycle.items, cycle.index);
  const title = t(CYCLE_TITLE[cycle.kind]);
  const chord = commandLabel(cycle.kind === "area" || cycle.kind === "places" || cycle.kind === "thread" ? "recent_area_tab" : cycle.kind === "panels" ? "recent_panel" : "recent_project", uiState);
  return createPortal(
    <div className="fixed inset-x-0 top-[var(--size-tab-strip)] z-30 flex justify-center" data-cycle={cycle.kind}>
      <div role="listbox" aria-label={title} data-slot="cycle-overlay" className="w-[var(--size-pr-popover)] rounded-md bg-popover py-xs shadow-overlay">
        <div className="flex items-center justify-between px-md pb-xxs">
          <span className="text-caption font-semibold uppercase text-muted-foreground">{title}</span>
          {chord ? <Kbd>{chord}</Kbd> : null}
        </div>
        {rows.map((item, offset) => {
          const selected = start + offset === cycle.index;
          const itemTitle = item.kind === "main" ? t("common.home") : item.kind === "desk" ? item.title || t("desk.name") : item.title;
          const itemDetail = cycleDetail(item.detail, t);
          return (
            <div
              key={item.key}
              role="option"
              data-cycle-row={cycleRowId(item)}
              data-cycle-kind={item.kind}
              aria-selected={selected}
              title={item.agent ? agentProductName(item.agent.agent_kind) : undefined}
              aria-label={[itemTitle, item.agent && t("agents.kindAgent", { kind: agentProductName(item.agent.agent_kind) }), item.agent && markWords(t, item.agent), itemDetail, item.chip?.label].filter(Boolean).join(", ")}
              className={`flex items-center gap-sm px-md py-xxs ${selected ? "bg-secondary text-foreground" : "text-subtle-foreground"}`}
            >
              <CycleMarks item={item} title={itemTitle} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="truncate text-body">{itemTitle}</span>
                <span className="flex min-h-lh min-w-0 items-center gap-xs text-caption text-muted-foreground">
                  <span className="min-w-0 truncate">{itemDetail}</span>
                  {item.chip ? <DeviceChip label={item.chip.label} local={item.chip.local} className="max-w-2/5" /> : null}
                </span>
              </span>
            </div>
          );
        })}
      </div>
    </div>,
    document.body,
  );
}

/** What a row's `data-cycle-row` names: the surface, the pane, the mission, the automation, the bot room or its thread it brings forward, else its key. */
function cycleRowId(item: CycleItem): string {
  switch (item.target.kind) {
    case "surface":
      return item.target.surface.id;
    case "pane":
      return item.target.paneId;
    case "mission":
      return item.target.missionId;
    case "automation":
      return item.target.automationId;
    case "desk":
      return item.target.thread === null ? `desk:${item.target.bot}` : `desk:${item.target.bot}:${item.target.thread}`;
    case "bot":
      return `desk:${item.target.bot}`;
    case "thread": {
      const { item: one } = item.target;
      return one.kind === "session" ? one.pane : one.displayId;
    }
    default:
      return item.key;
  }
}

/**
 * A row's one mark, in the icon slot every row shares so every title starts in
 * one column: the agent's status mark, never its colour alone, and no provider
 * logo (the name is in the row's label and tooltip); a tab with no single agent
 * wears the neutral mark the tab strip draws.
 */
function CycleMarks({ item, title }: { item: CycleItem; title: string }) {
  return (
    <span className="flex w-(--size-agent-badge-compact) shrink-0 items-center justify-center" data-cycle-marks={item.agent ? "status" : item.kind}>
      {item.agent ? <StatusMark mark={item.agent.mark} className={markTone(item.agent)} data-cycle-status={item.agent.mark} /> : <KindMark item={item} title={title} />}
    </span>
  );
}

/** The Overview, a Project's Overview, a mission, an automation and Desk (its bot's face) wear the marks their sidebar rows wear; an agent's row has its status mark in this slot instead (above). */
function KindMark({ item, title }: { item: CycleItem; title: string }) {
  // A tab with no single agent keeps the neutral mark the tab strip draws (PRD agent-mark-quiet D-09).
  if (item.kind === "engine") return <AgentMark kind={null} />;
  if (item.kind === "project") return <FolderIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />;
  if (item.kind === "main") return <HouseIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />;
  if (item.kind === "mission") return <WaypointsIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />;
  if (item.kind === "automation") return <AutomationIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />;
  if (item.kind === "desk") return item.detail.kind === "desk" && item.detail.bot ? <BotFace bot={item.detail.bot} size="mark" /> : <HideBotFace className="size-(--size-agent-badge-compact)" />;
  return displayMark({ kind: item.kind, label: title });
}

/**
 * The close confirmation: the Stop-work sheet (Keep open, or stop the work
 * and close), or, for a target with live descendants outside what closes,
 * the subtree sheet (PRD close-agent-subtree B2). Both are live (B13, B28):
 * every snapshot re-derives which of the two it is, who it lists and in what
 * state, so a sheet turns into the other in place, a press sends what is on
 * screen, and the sheet closes by itself only when its target is gone (D-40).
 */
export function ConfirmClose({ actions }: { actions: Actions }) {
  const pending = useUiStore((s) => s.pendingClose);
  // The sheet re-derives from the snapshot only while it is open; closed, this always-mounted gate ignores it.
  const rest = useShellStore((s) => (pending ? s.rest : null));
  useShellStore((s) => (pending ? s.agents : null));
  const target = pending ? actions.closeTarget(pending) : null;
  const gone = pending != null && target === null;
  useEffect(() => {
    if (gone) actions.keepOpen();
  }, [gone, actions]);
  const sheet = target ? closeSheet(target.panes, target.agents, actions.everyAgent(), closeScope(rest, target.panes.map((p) => p.id))) : null;
  const blocked = sheet?.sheet === "subtree" ? sheet.subtree.unknown || sheet.subtree.targetUnknown : sheet?.stopWork.unknown != null;
  // A pane or descendant whose status turns unknown while the sheet is open
  // disables a close under the keyboard; the cancel button takes it, as when
  // the subtree sheet opens blocked (D-19, B28). A sheet that turns into the
  // other in place leaves the keyboard on the dialog itself, never on a
  // destructive button an Enter meant for the old one would press (D-40).
  const footer = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!blocked) return;
    const active = document.activeElement;
    if (active && active !== document.body && !active.matches(":disabled")) return;
    footer.current?.querySelector<HTMLElement>("[data-close-cancel]")?.focus();
  }, [blocked]);
  return (
    <AlertDialog open={pending != null && target != null} onOpenChange={(open) => { if (!open) actions.keepOpen(); }}>
      {pending && sheet ? (
        <AlertDialogContent
          data-confirm-close={pending.kind}
          data-confirm-subtree={sheet.sheet === "subtree" ? "true" : undefined}
          initialFocus={sheet.sheet === "subtree" ? (blocked ? "cancel" : "action") : "container"}
          {...(sheet.sheet === "subtree" ? { "aria-describedby": undefined } : {})}
        >
          {sheet.sheet === "subtree" ? (
            <SubtreeClose actions={actions} kind={pending.kind} targetId={pending.targetId} subtree={sheet.subtree} footer={footer} />
          ) : (
            <StopWorkClose actions={actions} kind={pending.kind} stopWork={sheet.stopWork} footer={footer} />
          )}
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}

/**
 * The Stop-work sheet: every pane that closes with its mark, a status word
 * on the ones that need the operator and a quiet one dimmed (D-42). While a pane's activity is unknown, Stop work and close
 * waits for the status check the sheet offers (B28, D-39).
 */
function StopWorkClose({ actions, kind, stopWork, footer }: { actions: Actions; kind: "pane" | "tab"; stopWork: StopWork; footer: RefObject<HTMLDivElement | null> }) {
  const { t } = useInterfaceTranslation();
  const copy = stopWorkCopy(kind, t);
  return (
    <>
      <AlertDialogHeader>
        <AlertDialogTitle>{copy.title}</AlertDialogTitle>
        <AlertDialogDescription>{copy.consequence}</AlertDialogDescription>
      </AlertDialogHeader>
      <ul className="flex min-w-0 flex-col gap-xxs text-caption" data-stop-work-list="true">
        {stopWork.rows.map((row) => (
          <li
            key={row.pane.id}
            aria-label={`${row.label}, ${statusText(t, (row.agent ?? row.pane).status_code)}`}
            data-stop-work-row={row.pane.id}
            data-stop-work-state={row.state}
            className={`flex min-w-0 items-start gap-xs ${row.state === "quiet" ? "opacity-(--opacity-read-status)" : ""}`}
          >
            <span className="flex w-(--size-agent-mark) shrink-0 justify-center">
              {row.agent ? <RowMark mark={row.agent.mark} tone={markTone(row.agent)} status={row.state === "quiet" ? markWords(t, row.agent) : null} /> : null}
            </span>
            <span className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-xs" aria-hidden="true">
              <span className="min-w-0 break-words text-foreground">{row.label}</span>
              {row.state === "quiet" ? null : <span className="shrink-0 text-subtle-foreground" data-stop-work-status="true">{statusText(t, (row.agent ?? row.pane).status_code)}</span>}
            </span>
          </li>
        ))}
      </ul>
      {stopWork.unknown ? (
        <p className="flex flex-wrap items-center gap-xs text-caption text-subtle-foreground" data-stop-work-blocked="true">
          <span className="min-w-0 break-words">{t("shell.paneStatusUnknown", { label: stopWork.unknown.label })}</span>
          <Button size="sm" variant="secondary" onClick={() => actions.refreshStatus()} data-stop-work-check-status="true">
            {t("workspace.checkStatus")}
          </Button>
        </p>
      ) : null}
      <AlertDialogFooter ref={footer}>
        <AlertDialogCancel data-close-cancel="true">{t("commands.keep_open")}</AlertDialogCancel>
        <AlertDialogAction disabled={stopWork.unknown != null} onClick={() => actions.confirmClose()}>
          {t("shell.stopWorkClose")}
        </AlertDialogAction>
      </AlertDialogFooter>
    </>
  );
}

/**
 * The close of an agent with descendants (D-07, D-17, D-18, D-19): one list
 * of what closes with it, and Cancel / Close only this / Close all with Close
 * all the Enter default. While a listed descendant's activity is unknown, Close
 * all waits for a status check the sheet itself offers, and the default is Cancel.
 * What Close only this leaves is said by its tooltip and its accessible
 * description (B5, D-42).
 */
export function SubtreeClose({ actions, kind, targetId, subtree, footer }: { actions: Actions; kind: "pane" | "tab"; targetId: string | null; subtree: Subtree; footer: RefObject<HTMLDivElement | null> }) {
  const count = subtree.rows.filter((row) => !row.target).length;
  const targetDevice = subtree.rows.find((row) => row.target)?.agent.device_id;
  const closeAllBlocked = subtree.unknown || subtree.targetUnknown;
  const closeOnlyResult = useId();
  const { t } = useInterfaceTranslation();
  const closeOnlyWords = t("shell.closeOnlyResult");
  return (
    <>
      <AlertDialogHeader>
        <AlertDialogTitle>{subtreeTitle(kind, count, t)}</AlertDialogTitle>
      </AlertDialogHeader>
      <SubtreeList subtree={subtree} targetDevice={targetDevice ?? (targetId ?? undefined)} />
      {closeAllBlocked ? (
        <p className="flex flex-wrap items-center gap-xs text-caption text-subtle-foreground" data-subtree-blocked="true">
          <span className="min-w-0 break-words">
            {subtree.targetUnknown ? t("shell.agentStatusUnknown") : t("shell.childStatusUnknown")}
          </span>
          <Button size="sm" variant="secondary" onClick={() => actions.refreshStatus()} data-subtree-check-status="true">
            {t("workspace.checkStatus")}
          </Button>
        </p>
      ) : null}
      <AlertDialogFooter ref={footer}>
        <AlertDialogCancel data-subtree-cancel="true" data-close-cancel="true">
          {t("common.cancel")}
        </AlertDialogCancel>
        <Hint label={closeOnlyWords} reveals>
          <Button variant="secondary" disabled={subtree.targetUnknown} onClick={() => actions.confirmClose()} aria-describedby={closeOnlyResult} data-subtree-close-only="true">
            {t("shell.closeOnly")}
          </Button>
        </Hint>
        <span id={closeOnlyResult} className="sr-only">
          {closeOnlyWords}
        </span>
        <Button
          variant="destructive"
          disabled={closeAllBlocked}
          onClick={() => actions.closeSubtree(subtree.ids)}
          data-subtree-close-all="true"
          data-initial-focus={closeAllBlocked ? undefined : "true"}
        >
          {t("shell.closeAll")}
        </Button>
      </AlertDialogFooter>
    </>
  );
}

/**
 * A close that would close a session's Views of unsaved documents asks
 * first (PRD session-files D-14): the files, then Cancel / Close without
 * saving / Save and close, with Save and close the Enter default.
 */
export function ConfirmViewsClose({ actions }: { actions: Actions }) {
  const pending = useUiStore((s) => s.pendingViewsClose);
  const editor = useShellStore((s) => (pending ? s.editor : null));
  const rows = pending && editor ? pending.views.map((view) => ({ id: view.display_id, label: editorTabFor(editor, view.tab_id)?.label ?? view.tab_id })) : [];
  return (
    <AlertDialog open={pending != null} onOpenChange={(open) => { if (!open) actions.cancelViewsClose(); }}>
      {pending ? (
        <AlertDialogContent data-confirm-views-close="true">
          <ViewsCloseSheet actions={actions} rows={rows} />
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}

/** The files a session close would close unsaved, then Cancel / Close without saving / Save and close. */
export function ViewsCloseSheet({ actions, rows }: { actions: Actions; rows: { id: string; label: string }[] }) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      <AlertDialogHeader>
        <AlertDialogTitle>{t("shell.viewsClose.title")}</AlertDialogTitle>
        <AlertDialogDescription>{t("shell.viewsClose.body", { count: rows.length })}</AlertDialogDescription>
      </AlertDialogHeader>
      <ul className="flex min-w-0 flex-col gap-xxs text-caption text-foreground" data-views-close-list="true">
        {rows.map((row) => (
          <li key={row.id} className="min-w-0 break-words" data-views-close-row={row.id}>{row.label}</li>
        ))}
      </ul>
      <AlertDialogFooter>
        <AlertDialogCancel data-views-close-cancel="true">{t("common.cancel")}</AlertDialogCancel>
        <Button variant="secondary" onClick={() => actions.closeViewsWithoutSaving()} data-views-close-discard="true">
          {t("shell.closeWithoutSaving")}
        </Button>
        <AlertDialogAction onClick={() => actions.saveViewsAndClose()} data-views-close-save="true">
          {t("shell.saveAndClose")}
        </AlertDialogAction>
      </AlertDialogFooter>
    </>
  );
}

/** The trash confirmation: an irreversible effect is confirmed first (B10). */
export function ConfirmTrash({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const pending = useUiStore((s) => s.pendingTrash);
  return (
    <AlertDialog open={pending != null} onOpenChange={(open) => { if (!open) actions.cancelTrash(); }}>
      {pending ? (
        <AlertDialogContent data-confirm-trash={pending.path}>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("commands.move_to_trash")}</AlertDialogTitle>
            <AlertDialogDescription>
              {pending.isDirectory ? t("shell.trashDirectory", { name: pending.name }) : t("shell.trashFile", { name: pending.name })}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel data-trash-cancel="true">{t("common.cancel")}</AlertDialogCancel>
            <AlertDialogAction data-trash-confirm="true" onClick={() => actions.confirmTrash()}>
              {t("commands.move_to_trash")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}

/**
 * The notices the operator can act on, in the window's corner: the refreshable
 * one offers `refresh_status`, a view whose unsaved work this page cannot
 * save offers Don't save, the only close that drops it (S7 B5), and a
 * relationship focus that failed and can be asked again offers Retry. An info notice
 * leaves on its own; an important one stays until it is dismissed (design 13).
 */
export function NoticeToasts({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const notices = useUiStore((s) => s.notices);
  const dismiss = useUiStore((s) => s.dismissNotice);
  return notices.map((notice) => {
    const dontSave = notice.dontSave;
    const storeAsk = notice.storeAsk;
    const retryFocus = notice.retryFocus;
    const offers = notice.refreshable || dontSave || storeAsk || retryFocus;
    return (
      <Toast
        key={notice.id}
        level={notice.level}
        data-notice="true"
        timeout={notice.level === "info" ? TOAST_INFO_MS : undefined}
        onDismiss={() => dismiss(notice.id)}
        dismissLabel={t("workspace.dismiss")}
        actions={offers ? (
          <>
            {notice.refreshable ? (
              <Button variant="text" size="inline" onClick={() => actions.refreshStatus()}>
                {t("workspace.checkStatus")}
              </Button>
            ) : null}
            {storeAsk ? (
              <Button
                variant="text"
                size="inline"
                data-notice-store-ask={storeAsk}
                onClick={() => {
                  dismiss(notice.id);
                  actions.openStoreAsk(storeAsk);
                }}
              >
                {t("agents.human.confirm")}
              </Button>
            ) : null}
            {retryFocus ? (
              <Button
                variant="text"
                size="inline"
                data-notice-retry-focus={retryFocus.targetPaneId}
                onClick={() => {
                  dismiss(notice.id);
                  actions.followRelation(retryFocus.sourcePaneId, retryFocus.targetPaneId, retryFocus.label);
                }}
              >
                {t("common.retry")}
              </Button>
            ) : null}
            {dontSave ? (
              <Button
                variant="text"
                size="inline"
                className="text-destructive"
                data-notice-dont-save={dontSave.displayId}
                onClick={() => actions.closeViewWithoutSaving(dontSave)}
              >
                {t("shell.dontSave")}
              </Button>
            ) : null}
          </>
        ) : null}
      >
        {notice.text}
      </Toast>
    );
  });
}

/**
 * ⌘F over the focused pane, through the core's `pane_find`; the count comes back in the snapshot. An agent with its own
 * find gets this bar only when the core answers `bar`. A pane that shows its conversation finds in the conversation's
 * whole record instead (`session_thread_find`), searched on Enter, ↑ and Enter going to older words, ↓ to newer.
 * `PaneView` draws it inside the pane that holds the keyboard, under its head, or under the turn row over its
 * conversation.
 */
export function FindBar({ actions, paneId }: { actions: Actions; paneId: string }) {
  const { t } = useInterfaceTranslation();
  const open = useUiStore((s) => s.overlay === "find");
  const close = useUiStore((s) => s.closeOverlay);
  const find = useShellStore((s) => s.find);
  // The open thread when it is this pane's conversation, shown over its terminal.
  const thread = useShellStore((s) => (s.sessionThread?.pane_id === paneId && s.sessionThread.state !== "closed" ? s.sessionThread : null));
  // The same rule ⌘F opened the bar by (`openFind`): the pane shows its conversation, whether or not its record is read yet.
  const conversation = useUiStore((s) => paneId !== null && s.paneConversation?.paneId === paneId);
  const threadFind = useShellStore((s) => s.sessionThreadFind);
  const pending = useUiStore((s) => s.agentFindRequest);
  const [term, setTerm] = useState("");
  // The core's answer to ⌘F on an agent with its own find, acted on once:
  // the agent's search takes the typing, or this bar opens. It acts only
  // where ⌘F was pressed: a keyboard the operator moved while the core
  // answered (into a document, onto another pane) stays where it went.
  const opened = find?.opened;
  useEffect(() => {
    if (!pending || !opened || opened.request_id !== pending.id) return;
    useUiStore.getState().setAgentFindRequest(null);
    if (JSON.stringify(keyboardOwner()) !== JSON.stringify(pending.owner)) return;
    if (opened.route === "bar") useUiStore.getState().openOverlay("find");
    else if (find?.pane_id) focusTerminal(find.pane_id);
  }, [pending, opened, find?.pane_id]);
  // Escape and × end the search and give the keyboard back to the pane it
  // searched, so typing continues where it was (B5).
  const dismiss = () => {
    if (conversation) {
      if (thread) actions.findInThread(thread.generation, "", 0);
      close("find");
      const cover = Array.from(document.querySelectorAll<HTMLElement>("[data-pane-conversation]")).find((one) => one.dataset.paneConversation === paneId);
      cover?.querySelector<HTMLElement>("[data-desk-composer-input]")?.focus();
      return;
    }
    if (paneId) actions.find(paneId, "", 0);
    close("find");
    if (paneId) focusTerminal(paneId);
  };
  // `older` is up the page: in a conversation the first Enter lands on the newest hit and each next one goes older.
  const submit = (older: boolean) => {
    if (conversation) {
      if (thread) actions.findInThread(thread.generation, term, older ? 1 : -1);
    } else if (paneId) actions.find(paneId, term, older ? -1 : 1);
  };
  // The core's index is already 1-based, and 0 while nothing matches.
  const found = conversation ? threadFindCount(threadFind, (one) => !one.bot && one.generation === thread?.generation, term, t) : null;
  const count = found ?? (find && find.pane_id === paneId && find.term === term ? `${find.index}/${find.total}${find.truncated ? "+" : ""}` : "");
  const reason = conversation ? null : find?.unavailable_reason && find.pane_id === paneId ? find.unavailable_reason : null;
  return <FindBarView open={open} place={paneId} conversation={conversation} term={term} count={count} reason={reason} onTerm={setTerm} onSubmit={submit} onDismiss={dismiss} />;
}

/**
 * ⌘F on Hide Bot's screen (mission-132 `find`): the same bar a session's conversation opens, over the conversation
 * the keyboard was in when it opened (`deskFindPlace`): the room's posts, a thread's replies, or the session standing
 * at the right, each searched over its whole saved record by the core (`session_thread_find`, with `bot` for the
 * room and a thread). Escape and × end the find and give the keyboard to that conversation's box; a bar whose
 * conversation leaves the screen ends its find.
 */
export function DeskFindBar({ actions, place }: { actions: Actions; place: DeskFind }) {
  const { t } = useInterfaceTranslation();
  const open = useUiStore((s) => s.overlay === "find" && sameDeskFind(s.deskFind, place));
  const close = useUiStore((s) => s.closeOverlay);
  const session = "session" in place ? place.session : null;
  const thread = useShellStore((s) => (session !== null && s.sessionThread?.pane_id === session && s.sessionThread.state !== "closed" ? s.sessionThread : null));
  const threadFind = useShellStore((s) => s.sessionThreadFind);
  const [term, setTerm] = useState("");
  const bar = useRef<HTMLDivElement>(null);
  const key = deskFindName(place);
  // A conversation that leaves the screen (another thread or room, the room left) takes its find with it.
  useEffect(() => () => {
    const ui = useUiStore.getState();
    if (ui.overlay !== "find" || !sameDeskFind(ui.deskFind, place)) return;
    actions.endDeskFind(place);
    ui.closeOverlay("find");
  }, [key]);
  const dismiss = () => {
    const box = bar.current?.closest("[data-desk-find-scope]")?.querySelector<HTMLElement>("[data-desk-composer-input]");
    actions.endDeskFind(place);
    close("find");
    box?.focus();
  };
  const submit = (older: boolean) => {
    if ("bot" in place) actions.findInThread(0, term, older ? 1 : -1, place.bot);
    else if (thread) actions.findInThread(thread.generation, term, older ? 1 : -1);
  };
  const ours = (find: SessionThreadFindSection) => ("bot" in place ? findsIn(find, place.bot) : !find.bot && find.generation === thread?.generation);
  const count = threadFindCount(threadFind, ours, term, t);
  return <FindBarView open={open} place={key} conversation term={term} count={count} reason={null} onTerm={setTerm} onSubmit={submit} onDismiss={dismiss} barRef={bar} />;
}

/** The find bar's one drawing, a pane's and Hide Bot's: the field, the count, ↑ ↓ and ×. Opening takes the keys. */
function FindBarView({ open, place, conversation, term, count, reason, onTerm, onSubmit, onDismiss, barRef }: {
  open: boolean;
  /** What the bar finds in, which its test mark names. */
  place: string;
  /** It finds in a conversation, where Enter goes up to older words. */
  conversation: boolean;
  term: string;
  count: string;
  reason: string | null;
  onTerm: (term: string) => void;
  onSubmit: (older: boolean) => void;
  onDismiss: () => void;
  barRef?: RefObject<HTMLDivElement | null>;
}) {
  const { t } = useInterfaceTranslation();
  const pushEscape = useUiStore((s) => s.pushEscape);
  const inputRef = useRef<HTMLInputElement>(null);
  // Opening takes the keys. A bar drawn already open, because the keyboard moved to this pane or the pane turned
  // between its terminal and its conversation, takes them only when they left with the bar's old place, never from
  // the pane the operator clicked.
  const wasOpen = useRef(open);
  useEffect(() => {
    const opened = open && !wasOpen.current;
    wasOpen.current = open;
    const loose = document.activeElement === null || document.activeElement === document.body;
    if (opened || (open && loose)) inputRef.current?.focus();
  }, [open]);
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;
  useEffect(() => (open ? pushEscape(() => dismiss.current(), false, true) : undefined), [open, pushEscape]);
  if (!open) return null;
  return (
    <div ref={barRef} data-find-bar={place} className="flex shrink-0 items-center gap-sm border-b border-border bg-card px-sm py-xs text-caption">
      <Input
        ref={inputRef}
        value={term}
        placeholder={t(conversation ? "shell.findInConversation" : "commands.find_in_pane")}
        className="h-(--size-control-sm) min-w-0 flex-1"
        data-find-conversation={conversation || undefined}
        onChange={(event) => onTerm(event.target.value)}
        onKeyDown={(event) => {
          if (composingKey(event)) return;
          if (event.key === "Enter") {
            event.preventDefault();
            // The terminal's Enter goes on (down) and Shift+Enter back; a conversation's goes up to older words.
            onSubmit(conversation ? !event.shiftKey : event.shiftKey);
          }
        }}
      />
      <span className={`${reason ? "min-w-0 truncate" : "shrink-0 whitespace-nowrap"} text-muted-foreground`} data-find-count={count}>{reason ?? count}</span>
      <Hint label={t("shell.previousMatch")}>
        <Button variant="ghost" size="icon-sm" aria-label={t("shell.previousMatch")} onClick={() => onSubmit(true)}>
          <ChevronUpIcon />
        </Button>
      </Hint>
      <Hint label={t("shell.nextMatch")}>
        <Button variant="ghost" size="icon-sm" aria-label={t("shell.nextMatch")} onClick={() => onSubmit(false)}>
          <ChevronDownIcon />
        </Button>
      </Hint>
      <Hint label={t("shell.closeFind")}>
        <Button variant="ghost" size="icon-sm" aria-label={t("shell.closeFind")} onClick={() => dismiss.current()}>
          <XIcon />
        </Button>
      </Hint>
    </div>
  );
}

/** A refused replacement close remains an explicit, retryable operator intent. */
export function AgentCloseNotice({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const pending = useShellStore((s) => s.rest?.recent_closed?.pending);
  const item = pending?.find((item) => item.phase === "failed" || item.phase === "refused");
  if (!item) return null;
  return (
    <Toast
      level="important"
      data-agent-close-notice={item.key}
      onDismiss={() => actions.dismissAgentClose(item.key)}
      dismissLabel={t("shell.dismissClose")}
      actions={item.retryable ? <Button variant="text" size="inline" onClick={() => actions.retryAgentClose(item.key)}>{t("shell.retryClose")}</Button> : null}
    >
      {item.message}
    </Toast>
  );
}

/**
 * What a conversation's find bar counts for `term`: `찾는 중` while the core reads the record, why it stopped short, or
 * the hit shown of all it found (`+` when the record holds more than was searched); nothing before the term is searched,
 * nor while the find section is another conversation's (`ours`).
 */
function threadFindCount(find: SessionThreadFindSection | null, ours: (find: SessionThreadFindSection) => boolean, term: string, t: TFunction): string {
  if (!find || !ours(find) || find.term !== term || term.trim() === "") return "";
  if (find.searching) return t("shell.findSearching");
  const count = `${find.index}/${find.total}${find.truncated ? "+" : ""}`;
  if (find.unavailable_reason === "record_changed") return t("shell.findRecordChanged");
  if (find.unavailable_reason) return `${count} · ${t("shell.findUnavailable")}`;
  return count;
}

