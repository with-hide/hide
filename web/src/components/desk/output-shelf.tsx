import { ChevronDownIcon, ChevronUpIcon, FilesIcon, GlobeIcon, ImageIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { DeskOutput } from "../../desk";
import { pullNumber } from "../../deskDesk";
import { fileIcon } from "../../fileIcons";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { AgentRow, SessionPull } from "../../snapshot";
import { FileMark } from "../file-mark";
import { MadeParts } from "../made-parts";
import { AgentPrMark } from "../pr-mark";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { Hint } from "../ui/tooltip";
import { UnseenMark } from "./desk-job-card";
import { PreviewPicture, PreviewTile, tileOf } from "./preview-tile";

const ICON = "size-(--size-icon-sm) shrink-0 text-muted-foreground";

/**
 * Where the chips stand: `shelf`, the line under the head of the session beside Desk; `head`, a Hide Bot thread's
 * session tab and replies tab, in one row with the pane head's own chips (`PaneWorkChip`, the children button), at
 * their size (operator decision 2026-12-04).
 */
export type ShelfChipSize = "shelf" | "head";
const CHIP: Record<ShelfChipSize, string> = {
  shelf: "h-(--size-control-lg) min-w-0 gap-xs px-sm text-body font-normal text-foreground data-[state=open]:bg-secondary",
  head: "h-(--size-sidebar-line-detail) min-w-0 gap-xxs rounded-xs px-xs text-micro font-normal text-subtle-foreground data-[state=open]:bg-secondary",
};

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
    all.push({ url: output.url, number, title, state: output.pr_state, own: true, holders: [], stale: false, last_read_at_unix_ms: null });
    shown.set(output.url, output);
  }
  return { pulls: all, shown };
}

/** Where a View is (B23): a file's folder under its checkout, a page's address. */
export function viewWhere(output: DeskOutput): string | null {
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
 * The session's outputs under its head (PRD desk-own-desk D-08, D-17, D-18,
 * B21-B27; shelf 안 1): its `뷰 N` chip and its pull requests (`ShelfChips`).
 * A session that opened nothing has no `뷰` chip, and one with neither has no
 * shelf.
 */
export function OutputShelf({ outputs, more = false, pulls, onOpen, onPull, row = null }: {
  /** Newest first, at most 32 (`DeskJob.outputs`). */
  outputs: readonly DeskOutput[];
  /** Older Views were left out of `outputs` (B27). */
  more?: boolean;
  pulls: readonly SessionPull[];
  onOpen: (output: DeskOutput) => void;
  /** Opens a pull request of the session's list; `external` (⌘-press) opens it on its host, as every PR mark does. */
  onPull: (pull: SessionPull, external: boolean) => void;
  /** The session's row, whose PR card a lone pull request shows under the pointer as the pane head's mark does. */
  row?: AgentRow | null;
}) {
  const count = shelfCount(outputs, pulls);
  if (count === 0) return null;
  return (
    <section className="flex shrink-0 items-center gap-xs overflow-hidden border-b border-border px-md py-xs" data-desk-shelf={count}>
      <ShelfChips outputs={outputs} more={more} pulls={pulls} row={row} size="shelf" onOpen={onOpen} onPull={onPull} />
    </section>
  );
}

/** How many chips' worth of Views and pull requests the outputs and the pull list make: the Views, plus each pull request once. */
export function shelfCount(outputs: readonly DeskOutput[], pulls: readonly SessionPull[]): number {
  const views = shelfViews(outputs);
  return views.toLook.length + views.seen.length + shelfPulls(outputs, pulls).pulls.length;
}

/**
 * What a session made, as chips, in the pane head's order (`MadeParts`): one `뷰 N` chip, with the 볼 것 mark while any
 * View is not looked at yet, then `work` (the work chip, or a thread's missions), then the PR mark every row and the
 * pane head draw (`AgentPrMark`), over the session's row's list or, with no row, the pull requests gathered here. The
 * `뷰 N` chip opens its list floating over the conversation, which neither the conversation nor the input box moves
 * for; a press on a row opens it on Desk's desk and closes the list, as Escape and a press outside do. A View row
 * shows its preview tile beside it under the pointer.
 */
export function ShelfChips({ outputs, more = false, pulls, row = null, work = null, size, onOpen, onPull }: {
  /** Newest first, at most 32 (`DeskJob.outputs`). */
  outputs: readonly DeskOutput[];
  /** Older Views were left out of `outputs` (B27). */
  more?: boolean;
  pulls: readonly SessionPull[];
  /** The session's row, whose PR card a lone pull request shows under the pointer as the pane head's mark does. */
  row?: AgentRow | null;
  /** Between the Views and the pull requests, as the pane head draws its work chip there. */
  work?: ReactNode;
  size: ShelfChipSize;
  onOpen: (output: DeskOutput) => void;
  /** Opens a pull request of the session's list; `external` (⌘-press) opens it on its host, as every PR mark does. */
  onPull: (pull: SessionPull, external: boolean) => void;
}) {
  const views = shelfViews(outputs);
  const prs = shelfPulls(outputs, pulls);
  const count = views.toLook.length + views.seen.length;
  const openPull = (pull: SessionPull) => {
    const output = prs.shown.get(pull.url);
    return output ? onOpen(output) : onPull(pull, false);
  };
  return (
    <MadeParts
      views={count > 0 ? <ViewsChip toLook={views.toLook} seen={views.seen} more={more} size={size} onOpen={onOpen} /> : null}
      work={work}
      pr={prs.pulls.length > 0 ? <AgentPrMark agent={row} pulls={prs.pulls} side="bottom" onOpen={openPull} onExternal={(pull) => onPull(pull, true)} /> : null}
    />
  );
}

/** `뷰 N` and its floating list (B21-B25, B27). */
function ViewsChip({ toLook, seen, more, size, onOpen }: { toLook: DeskOutput[]; seen: DeskOutput[]; more: boolean; size: ShelfChipSize; onOpen: (output: DeskOutput) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const Chevron = open ? ChevronUpIcon : ChevronDownIcon;
  const count = toLook.length + seen.length;
  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm" className={cn(CHIP[size], "shrink-0")} aria-label={toLook.length > 0 ? `${t("desk.views.chip", { count })}, ${t("desk.outputs.unseen")}` : t("desk.views.chip", { count })} data-desk-views={count} data-desk-views-unseen={toLook.length > 0 ? "true" : undefined}>
          <ViewsChipFace count={count} unseen={toLook.length > 0} />
          <Chevron aria-hidden="true" className={ICON} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" aria-label={t("desk.views.title")} className="max-h-(--size-desk-shelf-list) w-(--size-pr-popover) overflow-y-auto" data-desk-views-list={count}>
        {toLook.length > 0 ? <>
          <DropdownMenuLabel data-desk-views-group="to_look">{t("desk.views.toLook", { count: toLook.length })}</DropdownMenuLabel>
          {toLook.map((output) => <ViewRow key={output.id} output={output} unseen onOpen={onOpen} />)}
        </> : null}
        {toLook.length > 0 && seen.length > 0 ? <DropdownMenuSeparator /> : null}
        {seen.length > 0 ? <>
          <DropdownMenuLabel data-desk-views-group="seen">{t("desk.views.seen", { count: seen.length })}</DropdownMenuLabel>
          {seen.map((output) => <ViewRow key={output.id} output={output} unseen={false} onOpen={onOpen} />)}
        </> : null}
        {more ? <p className="px-sm py-xs text-caption text-muted-foreground" data-desk-views-older="true">{t("desk.views.older")}</p> : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** `뷰 N`'s face, with the 볼 것 mark while any View is not looked at: the window's chip, and the phone's thread head's (mission-135). */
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

/** One View in the list (B23, B24): its kind, its name, where it is, the turn mark while not looked at; its preview tile beside it under the pointer. */
function ViewRow({ output, unseen, onOpen }: { output: DeskOutput; unseen: boolean; onOpen: (output: DeskOutput) => void }) {
  const where = viewWhere(output);
  return (
    <Hint label={output.label} side="left" content={<PreviewTile file={tileOf(output)} />}>
      <DropdownMenuItem data-desk-view-row={output.id} data-desk-view-unseen={unseen ? "true" : undefined} onSelect={() => onOpen(output)}>
        <span className="flex size-(--size-icon) shrink-0 items-center justify-center"><ViewMark output={output} /></span>
        <span className="min-w-0 flex-1 truncate text-foreground">{output.label}</span>
        {where ? <span className="max-w-[40%] shrink-0 truncate text-caption text-muted-foreground" data-desk-view-where="true">{where}</span> : null}
        {unseen ? <UnseenMark /> : null}
      </DropdownMenuItem>
    </Hint>
  );
}
