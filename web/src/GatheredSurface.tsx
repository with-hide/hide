import { FileCodeIcon, GlobeIcon, MoreHorizontalIcon, PlusIcon } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { AddPageDialog } from "./AddPageDialog";
import { GatheredPage } from "./GatheredPage";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "./components/entry-menu";
import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { RowOverlayButton } from "./components/ui/row-button";
import { Hint } from "./components/ui/tooltip";
import { gatheredPages, MADE_SHOWN, pageDetail, pageName, projectOfPage, stoppedWords } from "./gathered";
import type { DashboardPage } from "./generated/snapshot";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { composingKey } from "./keys";
import { cn } from "./lib/utils";
import { useStillDrawable, useStillPicture } from "./pageStills";
import type { Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// 모아보기 (docs/ui-behavior/dashboard.md): every page of the device's
// projects in one place, as the picture Hide took when it was last drawn. A
// tile never loads its page; pressing it opens that very page whole
// (`GatheredPage.tsx`).

/** The longest name a page takes, as the core cuts it (`MAX_NAME_CHARS`). */
const NAME_LIMIT = 120;

type PageAction = "whole" | "view" | "pin" | "unpin" | "rename" | "remove";

/**
 * The whole surface, filling whatever place holds it: it scrolls inside
 * itself, and the page open whole lies over the tiles, which stay where they
 * were. `projects` are the device's, `projectId` one of them when one is
 * chosen; the holder places `AddPageButton` in its own head.
 */
export function GatheredSurface({ projects, deviceId, projectId, actions }: { projects: readonly Workspace[]; deviceId: string; projectId: string | null; actions: Actions }) {
  const wholeId = useUiStore((s) => s.gathered.whole);
  // Open for as long as the list has it, and until this surface leaves the screen.
  const whole = useShellStore((s) => (wholeId === null ? null : (s.rest?.dashboard?.pages.find((page) => page.id === wholeId) ?? null)));
  useEffect(() => () => useUiStore.getState().setGathered({ whole: null }), [deviceId]);
  const under = whole !== null || undefined;
  return (
    <div className="relative flex size-full min-h-0 min-w-0 flex-col" data-gathered="true">
      <div className="min-h-0 flex-1 overflow-y-auto" inert={under} aria-hidden={under}>
        <Tiles projects={projects} deviceId={deviceId} projectId={projectId} actions={actions} />
      </div>
      {whole ? <GatheredPage key={whole.id} page={whole} projects={projects} actions={actions} /> : null}
    </div>
  );
}

function Tiles({ projects, deviceId, projectId, actions }: { projects: readonly Workspace[]; deviceId: string; projectId: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const dashboard = useShellStore((s) => s.rest?.dashboard);
  const live = useShellStore((s) => s.connection === "live");
  const groups = useMemo(() => gatheredPages(dashboard, deviceId, projects, projectId), [dashboard, deviceId, projects, projectId]);
  const allMade = useUiStore((s) => s.gathered.all);
  const [replacing, setReplacing] = useState<string | null>(null);
  // Whether each page's file is still there is asked as the surface comes on screen and when the window comes back to it.
  useEffect(() => {
    if (!live) return undefined;
    const look = () => actions.lookAtGathered(deviceId);
    look();
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [actions, deviceId, live]);
  const tile = (page: DashboardPage) => <PageTile key={page.id} page={page} project={projectOfPage(page, projects)} actions={actions} onChooseAgain={() => setReplacing(page.id)} />;
  const made = allMade ? groups.made : groups.made.slice(0, MADE_SHOWN);
  const nothing = groups.pinned.length + groups.servers.length + groups.made.length === 0;
  return (
    <div className="mx-auto flex w-full max-w-(--size-overview-sheet-w) flex-col gap-xxl px-xl py-xl">
      {nothing ? (
        <div className="flex flex-col items-center gap-xs py-xxxl text-center" data-gathered-empty="true">
          <p className="text-subhead font-semibold">{t("gathered.empty")}</p>
          <p className="break-keep text-body text-muted-foreground">{t("gathered.emptyNote")}</p>
        </div>
      ) : null}
      {groups.pinned.length > 0 ? <PageGroup id="pinned" title={t("gathered.pinned")}>{groups.pinned.map(tile)}</PageGroup> : null}
      {groups.servers.length > 0 ? <PageGroup id="server" title={t("gathered.servers")} note={t("gathered.serversNote")}>{groups.servers.map(tile)}</PageGroup> : null}
      {groups.made.length > 0 ? (
        <PageGroup
          id="made"
          title={t("gathered.made")}
          note={t("gathered.madeNote")}
          action={groups.made.length > MADE_SHOWN ? (
            <Button variant="text" size="inline" className="text-caption" aria-expanded={allMade} onClick={() => useUiStore.getState().setGathered({ all: !allMade })} data-gathered-all={groups.made.length}>
              {allMade ? t("gathered.showLess") : t("gathered.showAll", { count: groups.made.length })}
            </Button>
          ) : null}
        >
          {made.map(tile)}
        </PageGroup>
      ) : null}
      {replacing !== null ? <AddPageDialog deviceId={deviceId} replace={replacing} actions={actions} onClose={() => setReplacing(null)} /> : null}
    </div>
  );
}

/** `HTML이나 주소 붙이기`, for the head of the place that holds the surface. */
export function AddPageButton({ deviceId, actions }: { deviceId: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="secondary" size="sm" onClick={() => setOpen(true)} data-gathered-add="true"><PlusIcon />{t("gathered.add")}</Button>
      {open ? <AddPageDialog deviceId={deviceId} actions={actions} onClose={() => setOpen(false)} /> : null}
    </>
  );
}

function PageGroup({ id, title, note, action, children }: { id: string; title: string; note?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-md" aria-label={title} data-gathered-group={id}>
      <div className="flex items-baseline gap-sm">
        <h2 className="shrink-0 text-title font-semibold">{title}</h2>
        {note ? <p className="min-w-0 truncate text-caption text-muted-foreground">{note}</p> : null}
        <span className="flex-1" />
        {action}
      </div>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(min(var(--size-panel-min),100%),1fr))] gap-x-md gap-y-lg">{children}</ul>
    </section>
  );
}

/**
 * One page: its picture, its name and where it is from. The whole tile opens
 * it; what else can be done shows over the picture under the pointer or the
 * keyboard, and in the right-click menu.
 */
function PageTile({ page, project, actions, onChooseAgain }: { page: DashboardPage; project: Workspace | null; actions: Actions; onChooseAgain: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const [naming, setNaming] = useState(false);
  const now = Date.now();
  const name = pageName(page, project);
  const detail = pageDetail(page, name, now, language, t);
  const stopped = stoppedWords(page, now, language, t);
  const missing = page.state === "missing";
  const open = () => useUiStore.getState().setGathered({ whole: page.id });
  const act = (action: PageAction) => {
    if (action === "whole") open();
    else if (action === "view") actions.showGatheredView(page.id);
    else if (action === "pin" || action === "unpin") actions.pinGathered(page.id, action === "pin");
    else if (action === "rename") setNaming(true);
    else actions.removeGathered(page.id);
  };
  const entries = (): MenuEntry<PageAction>[] => [
    ...(missing ? [] : [{ id: "whole" as const, label: t("gathered.openWhole"), unavailable: null, icon: "zoom" as const }]),
    ...(project && !missing ? [{ id: "view" as const, label: t("gathered.openView"), unavailable: null, icon: "split_right" as const }] : []),
    // A page only the operator put here stands nowhere without its pin, so taking it off is the one way out.
    ...(page.group !== "pinned" ? [{ id: "pin" as const, label: t("gathered.pin"), unavailable: null, icon: "pin" as const }] : page.stays ? [{ id: "unpin" as const, label: t("gathered.unpin"), unavailable: null, icon: "pin" as const }] : []),
    { id: "rename", label: t("gathered.rename"), unavailable: null, icon: "rename" },
    { id: "remove", label: t("gathered.remove"), unavailable: null, icon: "close", separated: true },
  ];
  return (
    <li className="min-w-0" data-gathered-page={page.id} data-gathered-state={page.state}>
      <EntryContextMenu label={name} title={name} items={entries} onSelect={act} className="group/page flex flex-col gap-xs">
        <div className="relative aspect-video w-full overflow-hidden rounded-lg border border-border bg-muted">
          <RowOverlayButton hover={false} className="z-10 rounded-lg" aria-label={stopped ? `${name}, ${stopped}` : name} disabled={missing} onClick={open} data-gathered-open={page.id} />
          <PageFace page={page} name={name} dimmed={stopped !== null || missing} />
          {missing ? (
            <TileNote words={t("gathered.missing", { file: page.label })}>
              <Button size="sm" onClick={onChooseAgain} data-gathered-choose-again="true">{t("gathered.chooseAgain")}</Button>
              <Button variant="secondary" size="sm" className="bg-popover" onClick={() => act("remove")} data-gathered-remove="true">{t("gathered.remove")}</Button>
            </TileNote>
          ) : (
            <>
              {stopped !== null ? <TileNote words={stopped} yields /> : null}
              <div className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center gap-xs bg-scrim opacity-0 transition-opacity group-focus-within/page:opacity-100 group-hover/page:opacity-100 has-data-[state=open]:opacity-100" data-gathered-tools="true">
                <Button size="sm" className="pointer-events-auto" onClick={open} data-gathered-whole="true">{t("gathered.openWhole")}</Button>
                {project ? <Button variant="secondary" size="sm" className="pointer-events-auto bg-popover" onClick={() => act("view")} data-gathered-view="true">{t("gathered.openView")}</Button> : null}
                <EntryDropdown
                  label={t("gathered.more", { name })}
                  hint={t("gathered.more", { name })}
                  items={() => entries().filter((entry) => entry.id !== "whole" && entry.id !== "view")}
                  onSelect={act}
                  trigger={<Button variant="secondary" size="icon-sm" className="pointer-events-auto bg-popover" data-gathered-more="true"><MoreHorizontalIcon /></Button>}
                />
              </div>
            </>
          )}
        </div>
        <div className="flex h-(--size-control-sm) min-w-0 items-center gap-xs px-xxs">
          {page.served ? (
            <Hint label={page.state === "on" ? t("gathered.running") : t("gathered.stopped")}>
              <span role="img" aria-label={page.state === "on" ? t("gathered.running") : t("gathered.stopped")} className={cn("size-(--size-rail-dot) shrink-0 rounded-full", page.state === "on" ? "bg-success" : "border border-muted-foreground")} data-gathered-dot={page.state} />
            </Hint>
          ) : null}
          {naming ? (
            <PageNameField name={page.name ?? ""} placeholder={pageName({ ...page, name: undefined }, project)} onDone={(next) => {
              setNaming(false);
              if (next !== null) actions.renameGathered(page.id, next);
            }} />
          ) : (
            <>
              <span className="min-w-0 truncate text-body font-semibold" title={name}>{name}</span>
              <span className="flex-1" />
              {detail ? <span className="min-w-0 max-w-1/2 truncate text-caption text-muted-foreground" title={detail}>{detail}</span> : null}
            </>
          )}
        </div>
      </EntryContextMenu>
    </li>
  );
}

/** What a tile says over its dimmed picture, with the one or two things to do about it; `yields` gives way to the tile's own buttons. */
function TileNote({ words, yields = false, children }: { words: string; yields?: boolean; children?: ReactNode }) {
  return (
    <div className={cn("pointer-events-none absolute inset-0 z-20 flex flex-col items-center justify-center gap-sm px-sm text-center", yields && "transition-opacity group-focus-within/page:opacity-0 group-hover/page:opacity-0")} data-gathered-note="true">
      <p className="line-clamp-2 break-keep rounded-sm bg-background/80 px-sm py-xxs text-body font-semibold">{words}</p>
      {children ? <div className="pointer-events-auto flex flex-wrap justify-center gap-xs">{children}</div> : null}
    </div>
  );
}

/** The page's kept picture, or its name on a quiet ground while it has none to draw. */
function PageFace({ page, name, dimmed }: { page: DashboardPage; name: string; dimmed: boolean }) {
  const drawable = useStillDrawable();
  if (page.still && drawable(page.still)) return <PagePicture still={page.still} name={name} page={page} dimmed={dimmed} />;
  return <NamedGround page={page} name={name} dimmed={dimmed} />;
}

function PagePicture({ still, page, name, dimmed }: { still: string; page: DashboardPage; name: string; dimmed: boolean }) {
  const src = useStillPicture(still);
  if (src === null) return <NamedGround page={page} name={name} dimmed={dimmed} />;
  return <img src={src} alt="" aria-hidden="true" draggable={false} className={cn("size-full select-none object-cover object-top", dimmed && "opacity-(--opacity-dimmed) grayscale")} data-gathered-picture={still} />;
}

function NamedGround({ page, name, dimmed }: { page: DashboardPage; name: string; dimmed: boolean }) {
  const Mark = page.kind === "address" ? GlobeIcon : FileCodeIcon;
  return (
    // What a tile says stands where its name would, and the tile's name is under it.
    <span className={cn("flex size-full flex-col items-center justify-center gap-xs px-md text-center transition-opacity group-focus-within/page:opacity-0 group-hover/page:opacity-0", dimmed && "invisible")} data-gathered-no-picture="true">
      <Mark aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />
      <span className="line-clamp-2 break-keep text-body text-subtle-foreground">{name}</span>
    </span>
  );
}

/** The page's name as a field in its place: Enter or leaving it keeps what was typed, an empty one goes back to the page's own, Escape changes nothing. */
function PageNameField({ name, placeholder, onDone }: { name: string; placeholder: string; onDone: (name: string | null) => void }) {
  const { t } = useInterfaceTranslation();
  const [value, setValue] = useState(name);
  const finish = (next: string | null) => onDone(next !== null && next.trim() !== name.trim() ? next : null);
  return (
    <Input
      autoFocus
      aria-label={t("gathered.nameLabel")}
      className="h-(--size-control-sm) min-w-0 flex-1 px-xs text-body"
      value={value}
      placeholder={placeholder}
      maxLength={NAME_LIMIT}
      onChange={(event) => setValue(event.target.value)}
      onFocus={(event) => event.currentTarget.select()}
      onBlur={() => finish(value)}
      onKeyDown={(event) => {
        if (composingKey(event)) return;
        if (event.key !== "Enter" && event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        finish(event.key === "Enter" ? value : null);
      }}
      data-gathered-name="true"
    />
  );
}
