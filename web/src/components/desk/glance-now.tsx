import { ChevronRightIcon, ListIcon } from "lucide-react";
import { Fragment } from "react";
import type { DeskJob } from "../../desk";
import type { NowLine, NowPart, NowSection } from "../../deskNow";
import { previewText } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { agentGroupTitle } from "../../navigation";
import { deskAskLine } from "../../ownAsks";
import { Elapsed } from "../elapsed";
import { BadgeMarks } from "../status-badge";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { GLANCE_ROW, GlanceCrumb, GlanceEmpty, GlanceSlot } from "./glance-panel";
import { ThreadMark } from "./thread-mark";

/** The counts in words, for a control's name: `내 차례 2, 읽을 것 1, 작업 중 3`. */
function useNowWords(parts: readonly NowPart[]): string {
  const { t } = useInterfaceTranslation();
  return parts.map((part) => t("desk.now.count", { group: agentGroupTitle(part.group, t), count: part.count })).join(", ");
}

/**
 * The room head's counts (operator decision 2026-12-10, thread #85, Doop ⑤ 1): one pill, each group that holds a
 * thread as its dot and number in the sidebar's order, 내 차례, 읽을 것, 작업 중; a press stands `개요 › 지금` at the
 * right. Nothing is drawn while every count is 0. `phone`: the one door to the bot's threads there, so it always stands, at rest
 * as a list mark with no number, and its press reaches a finger's height.
 */
export function NowButton({ parts, size = "desktop", onOpen }: { parts: readonly NowPart[]; size?: "desktop" | "phone"; /** None in a picture of the room, which nothing presses. */ onOpen?: () => void }) {
  const { t } = useInterfaceTranslation();
  const words = useNowWords(parts);
  const marks = <BadgeMarks parts={parts.map((part) => ({ state: part.mark as "turn" | "done" | "going", mark: part.mark, count: part.count }))} />;
  if (size === "phone") {
    return (
      <Button variant="ghost" className="h-auto min-h-(--size-touch-target) px-none py-none hover:bg-transparent" aria-label={[words, t("mobile.bots.threads")].filter(Boolean).join(", ")} data-desk-head-now={parts.map((part) => `${part.group}:${part.count}`).join(" ")} onClick={onOpen}>
        <span className="flex h-(--size-control-lg) items-center gap-sm rounded-full border border-border px-md font-mono text-body font-normal tabular-nums text-subtle-foreground">
          {parts.length > 0 ? marks : <ListIcon aria-hidden="true" className="size-(--size-icon)" />}
        </span>
      </Button>
    );
  }
  if (parts.length === 0) return null;
  return (
    <Hint label={`${words} · ${t("desk.now.open")}`}>
      <Button variant="outline" size="sm" aria-label={`${words}, ${t("desk.now.open")}`} className="h-(--size-control-compact) gap-sm rounded-full px-sm font-mono text-caption font-normal tabular-nums text-subtle-foreground" data-desk-head-now={parts.map((part) => `${part.group}:${part.count}`).join(" ")} onClick={onOpen}>
        {marks}
      </Button>
    </Hint>
  );
}

/**
 * 개요's first line (Doop ⑤ 2): `● 내 차례 2 · ● 읽을 것 1 · ● 작업 중 3 ›`, the groups that hold a thread, the line one
 * press that stands `개요 › 지금` in 개요's place; none while every count is 0.
 */
export function GlanceNowLine({ parts, onOpen }: { parts: readonly NowPart[]; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const words = useNowWords(parts);
  if (parts.length === 0) return null;
  return (
    <RowButton className="gap-sm rounded-sm bg-secondary px-sm py-xs text-body hover:bg-secondary hover:fill-hovered" aria-label={`${words}, ${t("desk.now.open")}`} data-desk-glance-now={parts.map((part) => `${part.group}:${part.count}`).join(" ")} onClick={onOpen}>
      <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-sm gap-y-xxs">
        {parts.map((part, at) => (
          <Fragment key={part.group}>
            {at > 0 ? <span aria-hidden="true" className="text-muted-foreground">·</span> : null}
            <span className="mark-with-count inline-flex items-center gap-xs text-subtle-foreground" data-desk-glance-now-part={part.group}>
              <StatusMark mark={part.mark} />
              {agentGroupTitle(part.group, t)}
              <span className="tabular-nums">{part.count}</span>
            </span>
          </Fragment>
        ))}
      </span>
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
    </RowButton>
  );
}

/**
 * `개요 › 지금` (operator decision 2026-12-10, thread #85, Doop ⑤ 들어간 뒤): under `‹ 개요 › 지금`, which goes back, the
 * bot's threads in 내 차례, then 읽을 것, then 작업 중, a group with none left out; each group's name and the core's count,
 * then its threads newest first: the thread's dot, its title, Hide AI's line about it (the 내 차례 line's question, else
 * the last reply's one line) and at the right its number, or for one at work how long since it last moved. A press
 * opens the thread at the right.
 */
export function GlanceNow({ sections, jobs, onOpen, onBack }: {
  sections: readonly NowSection[];
  /** Desk's cards, which a reply that is a session's card names. */
  jobs: Readonly<Record<string, DeskJob>>;
  onOpen: (line: NowLine, section: NowSection) => void;
  onBack: () => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("desk.now.title")} data-desk-now="true">
      <GlanceCrumb title={t("desk.now.title")} onBack={onBack} />
      <div className="flex min-h-0 flex-1 flex-col gap-xl overflow-y-auto p-lg">
        {sections.length === 0 ? <GlanceEmpty data-desk-now-empty="true">{t("desk.now.empty")}</GlanceEmpty> : null}
        {sections.map((section) => (
          <section key={section.group} className="flex min-w-0 flex-col" aria-label={t("desk.now.count", { group: agentGroupTitle(section.group, t), count: section.count })} data-desk-now-group={section.group}>
            <h3 className="flex min-w-0 items-center gap-sm pb-xs text-caption text-muted-foreground">
              <span className="min-w-0 flex-1 truncate">{agentGroupTitle(section.group, t)}</span>
              <span className="tabular-nums" data-desk-now-count={section.count}>{section.count}</span>
            </h3>
            {section.lines.map((line) => <NowRow key={line.thread} line={line} section={section} jobs={jobs} onOpen={() => onOpen(line, section)} />)}
          </section>
        ))}
      </div>
    </section>
  );
}

/** One thread of `지금`. */
function NowRow({ line, section, jobs, onOpen }: { line: NowLine; section: NowSection; jobs: Readonly<Record<string, DeskJob>>; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const { thread, ask, row } = line;
  const title = ask?.title ?? row?.title ?? `#${thread}`;
  const words = ask ? deskAskLine(ask, t) : row ? (previewText(row, jobs, t)?.text ?? null) : null;
  const working = section.group === "working";
  return (
    <RowButton className={cn(GLANCE_ROW, "items-start py-xs")} aria-label={[title, words].filter(Boolean).join(", ")} data-desk-now-line={thread} onClick={onOpen}>
      <GlanceSlot className="h-lh text-body">{row && !ask ? <ThreadMark row={row} /> : <StatusMark mark={section.mark} />}</GlanceSlot>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-body font-medium text-foreground">{title}</span>
        {words ? <span className="truncate text-caption text-muted-foreground" data-desk-now-words="true">{words}</span> : null}
      </span>
      {working && row ? (
        <Elapsed since={row.last_at_unix_ms} className="shrink-0 text-caption tabular-nums text-muted-foreground" data-desk-now-elapsed="true" />
      ) : (
        <span className="shrink-0 text-caption tabular-nums text-muted-foreground" data-desk-now-number={thread}>#{thread}</span>
      )}
    </RowButton>
  );
}
