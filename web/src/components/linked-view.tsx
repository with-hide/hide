import { CheckIcon, FileDiffIcon, GlobeIcon } from "lucide-react";
import { useState } from "react";
import { fileIcon } from "../fileIcons";
import { useInterfaceTranslation } from "../i18n/client";
import { STRIP_PICTURES, viewPictures, type PicturedView } from "../linkedViewPictures";
import { cn } from "../lib/utils";
import { markStillFailed, useStillDrawable, useStillPicture } from "../pageStills";
import type { LinkedView, LookAt } from "../snapshot";
import { FileMark } from "./file-mark";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { RowButton } from "./ui/row-button";

/**
 * One View a mission links, as the decision card's `볼 자료` and a done node's
 * `결과` list it: its kind's mark, its name, the turn mark while the operator has
 * not looked at it, a check once they have, `닫힘` once it closed, who linked
 * it where that tells rows apart, and the press's word. Pressing an open one
 * brings it forward; pressing a closed one opens it again from what its link
 * kept (`actions.openLinkedView`).
 */
export function LinkedViewRow({ view, onOpen, by = true, data }: { view: LinkedView; onOpen: (view: LinkedView) => void; by?: boolean; data?: Record<`data-${string}`, string> }) {
  const { t } = useInterfaceTranslation();
  return (
    <RowButton className="gap-xs px-xxs py-xxs text-body" title={view.label} onClick={() => onOpen(view)} data-linked-view-state={view.closed ? "closed" : view.unseen ? "unseen" : "seen"} {...data}>
      <ViewMark view={view} />
      <span className={cn("min-w-0 flex-1 truncate", view.closed && "text-muted-foreground")}>{view.label}</span>
      {view.closed ? (
        <span className="shrink-0 text-caption text-muted-foreground">{t("mission.banner.closed")}</span>
      ) : view.unseen ? (
        <StatusMark mark="look" label={t("agents.mark.look")} />
      ) : (
        <CheckIcon role="img" aria-label={t("mission.banner.seen")} className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
      )}
      {by ? <span className="shrink-0 text-caption text-muted-foreground">{t(`mission.banner.by.${view.by}`)}</span> : null}
      <span className="ml-xs shrink-0 text-caption font-semibold text-subtle-foreground">{t(view.closed ? "mission.banner.reopen" : "mission.banner.open")}</span>
    </RowButton>
  );
}

/**
 * A done node's `문서` (mission-136, Doop page `미션 노드 결과물 미리보기
 * (12-06)`, frames ① and ②): the newest page whose kept picture can be read
 * large at the column's width with its row under it, the pictured pages
 * before it as a strip of small pictures, newest first, `N차` before a name
 * when names repeat and `외 N` past `STRIP_PICTURES`, which shows the rest in
 * place; every other View keeps its row. A picture opens its View as its row
 * does, and a node with no picture draws its rows alone, as before.
 */
export function LinkedViewDocuments({ views, onOpen, data }: { views: readonly LinkedView[]; onOpen: (view: LinkedView) => void; data: (view: LinkedView) => Record<`data-${string}`, string> }) {
  const { t } = useInterfaceTranslation();
  const [all, setAll] = useState(false);
  const { latest, earlier, rows } = viewPictures(views, useStillDrawable());
  const strip = all ? earlier : earlier.slice(0, STRIP_PICTURES);
  const more = earlier.length - strip.length;
  return (
    <div className="flex min-w-0 flex-col" data-linked-view-documents={views.length}>
      {latest ? (
        <>
          {/* The row under it is the keyboard's way to the same press, so the picture takes no focus of its own. */}
          <RowButton className={cn(PICTURE_PRESS, "mb-xxs")} tabIndex={-1} aria-hidden="true" title={latest.view.label} onClick={() => onOpen(latest.view)} data-linked-view-latest={latest.view.display_id}>
            <LinkedViewPicture picture={latest} />
          </RowButton>
          <LinkedViewRow view={latest.view} by={false} onOpen={onOpen} data={data(latest.view)} />
        </>
      ) : null}
      {strip.length > 0 ? (
        <ul className="mt-xs grid min-w-0 grid-cols-3 gap-xs" data-linked-view-strip={strip.length}>
          {strip.map((picture) => (
            <li key={viewKey(picture.view)} className="min-w-0">
              <StripPicture picture={picture} onOpen={onOpen} data={data(picture.view)} />
            </li>
          ))}
          {more > 0 ? (
            <li className="min-w-0">
              <RowButton className="aspect-video justify-center rounded-sm border border-dashed border-border p-0 text-caption text-subtle-foreground" onClick={() => setAll(true)} data-linked-view-more={more}>
                {t("mission.panel.more", { count: more })}
              </RowButton>
            </li>
          ) : null}
        </ul>
      ) : null}
      {rows.length > 0 ? (
        <ul className={cn("flex min-w-0 flex-col", latest && "mt-xs")} data-linked-view-rows={rows.length}>
          {rows.map((view) => (
            <li key={viewKey(view)} className="min-w-0">
              <LinkedViewRow view={view} by={false} onOpen={onOpen} data={data(view)} />
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

/** A picture's press: no padding or fill of its own, its frame's edge lighting on hover as the record's pictures do. */
const PICTURE_PRESS = "group block p-0 hover:bg-transparent";

/** An earlier page in the strip: its small picture, then `N차 · <name>` under it, the turn mark while unlooked at and `닫힘` once closed. */
function StripPicture({ picture, onOpen, data }: { picture: PicturedView; onOpen: (view: LinkedView) => void; data: Record<`data-${string}`, string> }) {
  const { t } = useInterfaceTranslation();
  const { view } = picture;
  return (
    <RowButton className={cn(PICTURE_PRESS, "flex flex-col items-stretch gap-xxs")} title={view.label} aria-label={view.label} onClick={() => onOpen(view)} data-linked-view-state={view.closed ? "closed" : view.unseen ? "unseen" : "seen"} {...data}>
      <LinkedViewPicture picture={picture} />
      <span className="flex min-w-0 items-center gap-xxs text-micro text-muted-foreground">
        {view.unseen && !view.closed ? <StatusMark mark="look" label={t("agents.mark.look")} /> : null}
        <span className="min-w-0 flex-1 truncate">
          {picture.attempt !== null ? <><span className="font-semibold text-subtle-foreground" data-linked-view-attempt={picture.attempt}>{t("mission.panel.attempt", { count: picture.attempt })}</span>{" · "}</> : null}
          {view.label}
        </span>
        {view.closed ? <span className="shrink-0">{t("mission.banner.closed")}</span> : null}
      </span>
    </RowButton>
  );
}

/**
 * A View's kept picture in a 16:9 frame at its column's width, the top of the
 * page shown when its shape differs, the frame empty while the picture is
 * read and dimmed once the View closed. A picture that cannot be read or
 * drawn marks its name failed, which turns its View back into its name row
 * wherever it is drawn.
 */
export function LinkedViewPicture({ picture }: { picture: Pick<PicturedView, "view" | "still"> }) {
  const { view, still } = picture;
  const src = useStillPicture(still);
  return (
    <span className="relative flex aspect-video w-full min-w-0 overflow-hidden rounded-sm border border-border bg-muted group-hover:border-ring" data-linked-view-picture={still} data-linked-view-picture-read={src ? "true" : "false"}>
      {src ? <img src={src} alt="" aria-hidden="true" draggable={false} onError={() => markStillFailed(still)} className={cn("size-full select-none object-cover object-top", view.closed && "opacity-(--opacity-dimmed)")} /> : null}
    </span>
  );
}

function viewKey(view: LinkedView): string {
  return `${view.device_id}:${view.checkout_path}:${view.display_id}`;
}

/** A View's kind as its tab draws it: a page's globe, a diff's mark, a file's type. */
function ViewMark({ view }: { view: LinkedView }) {
  if (view.kind === "browser") return <GlobeIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />;
  if (view.kind === "diff") return <FileDiffIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />;
  return <FileMark icon={fileIcon(view.label)} className="size-(--size-icon-sm)" />;
}

/**
 * What an agent opened that the operator has not looked at, as a chip on a
 * row whose own line says something else (a question, a decision, a run's
 * result): its file mark and name, `외 N` for the others, the unseen dot. A
 * press brings it forward as the row's 볼 것 does (operator decision
 * 2026-11-21); it stops there, so the row's own press is not also taken.
 */
export function LookChip({ look, onOpen, className }: { look: LookAt; onOpen: () => void; className?: string }) {
  const { t } = useInterfaceTranslation();
  const more = look.count > 1 ? t("agents.look.more", { count: look.count - 1 }) : null;
  return (
    <Button
      type="button"
      variant="outline"
      size="inline"
      title={look.label}
      aria-label={t("agents.look.open", { label: look.label })}
      className={cn("pointer-events-auto relative min-w-0 max-w-full shrink gap-xxs rounded-xs px-xxs text-micro font-normal text-subtle-foreground", className)}
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        onOpen();
      }}
      data-look-chip={look.view_id}
    >
      <StatusMark mark="look" />
      <FileMark icon={fileIcon(look.label)} className="size-(--size-icon-sm)" />
      <span className="min-w-0 truncate">{look.label}</span>
      {more ? <span className="shrink-0 text-muted-foreground">{more}</span> : null}
    </Button>
  );
}
