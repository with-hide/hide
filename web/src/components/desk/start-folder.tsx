import { PlusIcon } from "lucide-react";
import { useInterfaceTranslation } from "../../i18n/client";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";

/** A project the menu offers: Hide's registered project on this machine, with its folder. */
export type StartFolderChoice = { id: string; label: string; path: string };

/**
 * What 개요's projects part says while the bot has no start folder (mission-134 decisions 8, 9; drawing ②, ⑤): one line
 * on what a start folder does, then `시작 폴더 정하기`, whose menu lists Hide's projects, each with its folder, and
 * `프로젝트 추가…` under a rule; a pick is the bot's start folder at once, as the bot settings save it. With no project
 * in Hide the button is `프로젝트 추가`, which opens Add a project for this bot. Nothing makes the bot take one.
 */
export function StartFolder({ projects, onPick, onAdd }: { projects: readonly StartFolderChoice[]; onPick: (project: string) => void; onAdd: () => void }) {
  const { t } = useInterfaceTranslation();
  if (projects.length === 0) {
    return (
      <div className="flex flex-col items-start gap-xs px-xs pb-xxs" data-desk-glance-start-folder="none">
        <p className="text-caption text-muted-foreground">{t("desk.glance.startFolder.bodyNone")}</p>
        <Button variant="secondary" size="sm" onClick={onAdd} data-desk-glance-start-add="true">{t("desk.glance.startFolder.add")}</Button>
      </div>
    );
  }
  return (
    <div className="flex flex-col items-start gap-xs px-xs pb-xxs" data-desk-glance-start-folder="pick">
      <p className="text-caption text-muted-foreground">{t("desk.glance.startFolder.body")}</p>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="secondary" size="sm" data-desk-glance-start-pick="true">{t("desk.glance.startFolder.pick")}</Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" aria-label={t("desk.glance.startFolder.pick")} data-desk-glance-start-menu="true">
          {projects.map((project) => (
            <DropdownMenuItem key={project.id} className="gap-sm" onSelect={() => onPick(project.id)} data-desk-glance-start-project={project.id}>
              <span className="shrink-0 text-foreground">{project.label}</span>
              <span className="min-w-0 truncate text-caption text-muted-foreground">{project.path}</span>
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuItem className="gap-sm" onSelect={onAdd} data-desk-glance-start-menu-add="true">
            <PlusIcon aria-hidden="true" />
            {t("desk.glance.startFolder.addMore")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
