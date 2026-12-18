// The 파일 tab's explorer column (mission-168, Doop frames 3 and 22, P1): every project of the bot in one tree, its start
// folder first and unfolded, then what its threads made. The room decides which project is unfolded (`filesProject` in
// `deskRoom.ts`) and draws the unfolded project's tree (`ExplorerTree inline`); this draws the rows around it.

import { ChevronRightIcon, PlusIcon, SearchIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { RoomProject } from "../../deskBots";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { MadeFile } from "../../filesTab";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { commandLabel } from "../../shortcutLabels";
import { ListHead } from "./list-head";

/** A row of the column, as tall and as inset as the tree's own rows, so the projects and the files under them line up. */
const ROW = "h-(--size-pane-child-row) gap-xs rounded-none py-none pr-md pl-sm text-subhead";

/**
 * The column (frame 22, P1): `프로젝트 n` with ⌘P's search at its right; one row per project of the bot (`projects`, the
 * core's order, the start folder first) with `시작 폴더` on the start folder and `스레드 n` on the others, the unfolded
 * one's tree (`tree`) under its row; `프로젝트 추가`; then `스레드가 만든 것`, each file with the `#n` of the thread that
 * opened it. With no project, `start` (`시작 폴더 정하기`) stands in the projects' place.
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
          return (
            <div key={row.project.id} className={cn("flex flex-col", open ? "min-h-0 shrink" : "shrink-0")}>
              <RowButton className={ROW} aria-expanded={open} disabled={row.project.gone === true} onClick={() => onProject(row.project.id)} data-desk-files-project={row.project.id} data-desk-files-open={open ? "true" : undefined}>
                <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-tree-mark) shrink-0 text-muted-foreground", open && "rotate-90")} />
                <span className="min-w-0 truncate font-medium text-foreground">{row.project.label}</span>
                {row.start ? <Badge variant="outline" className="shrink-0 font-normal" data-desk-files-start="true">{t("desk.files.start")}</Badge> : null}
                <span className="ml-auto shrink-0 text-caption text-muted-foreground tabular-nums">{row.start || row.count === 0 ? null : t("desk.files.threads", { count: row.count })}</span>
              </RowButton>
              {open ? tree : null}
            </div>
          );
        })}
        {projects.length > 0 ? (
          <RowButton className={cn(ROW, "shrink-0 text-caption text-muted-foreground")} onClick={onAdd} data-desk-files-add="true">
            <PlusIcon aria-hidden="true" className="size-(--size-tree-mark) shrink-0" />
            {t("desk.glance.startFolder.add")}
          </RowButton>
        ) : null}
        {made.length > 0 ? (
          <div className="flex max-h-1/3 shrink-0 flex-col pt-md" data-desk-files-made={made.length}>
            <p className="shrink-0 px-sm pb-xxs text-caption text-muted-foreground">{t("desk.files.made")}</p>
            <div className="min-h-0 overflow-y-auto">
              {made.map((file) => (
                <RowButton key={`${file.device_id}:${file.path ?? file.url ?? file.id}`} className={ROW} title={file.path ?? file.url ?? file.label} onClick={() => onMade(file)} data-desk-files-made-row={file.id} data-desk-glance-unseen={file.seen ? undefined : "true"}>
                  <span className="min-w-0 flex-1 truncate text-foreground">{file.label}</span>
                  <span className="shrink-0 text-caption text-muted-foreground tabular-nums">#{file.thread}</span>
                </RowButton>
              ))}
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
