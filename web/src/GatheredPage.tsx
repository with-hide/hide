import { ArrowLeftIcon, ArrowRightIcon, RotateCwIcon, XIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Actions } from "./actions";
import { AreaEmpty } from "./AreaEmpty";
import { PageFace } from "./BrowserDisplay";
import { addressShown, focusBrowserDisplay, hostKey, OVER_PAGE, outsidePageAddress, showPageOver, useBrowserStore, type BrowserDisplayRow } from "./browserViews";
import { Button } from "./components/ui/button";
import { useEscapeLayer, useReturnFocus } from "./components/ui/layer";
import { Kbd } from "./components/ui/kbd";
import { Hint } from "./components/ui/tooltip";
import { useExternalWake, useShownGrant } from "./externalFiles";
import { answerOf, pageName, projectOfPage } from "./gathered";
import type { DashboardPage, DashboardView } from "./generated/snapshot";
import { browserBridge, type BrowserCommand } from "./host";
import { useInterfaceTranslation } from "./i18n/client";
import { isRemoteView } from "./remoteView";
import type { Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { workspaceKey } from "./viewLayout";

/**
 * A page of 모아보기 open over all of its place (docs/ui-behavior/dashboard.md):
 * the View that shows it, wherever that View stands, laid over the tiles, live
 * and with its sign-in. Esc and the way back return to the tiles, which stay
 * mounted beneath where they were.
 */
export function GatheredPage({ page, projects, actions }: { page: DashboardPage; projects: readonly Workspace[]; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [requestId, setRequestId] = useState<string | null>(null);
  const answer = useShellStore((s) => answerOf(s.rest?.dashboard, requestId));
  // An answer is kept a while and then replaced by later ones; the View it named is this page's until another ask.
  const [view, setView] = useState<DashboardView | null>(null);
  const inventory = useShellStore((s) => s.rest?.browser_views);
  const row = useMemo(() => (view ? (inventory ?? []).find((one) => one.device_id === view.device_id && one.path === view.path && one.view_id === view.display_id) : undefined), [inventory, view]);
  const ask = () => setRequestId(actions.openGathered(page.id));
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    ask();
    // Asked once as the page opens.
  }, []);
  useEffect(() => {
    if (answer?.view) setView(answer.view);
  }, [answer]);
  // The View it was opened in can close under it, as an agent's does with its session: the page is asked for again, and stands on.
  const seen = useRef(false);
  useEffect(() => {
    if (row) seen.current = true;
    else if (seen.current && view) {
      seen.current = false;
      setView(null);
      ask();
    }
  }, [row, view]);
  const close = () => useUiStore.getState().setGathered({ whole: null });
  useEscapeLayer(true, close);
  const head = useRef<HTMLButtonElement>(null);
  const returnFocus = useReturnFocus(true);
  useLayoutEffect(() => {
    head.current?.focus({ preventScroll: true });
    return () => queueMicrotask(() => returnFocus(new Event("closeAutoFocus", { cancelable: true })));
  }, [returnFocus]);
  const name = pageName(page, projectOfPage(page, projects));
  const key = view ? hostKey(workspaceKey(view), view.display_id) : null;
  const state = useBrowserStore((s) => (key ? (s.pages[key] ?? null) : null));
  const address = page.kind === "address" ? addressShown(state?.url || row?.url || page.label) : page.label;
  const command = (sent: BrowserCommand) => (view ? browserBridge()?.command(workspaceKey(view), view.display_id, sent) : undefined);
  return (
    <section className="absolute inset-0 z-10 flex flex-col bg-background" aria-label={name} data-gathered-whole-page={page.id}>
      <div className="flex h-(--size-tab-strip) shrink-0 items-center gap-xs border-b border-border pl-xs pr-sm">
        <Hint label={t("common.back")}><Button variant="ghost" size="icon-sm" disabled={!state?.canGoBack} onClick={() => command("back")} data-browser-command="back"><ArrowLeftIcon /></Button></Hint>
        <Hint label={t("documents.browserForward")}><Button variant="ghost" size="icon-sm" disabled={!state?.canGoForward} onClick={() => command("forward")} data-browser-command="forward"><ArrowRightIcon /></Button></Hint>
        {state?.loading ? (
          <Hint label={t("documents.browserStop")}><Button variant="ghost" size="icon-sm" onClick={() => command("stop")} data-browser-command="stop"><XIcon /></Button></Hint>
        ) : (
          <Hint label={t("documents.browserReload")}><Button variant="ghost" size="icon-sm" onClick={() => command("reload")} data-browser-command="reload"><RotateCwIcon /></Button></Hint>
        )}
        <span className="min-w-0 shrink truncate text-body font-semibold">{name}</span>
        {address === name ? null : <span className="min-w-0 flex-1 truncate font-mono text-caption text-muted-foreground" title={address} data-gathered-address="true">{address}</span>}
        <span className="flex-1" />
        <Button ref={head} variant="ghost" size="sm" onClick={close} data-gathered-back="true">{t("gathered.back")}<Kbd>Esc</Kbd></Button>
      </div>
      {answer?.reason && !view ? (
        <AreaEmpty state="gathered-refused" text={t("gathered.notOpened")}>
          <Button variant="secondary" onClick={ask} data-gathered-retry="true">{t("gathered.tryAgain")}</Button>
        </AreaEmpty>
      ) : !browserBridge() ? (
        <AreaEmpty state="browser-host" text={t(isRemoteView() ? "documents.browserUpdateHere" : "documents.browserDesktopOnly")} />
      ) : view && row ? (
        <PagePlace view={view} row={{ id: view.display_id, area_id: row.area_id, url: row.url ?? "", load: row.load ?? 0 }} grant={page.grant ?? null} label={page.label} address={address} />
      ) : (
        <AreaEmpty state="gathered-opening" text={t("gathered.opening")} />
      )}
    </section>
  );
}

/** The place the host lays the page over; an outside file is woken by its grant first, as its tab does. */
function PagePlace({ view, row, grant, label, address }: { view: DashboardView; row: BrowserDisplayRow; grant: string | null; label: string; address: string }) {
  const { t } = useInterfaceTranslation();
  const slot = useRef<HTMLDivElement>(null);
  const workspace = workspaceKey(view);
  const state = useBrowserStore((s) => s.pages[hostKey(workspace, row.id)] ?? null);
  const still = useBrowserStore((s) => s.stills[OVER_PAGE]);
  const screen = isRemoteView();
  const own = grant !== null && !screen;
  useShownGrant(own ? grant : null);
  const wake = useExternalWake(grant ?? "", row.load, own);
  const awake = !own || wake.status === "awake";
  const failed = own && wake.status === "failed";
  // In another machine's screen an outside page is that machine's route, named by the file's name alone.
  const url = grant !== null && screen ? outsidePageAddress(label) : row.url;
  useLayoutEffect(() => {
    const element = slot.current;
    if (!element || !awake) return undefined;
    const placed = showPageOver(view, { id: row.id, area_id: row.area_id, load: row.load, url, ...(own && grant ? { grant } : {}) }, element);
    return placed;
  }, [workspace, row.id, row.area_id, row.load, url, awake, own, grant]);
  // The page takes the keyboard once it is there, so it is usable as it opens.
  useEffect(() => {
    if (awake) focusBrowserDisplay(workspace, row.id);
  }, [workspace, row.id, awake]);
  return (
    <div ref={slot} className="relative min-h-0 min-w-0 flex-1" data-gathered-slot={row.id}>
      {failed ? <AreaEmpty state="gathered-refused" text={t("gathered.missing", { file: label })} /> : (
        <PageFace displayId={row.id} address={address} failure={state?.failure ?? null} still={still} onReload={() => browserBridge()?.command(workspace, row.id, "reload")} />
      )}
    </div>
  );
}
