// The 파일 tab's explorer column (mission-168, Doop frames 3 and 22, P1): every project of the bot in one tree, its start
// folder first and unfolded, then 볼 것: what the bot, its threads and their sessions opened for the operator to look at. The room decides which project is unfolded (`filesProject` in
// `deskRoom.ts`) and draws the unfolded project's tree (`ExplorerTree inline`); this draws the rows around it.

import { ChevronRightIcon, FolderIcon, GlobeIcon, PlusIcon, SearchIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { RoomProject } from "../../deskBots";
import { fileIcon, folderIcon } from "../../fileIcons";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { nameParts, type RoomLook } from "../../filesTab";
import { MarkWithCornerDot } from "../bot-mark";
import { FileMark } from "../file-mark";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { commandLabel } from "../../shortcutLabels";
import { UnseenMark } from "./desk-job-card";
import { ListFoldButton, ListHead } from "./list-head";
import { RailViews } from "./thread-list-rail";

/** A row of the column, as tall and as inset as the tree's own rows, so the projects and the files under them line up. */
const ROW = "h-(--size-pane-child-row) gap-xs rounded-none py-none pr-md pl-sm text-subhead";

/** A mark of the column, as the tree draws its own (`ExplorerTree`). */
const MARK = "size-(--size-tree-mark)";

/**
 * The column (frame 22, P1; frame 23 section 1): `프로젝트 n` with ⌘P's search at its right; one row per project of the
 * bot (`projects`, the core's order, the start folder first), drawn as the tree's folder rows are (its folder mark, its
 * weight and size), with `시작 폴더` on the start folder, the number of its threads alone on the others (`스레드 n개` on
 * hover), and one whose folder is gone muted with `폴더 없음`; the unfolded one's tree (`tree`) under its row; `프로젝트 추가`;
 * then `볼 것` (operator decision 2026-12-20), not looked at first, each with its kind's mark (a page's globe, a file's
 * type by its name, as `ViewKindMark` draws them) and the 볼 것 dot on its corner until it is looked at, its name
 * shortened in the middle so its end stays (`nameParts`) and dimmed once looked at, and the `#n` of the thread that
 * opened it, or `대화` for the bot's own conversation. The head's right end folds the column to its rail (`onFold`,
 * `FilesRail`), as a thread's list folds. With no project, `start` (`시작 폴더 정하기`) stands in the projects' place.
 */
export function FilesExplorer({ projects, unfolded, tree, looks, start, onProject, onAdd, onLook, onSearch, onFold }: {
  projects: readonly RoomProject[];
  unfolded: string | null;
  /** The unfolded project's tree. */
  tree: ReactNode;
  looks: readonly RoomLook[];
  /** What stands in the projects' place while there is none: the start folder's pick. */
  start: ReactNode;
  onProject: (project: string) => void;
  onAdd: () => void;
  onLook: (file: RoomLook) => void;
  onSearch: () => void;
  onFold: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const head = projects.length > 0 ? t("desk.files.projects", { count: projects.length }) : t("desk.files.projectsNone");
  const search = (
    <Hint label={t("commands.open_file")} shortcut={commandLabel("open_file")}>
      <Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={t("commands.open_file")} onClick={onSearch} data-desk-files-search="true"><SearchIcon /></Button>
    </Hint>
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-desk-files-explorer="true">
      <ListHead name={<span className="min-w-0 truncate font-normal text-muted-foreground">{head}</span>} label={head} files={search} fold={<ListFoldButton folded={false} onClick={onFold} />} data-desk-list-head="projects" />
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto py-xs">
        {projects.length === 0 ? <div className="px-sm py-xs">{start}</div> : null}
        {projects.map((row) => {
          const open = row.project.id === unfolded;
          const gone = row.project.gone === true;
          const threads = t("desk.files.threads", { count: row.count });
          return (
            <div key={row.project.id} className={cn("flex flex-col", open ? "min-h-0 shrink" : "shrink-0")}>
              {/* A gone folder cannot unfold: muted, it says why in words (frame 23). */}
              <RowButton className={cn(ROW, "disabled:opacity-100")} aria-expanded={open} disabled={gone} onClick={() => onProject(row.project.id)} data-desk-files-project={row.project.id} data-desk-files-open={open ? "true" : undefined}>
                <ChevronRightIcon aria-hidden="true" className={cn(MARK, "shrink-0 text-muted-foreground", open && "rotate-90")} />
                <FileMark icon={folderIcon(row.project.label, open)} className={cn(MARK, gone && "opacity-(--opacity-dimmed)")} />
                <span className={cn("min-w-0 truncate", gone ? "text-muted-foreground" : "text-foreground")}>{row.project.label}</span>
                {row.start ? <Badge variant="outline" className="shrink-0 font-normal" data-desk-files-start="true">{t("desk.files.start")}</Badge> : null}
                {gone ? (
                  <span className="ml-auto shrink-0 text-caption text-muted-foreground" data-desk-files-gone="true">{t("desk.files.gone")}</span>
                ) : row.start || row.count === 0 ? null : (
                  <Hint label={threads}>
                    <span className="ml-auto shrink-0 text-caption text-muted-foreground tabular-nums" aria-label={threads} data-desk-files-threads={row.count}>{row.count}</span>
                  </Hint>
                )}
              </RowButton>
              {open ? tree : null}
            </div>
          );
        })}
        {projects.length > 0 ? (
          <RowButton className={cn(ROW, "shrink-0 text-caption text-muted-foreground")} onClick={onAdd} data-desk-files-add="true">
            <PlusIcon aria-hidden="true" className={cn(MARK, "shrink-0")} />
            {t("desk.glance.startFolder.add")}
          </RowButton>
        ) : null}
        {looks.length > 0 ? (
          <div className="flex max-h-1/3 shrink-0 flex-col pt-md" data-desk-files-made={looks.length}>
            <p className="shrink-0 px-sm pb-xxs text-caption text-muted-foreground">{t("desk.opened.views")}</p>
            <div className="min-h-0 overflow-y-auto">
              {looks.map((file) => {
                const { head, tail } = nameParts(file.label);
                const from = file.thread === null ? t("desk.files.conversation") : `#${file.thread}`;
                return (
                  <RowButton key={`${file.device_id}:${file.path ?? file.url ?? file.id}`} className={ROW} title={file.path ?? file.url ?? file.label} aria-label={[file.label, from, file.seen ? null : t("desk.outputs.unseen")].filter(Boolean).join(" · ")} onClick={() => onLook(file)} data-desk-files-made-row={file.id} data-desk-files-made-from={file.thread === null ? "conversation" : "thread"} data-desk-glance-unseen={file.seen ? undefined : "true"}>
                    <MarkWithCornerDot dot={file.seen ? null : <UnseenMark />}>
                      {file.path === null ? <GlobeIcon aria-hidden="true" className={cn(MARK, "shrink-0 text-muted-foreground")} data-desk-files-made-mark="page" /> : <FileMark icon={fileIcon(file.label)} className={MARK} data-desk-files-made-mark="file" />}
                    </MarkWithCornerDot>
                    {/* The front gives way first; the end keeps its width until it alone is wider than the line, and is then
                        cut too, with its own ellipsis. */}
                    <span className={cn("flex min-w-0 flex-1", file.seen ? "text-muted-foreground" : "text-foreground")} data-desk-files-made-name={tail}>
                      {head ? <span className="min-w-0 truncate">{head}</span> : null}
                      <span className="max-w-full shrink-0 truncate">{tail}</span>
                    </span>
                    <span className="shrink-0 text-caption text-muted-foreground tabular-nums">{from}</span>
                  </RowButton>
                );
              })}
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}

/**
 * The 파일 explorer folded to its rail (operator decision 2026-12-20): the unfold where the head's fold stood, the folder
 * under it, which unfolds the column too, then `볼 것` as a thread's folded list draws it, its count and the 볼 것 dot while
 * any is not looked at, a press unfolding the column.
 */
export function FilesRail({ looks, onUnfold }: { looks: readonly RoomLook[]; onUnfold: () => void }) {
  const { t } = useInterfaceTranslation();
  const folder = (
    <Hint label={t("panes.lane.unfoldList")} side="right">
      <Button variant="ghost" size="icon-sm" className="shrink-0 text-muted-foreground" aria-label={t("desk.room.files")} onClick={onUnfold} data-desk-files-rail-folder="true"><FolderIcon /></Button>
    </Hint>
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-desk-files-rail="true">
      <ListHead compact name={t("desk.room.files")} label={t("desk.room.files")} files={folder} fold={<ListFoldButton folded onClick={onUnfold} />} data-desk-list-head="projects" />
      {looks.length > 0 ? (
        <nav aria-label={t("desk.opened.views")} className="flex flex-col py-sm">
          <RailViews views={{ total: looks.length, more: false, unseen: looks.some((file) => !file.seen) }} picked={false} onOpen={onUnfold} />
        </nav>
      ) : null}
    </div>
  );
}
