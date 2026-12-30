// The phone's shared layout parts (docs/DESIGN_GUIDE.md, The phone): a list
// screen's head, a list section's head, a page's one-line head, the two-line row of a list that is no session's,
// the line at the foot of a
// conversation that says what the agent does now, and the field a reply is
// written in. Each screen composes these; none draws its own copy.

import { ArrowUpIcon, ChevronLeftIcon, ChevronRightIcon, SquareIcon, TerminalIcon } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ComponentProps, type MouseEvent, type ReactNode } from "react";
import { Elapsed, useRunningClock } from "../components/elapsed";
import { Button } from "../components/ui/button";
import { RowOverlayButton } from "../components/ui/row-button";
import { Input } from "../components/ui/input";
import { Textarea } from "../components/ui/textarea";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { WorkingOwl } from "../WorkingOwl";
import { StatusMark } from "../components/status-mark";
import { scrollerOf, scrollToTop } from "./keptTop";
import { LinkDot } from "./OfflineText";

/** The column a row's second line starts in: under the title, after the lead column. */
export const ROW_INSET = "pl-[calc(var(--size-agent-mark)+var(--spacing-sm))]";

type DataProps = Record<`data-${string}`, string | number | boolean | undefined>;

/** Whether the scroller this stands in is off its top: the list's own box, or the page's. */
function useScrolled() {
  const ref = useRef<HTMLElement>(null);
  const [scrolled, setScrolled] = useState(false);
  useLayoutEffect(() => {
    const read = () => setScrolled((ref.current ? (scrollerOf(ref.current)?.scrollTop ?? 0) : 0) > 0);
    read();
    window.addEventListener("scroll", read, { capture: true, passive: true });
    return () => window.removeEventListener("scroll", read, { capture: true });
  }, []);
  return { ref, scrolled };
}

/**
 * A list screen's head: the big title with its action at the right, which stays at the top while the list goes under it. Once the list is off its top the head is low, its title small, and what
 * passes under it shows blurred over a line (`phone-bar`, mobile.css); it keeps its place in the list all along, so nothing under it
 * moves. Beside the title stands `LinkDot`, and `retrying` says it for more than the open computer.
 */
export function ScreenHead({ title, action, retrying, ...data }: { title: ReactNode; action?: ReactNode; retrying?: boolean } & DataProps) {
  const { ref, scrolled } = useScrolled();
  return (
    <header ref={ref} className="phone-bar phone-safe-top sticky -top-sm z-10 min-w-0 shrink-0 px-xl" data-scrolled={scrolled} {...data}>
      <div className="flex min-w-0 items-center gap-md pt-md pb-xs">
        <div className="flex min-h-(--size-touch-target) min-w-0 flex-1 items-center gap-sm">
          <h1 className="phone-bar-title min-w-0 break-keep text-headline font-semibold text-foreground">{title}</h1>
          <LinkDot on={retrying} />
        </div>
        {action ? <div className="flex shrink-0 items-center">{action}</div> : null}
      </div>
    </header>
  );
}

/**
 * A list section's head (a group of the agent list, the 에이전트 tab's bot section): its title and how many it holds, 내 차례's in
 * the warning colour. One part draws every head of a list, so none folds or reads apart from the others. `end` stands the count at
 * the row's right, over the numbers and times its rows end with. `fold` is a section the person folds and unfolds from its head,
 * where the press stays in place however long the section is; `action` is a press that leaves the section otherwise, such as 끝남's 모두 ›.
 */
export function SectionHead({ title, count, warning = false, end = false, fold, action, ...data }: { title: ReactNode; /** None while how many there are is not known. */ count: number | null; warning?: boolean; end?: boolean; fold?: { open: boolean; onToggle: () => void; tag: string }; action?: { label: string; onPress: () => void; tag: string } } & DataProps) {
  const { t } = useInterfaceTranslation();
  return (
    <h2 className={cn("flex gap-sm pb-xs text-subhead", end && "justify-between", (fold || action) && "items-center", warning ? "font-semibold text-warning" : "text-muted-foreground")} data-phone-section-head="" {...data}>
      <span>{title}</span>
      {count === null ? null : <span className="font-mono" data-phone-group-count={count}>{count}</span>}
      {fold ? (
        // As tall as a finger without making this head taller than the others.
        <Button variant="text" size="inline" aria-expanded={fold.open} className="-my-sm ml-auto min-h-(--size-touch-target) min-w-(--size-touch-target) justify-end text-body" data-phone-fold={fold.tag} onClick={fold.onToggle}>
          {t(fold.open ? "taskLens.fold.close" : "mobile.mission.unfold")}
        </Button>
      ) : null}
      {action ? (
        <Button variant="text" size="inline" className="-my-sm ml-auto min-h-(--size-touch-target) gap-0 text-body" data-phone-fold={action.tag} onClick={action.onPress}>
          {action.label}
          <ChevronRightIcon aria-hidden="true" className="size-(--size-icon)" />
        </Button>
      ) : null}
    </h2>
  );
}

type HeadBase = {
  back: { label: string; onClick: () => void; tag: string };
  title: ReactNode;
  line?: ReactNode;
  action?: ReactNode;
  children?: ReactNode;
} & DataProps;
type SmallHead = HeadBase & {
  lead?: ReactNode;
  titleEnd?: ReactNode;
  /** The title and the line under it as one press, which opens what the head leaves out (`TalkHead`). */
  press?: { label: string; open: boolean; onPress: () => void };
  /** As tall with its title alone as with the line under it, so a conversation stands still as the line comes. */
  roomy?: boolean;
};
type LargeHead = HeadBase & {
  /** What the page asks at its top, which the bar's title says and goes up to while it is out of sight. */
  asks?: string | null;
  /** What stays under the bar, the line of a computer out of reach. */
  under?: ReactNode;
};

/**
 * A page's head, two lines beside the back button: the marks that lead the title (`lead`, an agent's status mark and logo) and the
 * title, cut with `…`; under them one line (`line`, an agent's project · branch) and then what never shrinks after it (`titleEnd`, an
 * agent's chips). An action stands at the right of both, and what the page keeps under its head (cells, buttons) comes as `children`,
 * a third line only where a page has one. `LinkDot` stands beside the title. `back.tag` marks the back press for tests and names the
 * list it returns to. `large` is a page that is one scroller, head and all (`LargePageHead`).
 */
export function PageHead({ large, ...props }: (SmallHead & { large?: false }) | (LargeHead & { large: true })) {
  if (large) return <LargePageHead {...(props as LargeHead)} />;
  const { back, lead, title, titleEnd, line, action, press, roomy = false, children, ...data } = props as SmallHead;
  // The words lie over the press they are part of.
  const over = press ? "pointer-events-none relative" : undefined;
  return (
    <header className="phone-safe-top shrink-0 border-b border-border bg-background px-lg pb-sm" {...data}>
      <div className="flex min-w-0 items-center gap-xs pt-xs">
        <BackButton back={back} />
        <div className={cn("relative flex min-w-0 flex-1 flex-col justify-center", roomy ? "min-h-[max(var(--size-touch-target),calc(1.5*(var(--text-title)+var(--text-body))))]" : "min-h-(--size-touch-target)")}>
          {press ? <RowOverlayButton aria-label={press.label} aria-haspopup="dialog" aria-expanded={press.open} hover={false} className="rounded-sm" data-phone-head-press="" onClick={press.onPress} /> : null}
          <div className={cn("flex min-w-0 items-center gap-sm", over)}>
            {lead ? <span className="flex shrink-0 items-center gap-xs text-title" data-phone-head-lead="">{lead}</span> : null}
            <h1 className="min-w-0 truncate text-title font-semibold text-foreground" data-phone-head-title="">{title}</h1>
            <LinkDot />
          </div>
          {line || titleEnd ? (
            // The line gives up its width first; the chips after it never shrink, so a narrow phone cuts the project, not a chip.
            <div className={cn("flex min-w-0 items-center gap-sm", over)} data-phone-head-line="">
              {line ? <div className="flex min-w-0 flex-wrap items-center gap-x-xs text-body text-muted-foreground">{line}</div> : null}
              {titleEnd ? <div className="flex shrink-0 items-center">{titleEnd}</div> : null}
            </div>
          ) : null}
        </div>
        {action ? <div className="shrink-0">{action}</div> : null}
      </div>
      {children}
    </header>
  );
}

function BackButton({ back }: { back: HeadBase["back"] }) {
  return (
    <Button variant="ghost" size="icon" aria-label={back.label} className="-ml-md size-(--size-touch-target) shrink-0 text-foreground" data-phone-back={back.tag} onClick={back.onClick}>
      <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-lg)" />
    </Button>
  );
}

/**
 * The head of a page that scrolls as one: back and the action on a low bar that stays, and under it the title on two lines at most, its
 * `line` and `children`, which go up with the page. Once the title is out of sight the bar says it small, and with something the page
 * `asks` a turn mark before it and a press on it goes back up there.
 */
function LargePageHead({ back, title, line, action, asks, under, children, ...data }: LargeHead) {
  const { ref, scrolled } = useScrolled();
  const heading = useRef<HTMLHeadingElement>(null);
  const [past, setPast] = useState(false);
  useLayoutEffect(() => {
    const read = () => setPast((heading.current?.getBoundingClientRect().bottom ?? 0) < (ref.current?.getBoundingClientRect().bottom ?? 0));
    read();
    window.addEventListener("scroll", read, { capture: true, passive: true });
    return () => window.removeEventListener("scroll", read, { capture: true });
  }, [ref]);
  const small = <span className="min-w-0 truncate text-body font-semibold text-foreground">{title}</span>;
  return (
    <>
      <header ref={ref} className="phone-bar phone-safe-top sticky top-0 z-10 shrink-0" data-scrolled={scrolled} {...data}>
        <div className="flex min-w-0 items-center gap-xs px-lg py-xxs">
          <BackButton back={back} />
          <div className={cn("flex min-w-0 flex-1 justify-center transition-opacity duration-[calc(var(--motion-press-fade)*1s)] motion-reduce:transition-none", past ? "opacity-100" : "invisible opacity-0")} aria-hidden={!past || undefined} data-phone-head-small={past}>
            {asks ? (
              <Button variant="text" size="inline" className="min-h-(--size-touch-target) min-w-0 max-w-full" aria-label={asks} data-phone-head-asks="true" onClick={scrollToTop}>
                <StatusMark mark="turn" />
                {small}
              </Button>
            ) : <span className="flex min-w-0 items-center">{small}</span>}
          </div>
          <LinkDot />
          <div className="-mr-md flex min-w-(--size-touch-target) shrink-0 justify-end">{action}</div>
        </div>
        {under}
      </header>
      <div className="flex min-w-0 shrink-0 flex-col px-xl pb-lg">
        <h1 ref={heading} className="line-clamp-2 min-w-0 break-keep text-headline leading-tight font-semibold text-foreground" data-phone-head-title="">{title}</h1>
        {line ? <div className="pt-xs text-caption text-muted-foreground" data-phone-head-line="">{line}</div> : null}
        {children}
      </div>
    </>
  );
}

/**
 * A row of a phone list that is no session's (an automation, a run; a session's row is the desktop's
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

/** The most lines a reply field grows to before it scrolls (operator 2026-12-28); a short screen, such as over the keyboard, holds fewer (`FIELD_MOST`). */
const COMPOSER_LINES = 6;
/** A line of the field with the room over and under it is a finger's height. The room is the field's edge, not its padding, so a press on it is the field's and the words that scroll out of it go by whole lines. */
const FIELD_LINE = "min-h-(--size-touch-target) border-0 border-solid border-transparent leading-normal [border-block-width:max(var(--spacing-xs),calc((var(--size-touch-target)-1.5*var(--text-subhead))/2))]";

/** No taller than a quarter of what the keyboard leaves of the screen, in whole lines, so the talk over the box keeps its share (`TALK_SHARE`). */
const FIELD_MOST = "max-h-[calc(round(down,var(--phone-viewport-height,100vh)*0.25,1.5*var(--text-subhead))+max(2*var(--spacing-xs),var(--size-touch-target)-1.5*var(--text-subhead)))]";

/** A press on the field's buttons, or on its frame, takes no focus, so the words keep the cursor and the phone's keyboard stays up. */
const keepCursor = (event: MouseEvent<HTMLElement>) => {
  if (!(event.target instanceof Element && event.target.closest("input, textarea"))) event.preventDefault();
};

/**
 * The field a reply is written in (Doop 02, 06, 11, 14), in a rounded frame with the round send at its end, lit once there is something
 * to send. With `lines` it takes new lines (the keyboard's return key writes one; only the send sends) and grows to six, the words as
 * wide as the frame and every control in a row under them (operator 2026-12-28); a field of one line has its controls beside it.
 * `input` and `send` carry each screen's own name, limit and test marks. Its border stays as it is in focus, as the desktop's
 * conversation box keeps it (`DeskComposer`); `ring` lights it in focus as an `Input` does, for a field whose desktop form is one.
 * With the computer out of reach (`away`) it is off as `disabled` makes it, but not under what is being written: a field switched off
 * closes the phone's keyboard, so it goes off only once it is left, and until then only its buttons are off. A field that `keeps` what is
 * sent with no link (`later.ts`) stays on, and so does its send as `sendDisabled` says.
 */
export function Composer({ value, onChange, onSubmit, placeholder, disabled, away = false, keeps = false, sendDisabled, lines = false, ring = false, over, lead, bar, trail, sendPlace, input, send, onStop, stopping = false }: {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  placeholder: string;
  disabled: boolean;
  away?: boolean;
  keeps?: boolean;
  sendDisabled: boolean;
  lines?: boolean;
  /** Focus lights the frame's border and ring, as `Input` draws them; off, the frame keeps one quiet border in focus. */
  ring?: boolean;
  /** A field over the written words, in their look: `shown`, it hides them, from a screen reader too, and takes what is typed. It stays there while it is not. */
  over?: { shown: boolean; field: (className: string) => ReactNode };
  /** What stands first among the controls, such as the reply bar's `+` (Doop 08). */
  lead?: ReactNode;
  /** What stands after `lead` in the row under the words (`lines`), such as a bot box's agent chip. */
  bar?: ReactNode;
  /** What stands before stop and send, such as 🎤. */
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
  const grown = useGrowingField(lines ? value : null, placeholder);
  const [writing, setWriting] = useState(false);
  // A browser takes the focus from a field that is switched off and says nothing of it.
  if (disabled && writing) setWriting(false);
  const off = disabled || (away && !keeps && !writing);
  const focus: Pick<ComponentProps<typeof Input>, "onFocus" | "onBlur"> = {
    onFocus: (event) => { setWriting(true); input?.onFocus?.(event); },
    onBlur: (event) => { setWriting(false); input?.onBlur?.(event); },
  };
  const field = "min-w-0 flex-1 rounded-none bg-transparent px-none text-subhead text-foreground shadow-none outline-none placeholder:text-muted-foreground focus-visible:ring-0 disabled:opacity-100";
  const words = (
    <div className={cn("relative flex min-w-0", lines ? "px-lg" : "flex-1")}>
      {lines ? (
        <Textarea
          {...(input as ComponentProps<typeof Textarea>)}
          {...(focus as ComponentProps<typeof Textarea>)}
          ref={grown}
          bare
          rows={1}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          placeholder={placeholder}
          disabled={off}
          inert={over?.shown}
          enterKeyHint="enter"
          autoComplete="off"
          className={cn(field, FIELD_LINE, FIELD_MOST, over?.shown && "opacity-0")}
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
          className={cn(field, "h-(--size-touch-target) border-none", over?.shown && "opacity-0")}
        />
      )}
      {over?.field(cn(field, FIELD_LINE))}
    </div>
  );
  const sends = (
    <div className="flex shrink-0 items-center gap-xs">
      {trail}
      {onStop ? (
        <Button variant={stopping ? "tint" : "secondary"} size="icon" type="button" aria-label={t("desk.composer.stop")} aria-pressed={stopping || undefined} disabled={disabled || away} onClick={onStop} className="size-(--size-touch-target) shrink-0 rounded-full" data-phone-stop="true">
          <SquareIcon aria-hidden="true" className="size-(--size-icon) fill-current" />
        </Button>
      ) : null}
      {sendPlace ?? (
        <Button variant={sendDisabled ? "secondary" : "default"} size="icon" type="submit" aria-label={t("mobile.send")} {...send} disabled={sendDisabled} className="size-(--size-touch-target) shrink-0 rounded-full">
          <ArrowUpIcon aria-hidden="true" className="size-(--size-icon-lg)" />
        </Button>
      )}
    </div>
  );
  return (
    // The rounded frame is the field: it takes the field's over-limit mark, and its focus ring when asked, as `Input` draws them on its own border.
    <form data-phone-composer={ring ? "ring" : "quiet"} className={cn("flex min-w-0 rounded-(--spacing-xl) border border-border bg-card has-[[aria-invalid=true]]:border-destructive has-[[aria-invalid=true]]:ring-destructive", lines ? "flex-col" : "items-end gap-xs py-xxs pr-xxs", !lines && (lead ? "pl-xxs" : "pl-lg"), ring && "focus-within:border-ring focus-within:ring-1 focus-within:ring-ring", off && "opacity-(--opacity-disabled)")} onMouseDown={keepCursor} onSubmit={(event) => { event.preventDefault(); onSubmit(); }}>
      {lines ? (
        <>
          {words}
          {/* It stands over the field's own edge, so the two take less room, and a press there is a control's where one is. */}
          <div className={cn("relative -mt-xs flex min-w-0 items-center gap-xs pr-xxs pb-xxs", lead ? "pl-xxs" : "pl-md")} data-phone-composer-row="true">
            {lead}
            <div className="flex min-w-0 flex-1">{bar}</div>
            {sends}
          </div>
        </>
      ) : (
        <>
          {lead}
          {words}
          {sends}
        </>
      )}
    </form>
  );
}

/**
 * Grows a text area with what is written in it, up to `COMPOSER_LINES` lines; `value` null leaves the field alone. Empty, it stands as
 * tall as its hint, which a long device name wraps.
 */
function useGrowingField(value: string | null, placeholder: string | undefined) {
  const ref = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const field = ref.current;
    if (!field || value === null) return;
    const style = getComputedStyle(field);
    const line = Number.parseFloat(style.lineHeight) || 0;
    const room = Number.parseFloat(style.borderTopWidth) + Number.parseFloat(style.borderBottomWidth) || 0;
    field.style.height = "auto";
    field.style.height = `${Math.min(field.scrollHeight, line * COMPOSER_LINES) + room}px`;
  }, [value, placeholder]);
  return ref;
}
