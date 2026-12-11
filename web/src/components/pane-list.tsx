// The list column beside a Workspace's desk (operator decision 2026-12-11, mockup ⑤): what each pane of the desk's
// Agent tab made, by pane as `paneList` placed it, the pane the operator is on open with a thread list's groups (볼 것,
// 미션, 작업, PR) and every other folded to one line, then the tabs the operator opened. Its rows are a thread list's
// (`thread-list.tsx`) without the controls only a thread has. It decides nothing about a state: a row draws the mark
// its line carries.

import { ChevronRightIcon, GlobeIcon, TerminalSquareIcon } from "lucide-react";
import { AgentMark } from "../AgentMark";
import { fileIcon } from "../fileIcons";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { PANE_VIEW_LINES, type PaneListModel, type PaneSection } from "../paneList";
import type { SessionPull, ViewDisplaySnapshot } from "../snapshot";
import { displayName } from "../viewLayout";
import type { ViewLine as ViewLineValue } from "./desk/output-shelf";
import { GROUP_HEAD, Group, LINE, LineMark, MissionLines, PullLine, SessionLine, TabLine, TAB_MARK, ViewLine } from "./desk/thread-list";
import { RailItem } from "./desk/thread-list-rail";
import { FileMark } from "./file-mark";
import { StatusMark } from "./status-mark";
import { RowButton } from "./ui/row-button";

/** What a line of the list does when pressed. */
export type PaneListActions = {
  /** A folded pane's head or a child's row: go to that pane, as its sidebar row does; focus mode follows it. */
  onPane: (pane: string) => void;
  /** A child's row, from its parent's: as its children chip's tree opens it. */
  onChild: (parent: string, child: string, name: string) => void;
  /** A 볼 것 line's View lines, as the pane's `뷰 N` menu makes them. */
  views: (section: PaneSection) => ViewLineValue[];
  onMission: (mission: string) => void;
  onPull: (pane: string, pull: SessionPull) => void;
  /** A tab the operator opened: that tab in front. */
  onTab: (display: ViewDisplaySnapshot) => void;
};

const NO_PICK = { session: null, views: false } as const;

export function PaneList({ model, actions }: { model: PaneListModel; actions: PaneListActions }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("panes.lane.opened")} className="flex min-h-0 min-w-0 flex-1 flex-col gap-sm overflow-y-auto px-sm py-sm" data-pane-list={model.count}>
      {model.sections.map((section) => (section.open ? <OpenPane key={section.pane} section={section} actions={actions} /> : <FoldedPane key={section.pane} section={section} onOpen={actions.onPane} />))}
      {model.browser.length > 0 ? (
        <Group group="browser" label={t("desk.opened.browser")} items={model.browser}>
          {(display) => (
            <TabLine key={display.id} label={display.title || display.label} title={display.url ?? display.label} onOpen={() => actions.onTab(display)} data-pane-list-browser={display.id}>
              <GlobeIcon aria-hidden="true" className={TAB_MARK} />
            </TabLine>
          )}
        </Group>
      ) : null}
      {model.files.length > 0 ? (
        <Group group="files" label={t("desk.opened.files")} items={model.files}>
          {(display) => (
            <TabLine key={display.id} label={displayName(display, t)} title={display.path} onOpen={() => actions.onTab(display)} data-pane-list-file={display.id}>
              <FileMark icon={fileIcon(display.label)} className={TAB_MARK} />
            </TabLine>
          )}
        </Group>
      ) : null}
    </nav>
  );
}

/** A pane's own marks, as its sidebar row and its head draw them: its state's mark in the list's left column, then its agent's logo or a shell's mark. */
function PaneMarks({ section }: { section: PaneSection }) {
  return (
    <>
      <LineMark mark={section.mark} />
      {section.agent ? <span className="pointer-events-none relative flex shrink-0"><AgentMark kind={section.agent} /></span> : <TerminalSquareIcon aria-hidden="true" className={TAB_MARK} />}
    </>
  );
}

/** The pane the operator is on: its head, then what it made in a thread list's groups and order. */
function OpenPane({ section, actions }: { section: PaneSection; actions: PaneListActions }) {
  const { t } = useInterfaceTranslation();
  const lines = actions.views(section);
  const children = { onSession: (child: string) => actions.onChild(section.pane, child, section.children.find((one) => one.pane === child)?.name ?? child) };
  return (
    <section className="flex flex-col" data-pane-list-pane={section.pane} data-pane-list-open="true">
      <p className={cn(LINE, "flex min-w-0 items-center gap-xs pl-xs")}>
        <PaneMarks section={section} />
        <span className="min-w-0 flex-1 truncate font-medium text-foreground">{section.name}</span>
      </p>
      {lines.length > 0 ? (
        <Group group="views" label={t("desk.opened.views")} items={lines} first={PANE_VIEW_LINES}>
          {(line) => <ViewLine key={line.id} line={line} />}
        </Group>
      ) : null}
      {section.mission ? (
        <section className="flex flex-col" data-thread-list-group="missions">
          <p className={GROUP_HEAD}>{t("desk.opened.missions")}</p>
          <MissionLines entry={{ mission: section.mission, sessions: [] }} picked={NO_PICK} actions={{ onSession: actions.onPane, onMission: actions.onMission }} />
        </section>
      ) : null}
      {section.children.length > 0 ? (
        <section className="flex flex-col" data-thread-list-group="work">
          <p className={GROUP_HEAD}>{t("desk.opened.work")}</p>
          {section.children.map((child) => <SessionLine key={child.pane} session={child} picked={false} actions={children} />)}
        </section>
      ) : null}
      {section.pulls.length > 0 ? (
        <Group group="pulls" label={t("desk.opened.pulls")} items={section.pulls}>
          {(pull) => <PullLine key={pull.url} pull={pull} onOpen={(one) => actions.onPull(section.pane, one)} />}
        </Group>
      ) : null}
    </section>
  );
}

/** Another pane of the tab, folded to its head: its marks, its name and how many lines it holds; a press goes to it. */
function FoldedPane({ section, onOpen }: { section: PaneSection; onOpen: (pane: string) => void }) {
  return (
    <RowButton className={cn(LINE, "pl-xs")} aria-label={`${section.name} · ${section.count}`} onClick={() => onOpen(section.pane)} data-pane-list-pane={section.pane} data-pane-list-mark={section.mark ?? "none"}>
      <PaneMarks section={section} />
      <span className="min-w-0 flex-1 truncate text-foreground">{section.name}</span>
      <span className="shrink-0 font-mono tabular-nums text-muted-foreground">{section.count}</span>
      <ChevronRightIcon aria-hidden="true" className={TAB_MARK} />
    </RowButton>
  );
}

/** The list folded to its icon rail: one item per pane, its marks, the open one picked, a press going to that pane. */
export function PaneListRail({ model, onPane }: { model: PaneListModel; onPane: (pane: string) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("panes.lane.opened")} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto px-xs py-sm" data-pane-list-rail={model.count}>
      {model.sections.map((section) => (
        <RailItem key={section.pane} label={`${section.name} · ${section.count}`} picked={section.open} onClick={() => onPane(section.pane)} data-pane-list-rail-pane={section.pane}>
          <StatusMark mark={section.mark} />
          {section.agent ? <AgentMark kind={section.agent} /> : <TerminalSquareIcon aria-hidden="true" className={TAB_MARK} />}
        </RailItem>
      ))}
    </nav>
  );
}
