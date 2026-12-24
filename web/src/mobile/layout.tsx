// The phone's shared layout parts (docs/DESIGN_GUIDE.md, The phone): a list
// screen's head, a list section's head, a page's one-line head, the two-line row of a list that is no session's,
// the state strip under a page's head, the line at the foot of a
// conversation that says what the agent does now, and the field a reply is
// written in. Each screen composes these; none draws its own copy.

import { ArrowUpIcon, ChevronLeftIcon, SquareIcon, TerminalIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ComponentProps, type ReactNode } from "react";
import { Elapsed, useRunningClock } from "../components/elapsed";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { Textarea } from "../components/ui/textarea";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { WorkingOwl } from "../WorkingOwl";
import { LinkDot } from "./OfflineText";

/** The column a row's second line starts in: under the title, after the lead column. */
export const ROW_INSET = "pl-[calc(var(--size-agent-mark)+var(--spacing-sm))]";

type DataProps = Record<`data-${string}`, string | number | boolean | undefined>;

/**
 * A list screen's head (Doop 01, 13, 15): the big title with its action at the right, and one line under them the head's width, so
 * what folds open there (the device line, mission-131) spans the screen. Beside the title stands `LinkDot`: `retrying` says it for more
 * than the open computer, and `ownDot` leaves it to a title that has the connection's dot in it (`HostPicker`).
 */
export function ScreenHead({ title, line, action, retrying, ownDot = false, ...data }: { title: ReactNode; line?: ReactNode; action?: ReactNode; retrying?: boolean; ownDot?: boolean } & DataProps) {
  return (
    <header className="phone-safe-top min-w-0 px-xl pb-sm" {...data}>
      <div className="flex min-w-0 items-start gap-md">
        <div className="flex min-w-0 flex-1 items-center gap-sm pt-lg">
          <h1 className={cn("min-w-0 break-keep text-headline font-semibold text-foreground", ownDot && "flex-1")}>{title}</h1>
          {ownDot ? null : <LinkDot on={retrying} />}
        </div>
        {action ? <div className="flex shrink-0 items-center pt-md">{action}</div> : null}
      </div>
      {line ? <div className="mt-xxs min-w-0 text-subhead text-muted-foreground">{line}</div> : null}
    </header>
  );
}

/**
 * A list section's head (a group of the agent list, the 에이전트 tab's bot section): its title and how many it holds, 내 차례's in
 * the warning colour. One part draws every head of a list, so none folds or reads apart from the others. `end` stands the count at
 * the row's right, over the numbers and times its rows end with. `fold` is a section the person folds and unfolds from its head,
 * where the press stays in place however long the section is.
 */
export function SectionHead({ title, count, warning = false, end = false, fold }: { title: ReactNode; /** None while how many there are is not known. */ count: number | null; warning?: boolean; end?: boolean; fold?: { open: boolean; onToggle: () => void; tag: string } }) {
  const { t } = useInterfaceTranslation();
  return (
    <h2 className={cn("flex gap-sm pb-xs text-subhead", end && "justify-between", fold && "items-center", warning ? "font-semibold text-warning" : "text-muted-foreground")}>
      <span>{title}</span>
      {count === null ? null : <span className="font-mono" data-phone-group-count={count}>{count}</span>}
      {fold ? (
        // As tall as a finger without making this head taller than the others.
        <Button variant="text" size="inline" aria-expanded={fold.open} className="-my-sm ml-auto min-h-(--size-touch-target) min-w-(--size-touch-target) justify-end text-body" data-phone-fold={fold.tag} onClick={fold.onToggle}>
          {t(fold.open ? "taskLens.fold.close" : "mobile.mission.unfold")}
        </Button>
      ) : null}
    </h2>
  );
}

/** Where a page head's second line starts: under the marks, past the back button that leads the first. */
const HEAD_INSET = "pl-[calc(var(--size-touch-target)-var(--spacing-md)-var(--spacing-sm)+var(--spacing-xs))]";

/**
 * A page's head, in the desktop pane head's order (mission-131, docs/ui-behavior/agent-panes.md): on the first line back, the marks
 * that lead the title (`lead`, an agent's status mark and logo), the title on one line cut with `…`, and an action at the right;
 * on the second, from under the marks, one line (`line`, an agent's project · branch) and then what never shrinks after it
 * (`titleEnd`, an agent's chips); what the page keeps under its head (tabs, cells, buttons) comes as `children`, a third line only
 * where a page has one. `LinkDot` stands beside the title. `back.tag` marks the back press for tests and names the list it returns to.
 */
export function PageHead({ back, lead, title, titleEnd, line, action, children, ...data }: { back: { label: string; onClick: () => void; tag: string }; lead?: ReactNode; title: ReactNode; titleEnd?: ReactNode; line?: ReactNode; action?: ReactNode; children?: ReactNode } & DataProps) {
  return (
    <header className="phone-safe-top shrink-0 border-b border-border bg-background px-lg pb-sm" {...data}>
      <div className="flex min-w-0 items-center gap-xs pt-sm">
        <Button variant="ghost" size="icon" aria-label={back.label} className="-mr-sm -ml-md size-(--size-touch-target) shrink-0 text-foreground" data-phone-back={back.tag} onClick={back.onClick}>
          <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
        {lead ? <span className="flex shrink-0 items-center gap-xs text-title" data-phone-head-lead="">{lead}</span> : null}
        <div className="flex min-w-0 flex-1 items-center gap-sm">
          <h1 className="min-w-0 truncate text-title font-semibold text-foreground" data-phone-head-title="">{title}</h1>
          <LinkDot />
        </div>
        {action ? <div className="shrink-0">{action}</div> : null}
      </div>
      {line || titleEnd ? (
        // The line gives up its width first; the chips after it never shrink, so a narrow phone cuts the project, not a chip.
        <div className={cn("flex min-w-0 items-center gap-sm", HEAD_INSET)} data-phone-head-line="">
          {line ? <div className="flex min-w-0 flex-wrap items-center gap-x-xs text-body text-muted-foreground">{line}</div> : null}
          {titleEnd ? <div className="flex shrink-0 items-center">{titleEnd}</div> : null}
        </div>
      ) : null}
      {children}
    </header>
  );
}

/**
 * A row of a phone list that is no session's (an automation, a run, a mission step; a session's row is the desktop's
 * `SessionRowBody` at `size="phone"`): the lead column (a status mark, a dot; `null` keeps the column empty, `undefined` leaves it
 * out), the head (a title with what never shrinks after it), the time at the right; under them, from the title's column, the
 * second line, what the row says now, and `foot`, the third. A line with nothing in it is not drawn. The caller makes it a press.
 */
export function TwoLineRow({ lead, head, end, line, foot }: { lead?: ReactNode; head: ReactNode; end?: ReactNode; line?: ReactNode; foot?: ReactNode }) {
  const column = lead !== undefined;
  return (
    <span className="flex w-full min-w-0 flex-col gap-xxs">
      <span className="flex w-full min-w-0 items-center gap-sm">
        {column ? <span className="flex size-(--size-agent-mark) shrink-0 items-center justify-center">{lead}</span> : null}
        <span className="flex min-w-0 flex-1 items-center gap-sm">{head}</span>
        {end ? <span className="shrink-0 font-mono text-body text-muted-foreground">{end}</span> : null}
      </span>
      {line ? <span className={cn("flex min-w-0 items-center gap-sm text-body empty:hidden", column && ROW_INSET)}>{line}</span> : null}
      {foot ? <span className={cn("flex min-w-0 items-center gap-sm text-body empty:hidden", column && ROW_INSET)} data-phone-row-foot="">{foot}</span> : null}
    </span>
  );
}

/**
 * The state of what a page is about, under its head (Doop 02, 09, 10): what leads it (`lead`, an agent's children chip), the
 * state's word in its colour (`tone`), one line of what it does now, and how long ago it changed at the right.
 */
export function StatusStrip({ lead, word, tone, line, since }: { lead?: ReactNode; word: string; tone: string; line: string | null; since: number | null | undefined }) {
  return (
    <div className="flex min-h-(--size-touch-target) shrink-0 items-center gap-sm border-b border-border bg-background px-lg text-body" data-phone-status-strip={word}>
      {lead}
      <span className={cn("shrink-0 font-medium", tone)}>{word}</span>
      <span className="min-w-0 flex-1 truncate text-foreground" data-phone-status-line="true">{line}</span>
      <Elapsed since={since} className="shrink-0 font-mono text-muted-foreground" />
    </div>
  );
}

/**
 * What the agent does now, at the foot of its conversation, after Hide's small owl looking about (`WorkingOwl`), its time
 * counted on the phone: `생각 중 · 4초` (Doop 09), or with `clock` a command's line, the terminal mark and a running clock,
 * `>_ 명령 실행 중 · 0:42` (Doop 02).
 */
export function ActivityLine({ word, since, clock = false, time }: { word: string; since: number; clock?: boolean; time?: string }) {
  return (
    <p className="flex items-center gap-xs pt-xs text-body" data-phone-activity={word}>
      <WorkingOwl />
      {clock ? <TerminalIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-status-working opacity-(--opacity-secondary)" /> : null}
      <span className="text-status-working opacity-(--opacity-secondary)">{word}</span>
      <span aria-hidden="true" className="text-muted-foreground">·</span>
      {/* `time` is the time a drawing plays (a What's new scene), in place of the clock. */}
      {time !== undefined ? <span className="text-muted-foreground tabular-nums">{time}</span> : clock ? <RunningClock since={since} /> : <Elapsed since={since} className="font-mono text-muted-foreground" />}
    </p>
  );
}

function RunningClock({ since }: { since: number }) {
  const text = useRunningClock(since);
  return text === null ? null : <span className="text-muted-foreground tabular-nums">{text}</span>;
}

/** The most lines a reply field grows to before it scrolls (Doop 06). */
const COMPOSER_LINES = 4;

/**
 * The field a reply is written in (Doop 02, 06, 11, 14): one rounded line with the round send at its end. With `lines` it takes new
 * lines (the keyboard's return key writes one; only the send sends) and grows to four lines, its corners then those of a box; past one line the words take the frame's whole width and the `+`, context share and send move to a row beneath.
 * `input` and `send` carry each screen's own name, limit and test marks. Its border stays as it is in focus, as the desktop's
 * conversation box keeps it (`DeskComposer`); `ring` lights it in focus as an `Input` does, for a field whose desktop form is one.
 * With the computer out of reach (`away`) it is off as `disabled` makes it, but not under what is being written: a field switched off
 * closes the phone's keyboard, so it goes off only once it is left, and until then only its buttons are off.
 */
export function Composer({ value, onChange, onSubmit, placeholder, disabled, away = false, sendDisabled, lines = false, ring = false, over, lead, trail, sendPlace, input, send, onStop, stopping = false }: {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  placeholder: string;
  disabled: boolean;
  away?: boolean;
  sendDisabled: boolean;
  lines?: boolean;
  /** Focus lights the frame's border and ring, as `Input` draws them; off, the frame keeps one quiet border in focus. */
  ring?: boolean;
  /** A field over the written words, in their look: `shown`, it hides them, from a screen reader too, and takes what is typed. It stays there while it is not. */
  over?: { shown: boolean; field: (className: string) => ReactNode };
  /** What stands before the field inside its frame, such as the reply bar's `+` (Doop 08). */
  lead?: ReactNode;
  /** What stands after the field, before stop and send, such as a Hide Bot thread's context share. */
  trail?: ReactNode;
  /** What stands in send's place instead, such as a bot box's talk mode while it holds nothing to send. */
  sendPlace?: ReactNode;
  input?: Omit<ComponentProps<typeof Input>, "value" | "onChange" | "placeholder" | "disabled"> & DataProps;
  send?: DataProps & { "aria-label"?: string };
  /** ■ beside send while the agent works (PRD desk-queue B33); send then puts the words in the waiting line (B32). */
  onStop?: () => void;
  /** ■ was pressed and is on its way, or waits for what was sent before it: drawn taken. */
  stopping?: boolean;
}) {
  const { t } = useInterfaceTranslation();
  const tall = useGrowingField(lines ? value : null, placeholder);
  const [writing, setWriting] = useState(false);
  // A browser takes the focus from a field that is switched off and says nothing of it.
  if (disabled && writing) setWriting(false);
  const off = disabled || (away && !writing);
  const focus: Pick<ComponentProps<typeof Input>, "onFocus" | "onBlur"> = {
    onFocus: (event) => { setWriting(true); input?.onFocus?.(event); },
    onBlur: (event) => { setWriting(false); input?.onBlur?.(event); },
  };
  const field = "min-w-0 flex-1 rounded-none border-none bg-transparent px-none text-title text-foreground shadow-none outline-none placeholder:text-muted-foreground focus-visible:ring-0 disabled:opacity-100";
  return (
    // The rounded frame is the field: it takes the field's over-limit mark, and its focus ring when asked, as `Input` draws them on its own border.
    <form data-phone-composer={ring ? "ring" : "quiet"} className={cn("flex min-w-0 items-center gap-xs border border-border bg-input py-xxs pr-xxs has-[[aria-invalid=true]]:border-destructive has-[[aria-invalid=true]]:ring-destructive", ring && "focus-within:border-ring focus-within:ring-1 focus-within:ring-ring", tall.grown ? "flex-wrap rounded-xl" : "rounded-full", lead || tall.grown ? "pl-xxs" : "pl-lg", off && "opacity-(--opacity-disabled)")} onSubmit={(event) => { event.preventDefault(); onSubmit(); }}>
      {lead}
      <div className={cn("relative flex min-w-0 flex-1", tall.grown && "order-first basis-full")}>
      {lines ? (
        <Textarea
          {...(input as ComponentProps<typeof Textarea>)}
          {...(focus as ComponentProps<typeof Textarea>)}
          ref={tall.ref}
          bare
          rows={1}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          placeholder={placeholder}
          disabled={off}
          inert={over?.shown}
          enterKeyHint="enter"
          autoComplete="off"
          className={cn(field, "py-sm leading-normal", tall.grown && "px-lg", over?.shown && "opacity-0")}
        />
      ) : (
        <Input
          {...input}
          {...focus}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          placeholder={placeholder}
          disabled={off}
          inert={over?.shown}
          enterKeyHint="send"
          autoComplete="off"
          autoCorrect="off"
          className={cn(field, "h-(--size-touch-target)", over?.shown && "opacity-0")}
        />
      )}
      {over?.field(cn(field, "py-sm leading-normal", tall.grown && "px-lg"))}
      </div>
      <div className="ml-auto flex shrink-0 items-center gap-xs">
        {trail}
        {onStop ? (
          <Button variant={stopping ? "tint" : "secondary"} size="icon" type="button" aria-label={t("desk.composer.stop")} aria-pressed={stopping || undefined} disabled={disabled || away} onClick={onStop} className="size-(--size-touch-target) shrink-0 rounded-full" data-phone-stop="true">
            <SquareIcon aria-hidden="true" className="size-(--size-icon) fill-current" />
          </Button>
        ) : null}
        {sendPlace ?? (
          <Button variant="secondary" size="icon" type="submit" aria-label={t("mobile.send")} {...send} disabled={sendDisabled} className="size-(--size-touch-target) shrink-0 rounded-full">
            <ArrowUpIcon aria-hidden="true" className="size-(--size-icon-lg)" />
          </Button>
        )}
      </div>
    </form>
  );
}

/**
 * Grows a text area with what is written in it, up to `COMPOSER_LINES` lines, and says whether it is past one line; `value` null
 * leaves the field alone. Empty, it stands as tall as its hint, which a long device name wraps.
 */
function useGrowingField(value: string | null, placeholder: string | undefined) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const [grown, setGrown] = useState(false);
  useLayoutEffect(() => {
    const field = ref.current;
    if (!field || value === null) return;
    const style = getComputedStyle(field);
    const line = Number.parseFloat(style.lineHeight) || 0;
    const padding = Number.parseFloat(style.paddingTop) + Number.parseFloat(style.paddingBottom);
    field.style.height = "auto";
    const content = field.scrollHeight - padding;
    field.style.height = `${Math.min(content, line * COMPOSER_LINES) + padding}px`;
    // Once the field has taken its own row it stays there until it is emptied: measured full-width, a line and a half may fit one line, and the field would flip between the two layouts.
    // Measured again once the field has moved rows, so its height is that of its words at its new width.
    setGrown((was) => (value === "" ? false : was || (line > 0 && content > line * 1.5)));
  }, [value, grown, placeholder]);
  return { ref, grown };
}
