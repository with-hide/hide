// A Hide Bot thread's list folded to its icon rail (operator decision 2026-12-10, thread80 mockup ③): what the list's
// 볼 것, mission and session lines draw at their left, cut to the left column's dot and the line's own mark, their words
// in a hint. It decides nothing about a state: an item draws the mark its line carries, the 볼 것 dot while a View is
// not looked at and the dot of a session whose turn came among them.

import type { ReactNode } from "react";
import { AgentMark } from "../../AgentMark";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { missionCounts, missionNumber } from "../../missions";
import { pickKey, type ListMission, type ListSession, type ThreadListModel } from "../../threadList";
import { FilesIcon } from "lucide-react";
import { KindIcon } from "../kind-mark";
import { StatusMark } from "../status-mark";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { PICKED, type ListActions, type ListPicked, type ListViews } from "./thread-list";

/**
 * The rail: 볼 것 as one item with one 볼 것 dot while any View is not looked at, then each mission as the mission mark
 * and its sessions, then 작업's sessions, each session its state's mark and its agent's mark
 * as its row draws them, dimmed once ended; a press opens what the line opens and the session or the mission map the
 * left shows reads as picked. PR, 브라우저 and 파일 have no item: they wait for the column to unfold.
 */
export function ThreadListRail({ model, views, picked, actions, onUnfold, label }: { model: ThreadListModel; views: ListViews | null; picked: ListPicked; actions: Pick<ListActions, "onMission" | "onSession">; /** 볼 것's item where the list has no page of them all: the column unfolds. */ onUnfold?: () => void; /** Its name for a reader, a thread's by default. */ label?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={label ?? t("desk.opened.label")} className="flex min-h-0 min-w-0 flex-1 flex-col gap-sm overflow-y-auto px-xs py-sm" data-thread-list-rail={model.count}>
      {views && (views.onAll ?? onUnfold) ? (
        <section className="flex flex-col" data-thread-list-group="views">
          <RailViews views={views} picked={picked.views} onOpen={(views.onAll ?? onUnfold)!} />
        </section>
      ) : null}
      {model.missions.length > 0 ? (
        <section className="flex flex-col" data-thread-list-group="missions">
          {model.missions.map((one) => <RailMission key={one.mission.id} entry={one} picked={picked} actions={actions} />)}
        </section>
      ) : null}
      {model.work.length > 0 ? (
        <section className="flex flex-col" data-thread-list-group="work">
          {model.work.map((session) => <RailSession key={session.pane} session={session} picked={picked.session === session.pane} onOpen={actions.onSession} />)}
        </section>
      ) : null}
    </nav>
  );
}

/**
 * 볼 것 as one item (operator decision 2026-12-10): the 볼 것 dot while any View is not looked at, the mark the `뷰 N`
 * chip wears, `볼 것 N` in its hint, and a press showing them all in the content as the group's head does.
 */
function RailViews({ views, picked, onOpen }: { views: ListViews; picked: boolean; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const unseen = views.unseen;
  const label = [`${t("desk.opened.views")} ${views.more ? `${views.total}+` : views.total}`, unseen ? t("desk.outputs.unseen") : null].filter(Boolean).join(" · ");
  return (
    <RailItem label={label} picked={picked} onClick={onOpen} data-thread-list-rail-views={views.total}>
      <StatusMark mark={unseen ? "look" : null} />
      <FilesIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
    </RailItem>
  );
}

function RailMission({ entry, picked, actions }: { entry: ListMission; picked: ListPicked; actions: Pick<ListActions, "onMission" | "onSession"> }) {
  const { mission, sessions } = entry;
  const { done, total } = missionCounts(mission);
  const number = missionNumber(mission.id);
  return (
    <>
      <RailItem label={`${number ? `${number} · ` : ""}${mission.title} · ${done}/${total}`} picked={picked.line === pickKey.mission(mission.id)} onClick={() => actions.onMission(mission.id)} data-thread-list-rail-mission={mission.id}>
        <StatusMark mark={null} />
        <KindIcon kind="mission" className="size-(--size-icon)" />
      </RailItem>
      {sessions.map((session) => <RailSession key={session.pane} session={session} picked={picked.session === session.pane} onOpen={actions.onSession} />)}
    </>
  );
}

function RailSession({ session, picked, onOpen }: { session: ListSession; picked: boolean; onOpen: (pane: string) => void }) {
  return (
    <RailItem
      label={[session.name, session.words].filter(Boolean).join(" · ")}
      picked={picked}
      className={cn(session.ended && "opacity-(--opacity-dimmed)")}
      onClick={() => onOpen(session.pane)}
      data-thread-list-rail-session={session.pane}
      data-thread-list-rail-mark={session.mark ?? "none"}
    >
      <StatusMark mark={session.mark} read={session.read} />
      {session.agent ? <AgentMark kind={session.agent} /> : null}
    </RailItem>
  );
}

/** One item of the rail: its marks centred on a list line, the row's words as its name and its hint. */
function RailItem({ label, picked = false, className, onClick, children, ...data }: { label: string; picked?: boolean; className?: string; onClick: () => void; children: ReactNode } & { [mark: `data-${string}`]: string | undefined }) {
  return (
    <Hint label={label} side="right">
      <RowButton className={cn("h-(--size-sidebar-line) justify-center rounded-sm px-none py-none text-caption", picked && PICKED, className)} aria-current={picked ? "true" : undefined} onClick={onClick} {...data}>
        {children}
      </RowButton>
    </Hint>
  );
}
