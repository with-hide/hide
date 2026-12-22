// A bot room's right panel (mission-168, Doop `RoomPanelTabs`, frames 1, 17, 8, 20): named tabs at its head, 개요 · 스레드
// n · 파일 · 자동화, then `⤢`, which widens it over the conversation, and `▯`, which folds it away (`✕` in a room too narrow
// for both, where it stands over the conversation); under them the tab in front. Which tab is in front and what each
// holds is the room's (`deskRoom.ts`, `tabFor`); this draws them.

import { FolderIcon, ListIcon, Maximize2Icon, Minimize2Icon, PanelRightIcon, XIcon } from "lucide-react";
import { useEffect, useRef, type ReactNode } from "react";
import { PANEL_TABS, type PanelTab } from "../../deskRoom";
import { useInterfaceTranslation } from "../../i18n/client";
import type { MessageKey } from "../../i18n/catalogs";
import { Button } from "../ui/button";
import { AutomationIcon } from "../automation-mark";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { MarkWithCornerDot } from "../bot-mark";
import { UnseenMark } from "./desk-job-card";
import { Hint } from "../ui/tooltip";

/** Each tab's name, also what a page over the panel goes back to (`‹ 자동화 › 봇 설정`). */
export const PANEL_TAB_WORDS: Readonly<Record<PanelTab, MessageKey>> = {
  overview: "desk.roomPanel.tab.overview",
  threads: "desk.roomPanel.tab.threads",
  files: "desk.roomPanel.tab.files",
  automations: "desk.roomPanel.tab.automations",
};

/** Each tab's mark; 개요 has none (Doop `RoomPanelTabs`). */
const TAB_MARKS: Readonly<Record<PanelTab, ReactNode>> = {
  overview: null,
  threads: <ListIcon aria-hidden="true" />,
  files: <FolderIcon aria-hidden="true" />,
  automations: <AutomationIcon aria-hidden="true" />,
};

/**
 * The panel: its head of tabs and tools over the tab in front (`children`). `threads` is how many threads 스레드 lists, said
 * after its name, none before a core counts them. `filesUnseen`: the bot's conversation opened something not looked at
 * yet, which puts the 볼 것 dot on 파일's mark while another tab stands (operator decision 2026-12-20). `narrow`: the
 * panel stands over the conversation, so `✕` puts it away and there is nothing to widen over.
 */
export function RoomPanel({ tab, threads, filesUnseen = false, wide, narrow, onTab, onWide, onFold, children }: {
  tab: PanelTab;
  threads: number | null;
  filesUnseen?: boolean;
  wide: boolean;
  narrow: boolean;
  onTab: (tab: PanelTab) => void;
  onWide: () => void;
  onFold: () => void;
  children: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const widen = t(wide ? "desk.roomPanel.narrow" : "desk.roomPanel.widen");
  const fold = t(narrow ? "desk.roomPanel.close" : "desk.roomPanel.fold");
  // A panel at its least width can hold fewer than four tabs in some languages: the list scrolls sideways rather than
  // cutting one off (mission-168 review), and the tab that comes in front, pressed or opened, is scrolled to.
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-room-panel-tab="${tab}"]`)?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [tab]);
  // A tab comes in front by a press, Enter or Space, never by focus alone: a thread's left folding hands the keyboard
  // back to what held it when the left opened, often a tab here, which must not come in front again (scenario S13).
  return (
    <Tabs value={tab} onValueChange={(value) => onTab(value as PanelTab)} activationMode="manual" className="flex min-h-0 min-w-0 flex-1 flex-col gap-none" data-room-panel={tab}>
      <div className="flex shrink-0 items-center gap-xs border-b border-border py-sm pr-sm pl-md" data-room-panel-head="true">
        <TabsList ref={list} variant="chip" aria-label={t("desk.room.side")} className="min-w-0 flex-1 overflow-x-auto" data-room-panel-tabs="true">
          {PANEL_TABS.map((one) => (
            <TabsTrigger
              key={one}
              value={one}
              data-room-panel-tab={one}
              // The tabs part says nothing for a press on the tab in front, which goes back to its first view (`pressTab`).
              // Read as the press starts, as the part does: by the click a tab just brought in front would read as in front.
              onMouseDown={(event) => { if (one === tab && event.button === 0 && !event.ctrlKey) onTab(one); }}
              onKeyDown={(event) => { if (one === tab && !event.repeat && (event.key === "Enter" || event.key === " ")) onTab(one); }}
            >
              {one === "files" && filesUnseen && tab !== "files" ? <MarkWithCornerDot dot={<UnseenMark />}>{TAB_MARKS[one]}</MarkWithCornerDot> : TAB_MARKS[one]}
              {t(PANEL_TAB_WORDS[one])}
              {one === "threads" && threads !== null ? <span className="tabular-nums text-muted-foreground" data-room-panel-count={threads}>{threads}</span> : null}
            </TabsTrigger>
          ))}
        </TabsList>
        {narrow ? null : (
          <Hint label={widen}>
            <Button variant="ghost" size="icon" className="shrink-0 text-muted-foreground" aria-label={widen} aria-pressed={wide} data-room-panel-wide={wide ? "on" : "off"} onClick={onWide}>{wide ? <Minimize2Icon /> : <Maximize2Icon />}</Button>
          </Hint>
        )}
        <Hint label={fold}>
          <Button variant="ghost" size="icon" className="shrink-0 text-muted-foreground" aria-label={fold} data-room-panel-fold={narrow ? "close" : "fold"} onClick={onFold}>{narrow ? <XIcon /> : <PanelRightIcon />}</Button>
        </Hint>
      </div>
      <TabsContent value={tab} className="flex min-h-0 min-w-0 flex-col">{children}</TabsContent>
    </Tabs>
  );
}
