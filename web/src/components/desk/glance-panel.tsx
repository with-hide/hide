import { ChevronDownIcon, ChevronLeftIcon, ChevronRightIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { withParticle } from "../../i18n/particle";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";

/**
 * 개요, the first tab of a bot room's panel (mission-168, Doop frame 17, option A), parted by space: what goes on now, the
 * bot's threads in 내 차례, 읽을 것 and 작업 중 as one list under `지금 n` (`now`, none while none does); `다음 자동화`, the next
 * automation to run as its card with the way to the 자동화 tab (`automation`); `바깥에서 온 대화`, one row per place the
 * talk from outside came from (`outside`, none on a core before many bots); and the `최근 7일` row at its foot (`week`).
 * Projects and files are the 파일 tab's; the bot's sessions and missions are its threads'.
 */
export function GlancePanel({ now = null, automation, outside = null, week, top = 0 }: {
  now?: ReactNode;
  automation: ReactNode;
  outside?: ReactNode;
  /** The `최근 7일` row (`BotWeekLine`). */
  week: ReactNode;
  /** Moves with each press that asks for 개요's top. */
  top?: number;
}) {
  const { t } = useInterfaceTranslation();
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [top]);
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("desk.glance.title")} data-desk-glance="true">
      <div ref={scroller} className="flex min-h-0 flex-1 flex-col gap-xl overflow-y-auto p-lg" data-desk-glance-scroll="true">
        {now}
        {automation}
        {outside}
      </div>
      {/* The week's row lights past its words, which stand on the parts' names. */}
      {week ? <div className="shrink-0 px-lg pb-lg" data-desk-glance-foot="true">{week}</div> : null}
    </section>
  );
}

/** A part's way on at its head's right (`자동화 3 ›`, `모두 5 ›`): words in the body's ink and a chevron. */
export function GlanceMore({ label, onOpen, ...data }: { label: string; onOpen: () => void } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <Button variant="text" size="inline" className="shrink-0 gap-xxs text-caption font-medium text-foreground" onClick={onOpen} {...data}>
      {label}
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) text-muted-foreground" />
    </Button>
  );
}

/** A line of 개요 that opens a page of it: its name, how many it holds (none said for none), and the way on. */
export function GlanceLine({ label, count, note = null, onOpen, ...data }: { label: string; count: number | null; /** What it has to say besides (`새 답`). */ note?: string | null; onOpen: () => void } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <RowButton className={cn(GLANCE_ROW, "h-(--size-control) gap-sm py-none text-caption")} onClick={onOpen} {...data}>
      <span className="truncate text-subtle-foreground">{label}</span>
      <span className="min-w-0 flex-1 tabular-nums text-muted-foreground" data-desk-glance-line-count={count ?? undefined}>{count}{note ? <span className="text-subtle-foreground" data-desk-glance-line-note="true">{count === null ? null : " · "}{note}</span> : null}</span>
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
    </RowButton>
  );
}

/** A group of threads under its name, quiet over its rows, with how many it holds or what stands in that place (`end`). */
export function GlanceGroup({ name, count = null, end = null, label, children, ...data }: { name: ReactNode; count?: number | string | null; end?: ReactNode; label: string; children?: ReactNode } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <section className="flex min-w-0 flex-col" aria-label={label} {...data}>
      <h3 className="flex min-w-0 items-center gap-sm pb-xs text-caption text-muted-foreground">
        <span className="min-w-0 flex-1 truncate">{name}</span>
        {end ?? (count === null ? null : <span className="shrink-0 tabular-nums" data-desk-glance-group-count={count}>{count}</span>)}
      </h3>
      {children}
    </section>
  );
}

/**
 * A page in a tab of the panel: `‹ <back> › <title>` where it stands in another's place (`onBack`), none where the tab's
 * own list stands, then what it lists, scrolled on its own.
 */
export function GlancePageFrame({ title, onBack = null, back, head = null, scrollRef, onScroll, children, ...data }: { title: string; onBack?: (() => void) | null; /** What its `‹` goes back to, 개요 unless said. */ back?: string; /** What stays over the list as it scrolls. */ head?: ReactNode; scrollRef?: Ref<HTMLDivElement>; onScroll?: () => void; children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={title} {...data}>
      {onBack ? <GlanceCrumb title={title} back={back} onBack={onBack} /> : null}
      {head}
      <div ref={scrollRef} onScroll={onScroll} className="flex min-h-0 flex-1 flex-col gap-xl overflow-y-auto p-lg" data-desk-glance-page-scroll="true">{children}</div>
    </section>
  );
}

/**
 * A part's name (operator 2026-12-06, Doop `YGr_N3Z_iL` A): its kind's icon once, here and on none of its rows, then the
 * name in the body's ink; `end` stands at its right (`＋ 새 자동화`, `＋ 연결하기`).
 */
export function PartHead({ icon, label, end = null }: { icon: ReactNode; label: ReactNode; end?: ReactNode }) {
  return (
    <h3 className="flex min-w-0 items-center gap-sm pb-xs text-subhead font-semibold text-foreground" data-desk-glance-head="true">
      <GlanceSlot className="text-muted-foreground [&_svg]:size-(--size-icon)">{icon}</GlanceSlot>
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {end}
    </h3>
  );
}

/**
 * The column a part's name holds its icon in: a row under it leaves it empty or puts its own state there (a mission's
 * dot, a file's kind), so the row's words stand on the name's.
 */
export function GlanceSlot({ className, children = null }: { className?: string; children?: ReactNode }) {
  return <span className={cn("flex w-(--size-icon) shrink-0 items-center justify-center", className)} data-desk-glance-slot={children ? "true" : undefined}>{children}</span>;
}

/** What a part says while it lists nothing (`정해진 시간마다 이 봇에게 일을 맡겨요`): one quiet line, its words on the name's. */
export function GlanceEmpty({ children, ...data }: { children: ReactNode } & Record<`data-${string}`, string>) {
  return (
    <p className="flex min-w-0 items-start gap-sm text-body text-muted-foreground" {...data}>
      <GlanceSlot />
      <span className="min-w-0">{children}</span>
    </p>
  );
}

/** A row of 개요: it lights a little past the part's name on both sides, its slot under the name's icon. */
export const GLANCE_ROW = "-mx-sm w-auto gap-sm px-sm";

/** Where the count stands in a phrase, never a character of the words. */
const COUNT_AT = "\uE000";

/**
 * `미션 2` with its count dim: the phrase is said once with a mark in the count's place, so each language keeps its own
 * order and words, and the count is drawn there.
 */
export function CountedName({ phrase, count }: { phrase: (options: { count: number; replace: { count: string } }) => string; count: number }) {
  const [before, after = ""] = phrase({ count, replace: { count: COUNT_AT } }).split(COUNT_AT);
  return (
    <>
      {before}
      <span className="font-normal tabular-nums text-muted-foreground" data-desk-glance-count={count}>{count}</span>
      {after}
    </>
  );
}

/** A part's rows still under way, then the ended ones behind `› 끝남 n`, which a press opens in place. */
export function Folded<Row>({ rows, ended, more, data, children }: { rows: readonly Row[]; ended: (row: Row) => boolean; more: (count: number) => string; data: string; children: (row: Row) => ReactNode }) {
  const [open, setOpen] = useState(false);
  const going = rows.filter((row) => !ended(row));
  const done = rows.filter(ended);
  return (
    <>
      {going.map(children)}
      {done.length > 0 ? <MoreLine label={more(done.length)} open={open} onToggle={() => setOpen(!open)} data={data} /> : null}
      {open ? done.map(children) : null}
    </>
  );
}

/** `› 끝남 n` or `› n개 더`: what a part folds, opened and closed in place. */
export function MoreLine({ label, open, onToggle, data }: { label: string; open: boolean; onToggle: () => void; data: string }) {
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <RowButton className={cn(GLANCE_ROW, "py-xxs text-caption text-muted-foreground")} aria-expanded={open} data-desk-glance-more={data} onClick={onToggle}>
      <GlanceSlot><Chevron aria-hidden="true" className="size-(--size-icon-sm)" /></GlanceSlot>
      {label}
    </RowButton>
  );
}

/**
 * The way back over what stands in another's place in the panel: `‹ <back> › <title>` (a page of 개요, an automation's
 * detail, the bot settings, the talk from outside in 스레드). Escape does not go back.
 */
export function GlanceCrumb({ title, lead = null, back, onBack }: { title: string; lead?: ReactNode; /** What `‹` goes back to, 개요 unless said. */ back?: string; onBack: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  return (
    <nav aria-label={backWords(back, t, i18n.language)} className="flex h-(--size-tab-strip) shrink-0 items-center gap-xxs border-b border-border px-xs text-caption text-muted-foreground" data-desk-glance-crumb="true">
      <GlanceBack label={back} onBack={onBack} />
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      {lead}
      <span className="min-w-0 flex-1 truncate font-semibold text-foreground" aria-current="page">{title}</span>
    </nav>
  );
}

/** `개요로 돌아가기`: the way back named, the Korean particle following the name's last sound. */
function backWords(back: string | undefined, t: ReturnType<typeof useInterfaceTranslation>["t"], language: string): string {
  return t("desk.glance.backTo", { name: withParticle(back ?? t("desk.glance.title"), "toward", language) });
}

/** `‹ <back>`, the way back to what stood before (`GlanceCrumb`), 개요 unless said. */
export function GlanceBack({ label, onBack }: { label?: string; onBack: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const words = label ?? t("desk.glance.title");
  return (
    <Hint label={backWords(label, t, i18n.language)}>
      <Button variant="ghost" size="sm" className="h-(--size-control-compact) gap-xxs px-xs text-caption font-normal text-subtle-foreground" data-desk-glance-back="true" onClick={onBack}>
        <ChevronLeftIcon aria-hidden="true" />
        {words}
      </Button>
    </Hint>
  );
}
