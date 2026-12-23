import { FilesIcon, GlobeIcon, ImageIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import type { DeskOutput } from "../../desk";
import { pullNumber } from "../../deskDesk";
import { fileIcon } from "../../fileIcons";
import { useInterfaceTranslation } from "../../i18n/client";
import { relativeActivity } from "../../projects";
import { useMinuteClock } from "../elapsed";
import { cn } from "../../lib/utils";
import type { AgentRow, SessionPull } from "../../snapshot";
import { FileMark } from "../file-mark";
import { AgentPrMark } from "../pr-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { UnseenMark } from "./desk-job-card";
import { PreviewPicture, PreviewTile, tileOf, type TileFile } from "./preview-tile";

const ICON = "size-(--size-icon-sm) shrink-0 text-muted-foreground";

/**
 * The Views a session opened, split as the list draws them (PRD desk-own-desk
 * D-08, D-18, B21, B23): those not looked at yet, then those looked at, each
 * newest first as the core lists them. A pull request is not a View.
 */
export function shelfViews(outputs: readonly DeskOutput[]): { toLook: DeskOutput[]; seen: DeskOutput[] } {
  const views = outputs.filter((output) => output.kind !== "pr");
  return { toLook: views.filter((output) => !output.seen), seen: views.filter((output) => output.seen) };
}

/**
 * The Views to look at, handed to the tray over the input box (`ThreadAsks`' `views`): the lines not looked at yet of
 * the list the session head's `뷰 N개` chip draws, newest first, each opening as that chip's row does.
 */
export type TrayViews = { toLook: readonly ViewLine[] };

/** What the tray lists as 볼 것 of a list's lines: the ones not looked at yet, none when all are. */
export function trayViews(lines: readonly ViewLine[]): TrayViews | null {
  const toLook = lines.filter((line) => line.unseen);
  return toLook.length > 0 ? { toLook } : null;
}

/** What the tray lists as 볼 것 of a session's outputs: the `뷰 N개` chip's Views to look at (`shelfViews`), as its rows. */
export function outputTrayViews(outputs: readonly DeskOutput[], onOpen: (output: DeskOutput) => void): TrayViews | null {
  return trayViews(outputLines(shelfViews(outputs).toLook, onOpen));
}

/** Views (`shelfViews`) as the lines their `뷰 N` list draws (`ViewRow`), in the order given, each opening as `onOpen` opens it. */
export function outputLines(outputs: readonly DeskOutput[], onOpen: (output: DeskOutput) => void): ViewLine[] {
  return outputs.map((output) => ({
    id: output.id,
    mark: <ViewMark output={output} />,
    label: output.label,
    where: viewWhere(output),
    unseen: !output.seen,
    tile: tileOf(output),
    open: () => onOpen(output),
  }));
}

/**
 * The session's pull requests as the PR mark takes them: its own list, then any a View showed that the list does not
 * hold, each once; `shown` keeps the View of each of those, which opens as that View (its project's card).
 */
export function shelfPulls(outputs: readonly DeskOutput[], pulls: readonly SessionPull[]): { pulls: SessionPull[]; shown: ReadonlyMap<string, DeskOutput> } {
  const all = [...pulls];
  const shown = new Map<string, DeskOutput>();
  for (const output of outputs) {
    if (output.kind !== "pr" || !output.url || all.some((pull) => pull.url === output.url)) continue;
    if (!output.pr_state) throw new Error(`PR output ${output.id} carries no pr_state`);
    const number = pullNumber(output.url);
    if (number === null) throw new Error(`PR output ${output.id} names no number in its address`);
    // The core labels a pull request's View `#<number> <title>` (`DeskJobOutput`); the mark writes the number itself.
    const title = output.label.startsWith(`#${number} `) ? output.label.slice(`#${number} `.length) : output.label;
    all.push({ url: output.url, number, title, state: output.pr_state, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null });
    shown.set(output.url, output);
  }
  return { pulls: all, shown };
}

/** Where a View is (B23): a file's folder under its checkout, a page's address. */
export function viewWhere(output: { url?: string | null; path: string | null; checkout: string | null }): string | null {
  if (output.url) return output.url.replace(/^[a-z]+:\/\//iu, "").replace(/\/$/u, "");
  if (!output.path) return null;
  const root = output.checkout ? `${output.checkout.replace(/\/$/u, "")}/` : null;
  const inside = root && output.path.startsWith(root) ? output.path.slice(root.length) : output.path;
  const folder = inside.split("/").slice(0, -1).join("/");
  return folder || null;
}

/** A row's kind mark (B23): an image's small picture, a page's globe, a document's file type. */
export function ViewMark({ output }: { output: DeskOutput }) {
  if (output.kind === "image") {
    return (
      <span className="flex h-(--size-icon) w-(--size-control-sm) shrink-0 items-center justify-center overflow-hidden rounded-xs border border-border bg-muted" aria-hidden="true">
        <PreviewPicture file={tileOf(output)} className="size-full object-cover object-top" fallback={<ImageIcon aria-hidden="true" className={ICON} />} />
      </span>
    );
  }
  if (output.kind === "page") return <GlobeIcon aria-hidden="true" className={ICON} />;
  return <FileMark icon={fileIcon(output.label)} className={ICON} />;
}

/**
 * The Views the session at Desk's left opened, as its head's `뷰 N개` chip (`ViewsMenu`, the pane head's chip) lists
 * them (PRD desk-own-desk D-08, D-18, B21-B25, B27): `볼 것 n` first and `본 것 n` after, each newest first as the
 * core lists them, the list floating over the conversation, which neither the conversation nor the input box moves
 * for; a press on a row opens it on Desk's desk and closes the list, as Escape and a press outside do, and a row shows
 * its preview tile beside it under the pointer. A session that opened no View draws no chip.
 */
export function SessionViews({ outputs, more = false, onOpen }: {
  /** Newest first, at most 32 (`DeskJob.outputs`). */
  outputs: readonly DeskOutput[];
  /** Older Views were left out of `outputs` (B27). */
  more?: boolean;
  onOpen: (output: DeskOutput) => void;
}) {
  const { t } = useInterfaceTranslation();
  const { toLook, seen } = shelfViews(outputs);
  const count = toLook.length + seen.length;
  if (count === 0) return null;
  const lines = { toLook: outputLines(toLook, onOpen), seen: outputLines(seen, onOpen) };
  const columns = viewColumns([...lines.toLook, ...lines.seen]);
  return (
    <ViewsMenu
      count={count}
      unseen={toLook.length > 0}
      hint={t("desk.views.title")}
      data-desk-views={count}
      data-desk-views-unseen={toLook.length > 0 ? "true" : undefined}
      list={
        <DropdownMenuContent align="start" aria-label={t("desk.views.title")} className={cn("max-h-(--size-desk-shelf-list) w-(--size-pr-popover) overflow-y-auto", columns.grid)} data-desk-views-list={count}>
          {toLook.length > 0 ? <>
            <DropdownMenuLabel className="col-span-full" data-desk-views-group="to_look">{t("desk.views.toLook", { count: toLook.length })}</DropdownMenuLabel>
            {lines.toLook.map((line) => <ViewRow key={line.id} line={line} columns={columns} />)}
          </> : null}
          {toLook.length > 0 && seen.length > 0 ? <DropdownMenuSeparator className="col-span-full" /> : null}
          {seen.length > 0 ? <>
            <DropdownMenuLabel className="col-span-full" data-desk-views-group="seen">{t("desk.views.seen", { count: seen.length })}</DropdownMenuLabel>
            {lines.seen.map((line) => <ViewRow key={line.id} line={line} columns={columns} />)}
          </> : null}
          {more ? <p className="col-span-full px-sm py-xs text-caption text-muted-foreground" data-desk-views-older="true">{t("desk.views.older")}</p> : null}
        </DropdownMenuContent>
      }
    />
  );
}

/**
 * The PR mark of the session at Desk's left, the mark every row and the pane head draw (`AgentPrMark`): its row's
 * list, else the pull requests gathered here, and any a View showed that the list does not hold, which opens as that
 * View (`shelfPulls`). A session with no pull request draws none.
 */
export function SessionPrMark({ outputs, pulls, row = null, onOpen, onPull }: {
  outputs: readonly DeskOutput[];
  pulls: readonly SessionPull[];
  /** The session's row, whose PR card a lone pull request shows under the pointer as the pane head's mark does. */
  row?: AgentRow | null;
  onOpen: (output: DeskOutput) => void;
  /** Opens a pull request of the session's list; `external` (⌘-press) opens it on its host, as every PR mark does. */
  onPull: (pull: SessionPull, external: boolean) => void;
}) {
  const prs = shelfPulls(outputs, pulls);
  if (prs.pulls.length === 0) return null;
  const openPull = (pull: SessionPull) => {
    const output = prs.shown.get(pull.url);
    return output ? onOpen(output) : onPull(pull, false);
  };
  return <AgentPrMark agent={row} pulls={prs.pulls} side="bottom" onOpen={openPull} onExternal={(pull) => onPull(pull, true)} />;
}

/**
 * `뷰 N개` on a session's head and the list of its Views under it, one chip wherever a session's head is drawn: a
 * pane's head (`PaneViews`) and the head of the session beside a Hide Bot thread (`SessionViews`). The files icon,
 * dotted while any View is not looked at (PRD unseen-agent-views B10), and its words, which give way below the narrow
 * pane head; a press opens `list`, the chip drawn pressed while it is open. Its name says the count and, while one is
 * not looked at, 볼 것.
 */
export function ViewsMenu({ count, unseen, hint, list, className, ...props }: Omit<ComponentProps<typeof Button>, "children"> & {
  count: number;
  unseen: boolean;
  /** What the list is, in the chip's hint. */
  hint: string;
  /** The list, a `DropdownMenuContent` of the caller's rows. */
  list: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const label = t("feedback.views", { count });
  return (
    <DropdownMenu>
      <Hint label={hint}>
        <DropdownMenuTrigger asChild>
          <Button
            variant="ghost"
            size="inline"
            aria-label={unseen ? `${label}, ${t("agents.mark.look")}` : label}
            className={cn("h-(--size-sidebar-line-detail) gap-xxs px-xs font-normal text-inherit hover:text-inherit data-[state=open]:bg-secondary", className)}
            {...props}
          >
            <span className="relative flex shrink-0">
              <FilesIcon aria-hidden="true" className="size-(--size-icon-sm)" />
              {/* Any View still unseen dots the chip's icon: the row's 볼 것 mark already says there is something to look at, the dot says it is in here. */}
              {unseen ? <span role="img" aria-label={t("agents.mark.look")} className="absolute -right-xxs -top-xxs size-(--size-tab-status-dot) rounded-full bg-warning" /> : null}
            </span>
            <span className="pane-head-narrow:hidden">{label}</span>
          </Button>
        </DropdownMenuTrigger>
      </Hint>
      {list}
    </DropdownMenu>
  );
}

/** `뷰 N`'s face on the phone's thread head (mission-135), with the 볼 것 mark while any View is not looked at. */
export function ViewsChipFace({ count, unseen, icon = ICON }: { count: number; unseen: boolean; icon?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <>
      <FilesIcon aria-hidden="true" className={icon} />
      <span>{t("desk.views.chip", { count })}</span>
      {unseen ? <UnseenMark /> : null}
    </>
  );
}

/**
 * One View as every list of them draws it: the pane head's `뷰 N` menu (`PaneViews`), the `뷰 N` chip's menu of a
 * session at Desk's left (`SessionViews`), and the 볼 것 line of the tray over the input box
 * (`ThreadAsks`). Each screen hands its own Views as these values (`outputLines`, `openedLines`).
 */
export type ViewLine = {
  id: string;
  /** Its kind's mark: a document's file type, a page's globe, an image's small picture. */
  mark: ReactNode;
  label: string;
  /** Where it is (`viewWhere`): a file's folder under its checkout, a page's address. */
  where: string | null;
  /** Its full path or address, under its name on a rest, for a View that has no preview tile. */
  address?: string | null;
  /** The operator's comments on it, where the list knows them (the pane's). */
  comments?: number;
  /** When it was last opened, in unix milliseconds, where the list knows it (the pane's). */
  opened?: number;
  unseen: boolean;
  /** Its preview tile beside it on a rest, for a View the list can draw one of. */
  tile?: TileFile | null;
  open: () => void;
};

/** The grid's tracks by how many of the comment count, the time and the 볼 것 mark are drawn after the mark, the name and where it is. */
const VIEW_GRID = [
  "grid-cols-[auto_minmax(0,1fr)_fit-content(40%)]",
  "grid-cols-[auto_minmax(0,1fr)_fit-content(40%)_auto]",
  "grid-cols-[auto_minmax(0,1fr)_fit-content(40%)_auto_auto]",
  "grid-cols-[auto_minmax(0,1fr)_fit-content(40%)_auto_auto_auto]",
] as const;

/** Which right-hand columns a list of lines fills, and the grid that holds them: a column no line fills is not drawn, so it leaves no gap, and each line stands on the list's columns. */
export type ViewColumns = { comments: boolean; opened: boolean; unseen: boolean; grid: string };

export function viewColumns(lines: readonly ViewLine[]): ViewColumns {
  const comments = lines.some((line) => (line.comments ?? 0) > 0);
  const opened = lines.some((line) => line.opened !== undefined);
  const unseen = lines.some((line) => line.unseen);
  return { comments, opened, unseen, grid: cn("grid gap-x-sm", VIEW_GRID[Number(comments) + Number(opened) + Number(unseen)]) };
}

/**
 * One View's row (B23, B24; PRD unseen-agent-views B10): its kind, its name, where it is, then the comment count, when
 * it was last opened and the 볼 것 mark while not looked at, each in the list's own column; its preview tile, or its
 * full address, beside it on a rest. In a menu it is the menu's item; in the tray (`place="tray"`) a row of the tray,
 * placed by the tray (`className`).
 */
export function ViewRow({ line, columns, place = "menu", className }: { line: ViewLine; columns: ViewColumns; place?: "menu" | "tray"; className?: string }) {
  const { t } = useInterfaceTranslation();
  const now = useMinuteClock();
  const opened = line.opened === undefined ? null : relativeActivity(line.opened, now, t);
  const marks = { "data-desk-view-row": line.id, "data-desk-view-unseen": line.unseen ? "true" : undefined };
  const row = "col-span-full grid grid-cols-subgrid items-center";
  const face = (
    <>
      <span className="flex h-(--size-icon) min-w-(--size-icon) shrink-0 items-center justify-center">{line.mark}</span>
      <span className="truncate text-foreground">{line.label}</span>
      <span className="truncate text-caption text-muted-foreground" data-desk-view-where={line.where ? "true" : undefined}>{line.where}</span>
      {columns.comments ? <span className="text-right text-caption tabular-nums text-muted-foreground" data-desk-view-comments={line.comments ? line.id : undefined}>{line.comments ? t("feedback.views.comments", { count: line.comments }) : null}</span> : null}
      {/* When it was last opened, in the short form the sidebar's ages use; a View stored before opens were stamped shows none. */}
      {columns.opened ? <span className="text-right font-mono text-caption tabular-nums text-muted-foreground" data-desk-view-opened={opened ? line.id : undefined}>{opened}</span> : null}
      {columns.unseen ? <span className="flex justify-end">{line.unseen ? <UnseenMark /> : null}</span> : null}
    </>
  );
  const hint = line.address ? `${line.label}\n${line.address}` : line.label;
  return (
    <Hint label={hint} side="left" content={line.tile ? <PreviewTile file={line.tile} /> : undefined}>
      {place === "menu" ? (
        <DropdownMenuItem className={row} {...marks} onSelect={line.open}>{face}</DropdownMenuItem>
      ) : (
        <RowButton className={cn(row, "rounded-none", className)} onClick={line.open} {...marks}>{face}</RowButton>
      )}
    </Hint>
  );
}
