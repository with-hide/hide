// The 파일 tab's explorer column (mission-168, Doop frames 3 and 22, P1): every project of the bot in one tree, its start
// folder first and unfolded, then what its threads made. The room decides which project is unfolded (`filesProject` in
// `deskRoom.ts`) and draws the unfolded project's tree (`ExplorerTree inline`); this draws the rows around it.

import { ChevronRightIcon, GlobeIcon, PlusIcon, SearchIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { RoomProject } from "../../deskBots";
import { fileIcon, folderIcon } from "../../fileIcons";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { nameParts, type MadeFile } from "../../filesTab";
import { FileMark } from "../file-mark";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { commandLabel } from "../../shortcutLabels";
import { ListHead } from "./list-head";

/** A row of the column, as tall and as inset as the tree's own rows, so the projects and the files under them line up. */
const ROW = "h-(--size-pane-child-row) gap-xs rounded-none py-none pr-md pl-sm text-subhead";

/** A mark of the column, as the tree draws its own (`ExplorerTree`). */
const MARK = "size-(--size-tree-mark)";

/**
 * The column (frame 22, P1; frame 23 section 1): `프로젝트 n` with ⌘P's search at its right; one row per project of the
 * bot (`projects`, the core's order, the start folder first), drawn as the tree's folder rows are (its folder mark, its
 * weight and size), with `시작 폴더` on the start folder, the number of its threads alone on the others (`스레드 n개` on
 * hover), and one whose folder is gone muted with `폴더 없음`; the unfolded one's tree (`tree`) under its row; `프로젝트 추가`;
 * then `스레드가 만든 것`, each with its kind's mark (a page's globe, a file's type by its name, as `ViewKindMark`
 * draws them), its name shortened in the middle so its end stays (`nameParts`), and the `#n` of the thread that opened it. With no project, `start` (`시작 폴더 정하기`) stands in the
 * projects' place.
 */
export function FilesExplorer({ projects, unfolded, tree, made, start, onProject, onAdd, onMade, onSearch }: {
  projects: readonly RoomProject[];
  unfolded: string | null;
  /** The unfolded project's tree. */
  tree: ReactNode;
  made: readonly MadeFile[];
  /** What stands in the projects' place while there is none: the start folder's pick. */
  start: ReactNode;
  onProject: (project: string) => void;
  onAdd: () => void;
  onMade: (file: MadeFile) => void;
  onSearch: () => void;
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
      <ListHead name={<span className="min-w-0 truncate font-normal text-muted-foreground">{head}</span>} label={head} files={search} data-desk-list-head="projects" />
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
        {made.length > 0 ? (
          <div className="flex max-h-1/3 shrink-0 flex-col pt-md" data-desk-files-made={made.length}>
            <p className="shrink-0 px-sm pb-xxs text-caption text-muted-foreground">{t("desk.files.made")}</p>
            <div className="min-h-0 overflow-y-auto">
              {made.map((file) => {
                const { head, tail } = nameParts(file.label);
                return (
                  <RowButton key={`${file.device_id}:${file.path ?? file.url ?? file.id}`} className={ROW} title={file.path ?? file.url ?? file.label} aria-label={`${file.label} #${file.thread}`} onClick={() => onMade(file)} data-desk-files-made-row={file.id} data-desk-glance-unseen={file.seen ? undefined : "true"}>
                    {file.path === null ? <GlobeIcon aria-hidden="true" className={cn(MARK, "shrink-0 text-muted-foreground")} data-desk-files-made-mark="page" /> : <FileMark icon={fileIcon(file.label)} className={MARK} data-desk-files-made-mark="file" />}
                    {/* The front gives way first; the end keeps its width until it alone is wider than the line, and is then
                        cut too, with its own ellipsis. */}
                    <span className="flex min-w-0 flex-1 text-foreground" data-desk-files-made-name={tail}>
                      {head ? <span className="min-w-0 truncate">{head}</span> : null}
                      <span className="max-w-full shrink-0 truncate">{tail}</span>
                    </span>
                    <span className="shrink-0 text-caption text-muted-foreground tabular-nums">#{file.thread}</span>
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
