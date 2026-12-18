import { PlusIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { pathParts } from "../../settings/skillsMcp";
import { Button } from "../ui/button";
import { Note } from "../settings-rows";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { GlanceSlot } from "./glance-panel";

/** A project the menu offers: Hide's registered project on this machine, with its folder. */
export type StartFolderChoice = { id: string; label: string; path: string };

/**
 * What the 파일 tab says while the bot has no start folder and nothing is open there (mission-134 decisions 8, 9; drawing
 * ②, ⑤; mission-168, design.md 파일 tab with no project): one line
 * on what a start folder does, then `시작 폴더 정하기`, whose menu lists Hide's projects, each with its folder, and
 * `프로젝트 추가…` under a rule; a pick is the bot's start folder at once, as the bot settings save it. With no project
 * in Hide the button is `프로젝트 추가`, which opens Add a project for this bot. Nothing makes the bot take one. A save
 * the core refused is said under the button, as the bot settings say it. Its line and button stand on the part's name,
 * as every part's quiet line does (operator 2026-12-06).
 */
export function StartFolder({ projects, error, onPick, onAdd }: { projects: readonly StartFolderChoice[]; error: string | null; onPick: (project: string) => void; onAdd: () => void }) {
  const { t } = useInterfaceTranslation();
  const refused = error ? <Note tone="error" data-desk-glance-start-error="true">{error}</Note> : null;
  if (projects.length === 0) {
    return (
      <OnName data="none">
        <p className="text-body text-muted-foreground">{t("desk.glance.startFolder.bodyNone")}</p>
        <Button variant="outline" size="sm" onClick={onAdd} data-desk-glance-start-add="true">{t("desk.glance.startFolder.add")}</Button>
        {refused}
      </OnName>
    );
  }
  return (
    <OnName data="pick">
      <p className="text-body text-muted-foreground">{t("desk.glance.startFolder.body")}</p>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="outline" size="sm" data-desk-glance-start-pick="true">{t("desk.glance.startFolder.pick")}</Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="max-w-(--size-picker-popover)" aria-label={t("desk.glance.startFolder.pick")} data-desk-glance-start-menu="true">
          {projects.map((project) => (
            <DropdownMenuItem key={project.id} className="min-w-0 gap-sm" title={project.path} onSelect={() => onPick(project.id)} data-desk-glance-start-project={project.id}>
              <span className="shrink-0 text-foreground">{project.label}</span>
              <FolderPath path={project.path} />
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuItem className="gap-sm" onSelect={onAdd} data-desk-glance-start-menu-add="true">
            <PlusIcon aria-hidden="true" />
            {t("desk.glance.startFolder.addMore")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {refused}
    </OnName>
  );
}

/** The line and button past the icon's column, on the part's name. */
function OnName({ data, children }: { data: "none" | "pick"; children: ReactNode }) {
  return (
    <div className="flex min-w-0 gap-sm" data-desk-glance-start-folder={data}>
      <GlanceSlot />
      <div className="flex min-w-0 flex-col items-start gap-xs">{children}</div>
    </div>
  );
}

/** A folder in one line: the front cut first, so its own name stays (as Settings › Skills spells a path). */
function FolderPath({ path }: { path: string }) {
  const { head, tail } = pathParts(path);
  return (
    <span className="ml-auto flex min-w-0 text-caption text-muted-foreground">
      {head ? <span className="min-w-0 truncate">{head}</span> : null}
      <span className="shrink-0 whitespace-nowrap">{tail}</span>
    </span>
  );
}
