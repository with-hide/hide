import type { HTMLAttributes, KeyboardEvent, ReactNode } from "react";
import { cn } from "../lib/utils";
import { DeviceChip } from "./device-chip";
import { Hint } from "./ui/tooltip";

/**
 * A session as a row, in every list that names one (PRD session-docs-and-assistant D-72; mission-132 ②, the
 * sidebar's one row): the marks at the left, then three lines, so a session reads the same wherever it is listed.
 *
 * 1. `head`: the title and, at its end, the PR chip, the mission chip of the mission it conducts and the time; no
 *    other chip, so a project never pushes the title out, and the title is cut first, the chips and the time never.
 * 2. `detail`: the question while the row asks the operator, the result while it waits to be read, nothing
 *    otherwise (`detailLine` in `agentRow.ts` decides it from the core's line); the `도는 중` tray, which lists a
 *    session only while it works, puts what it does now there when that leaves it empty (`SessionLine`, `thread-asks.tsx`).
 * 3. `foot`: where the session belongs, its project, or the tool or automation that owns it, and then its
 *    chips (branch, device, the View to look at); a bot thread's row names no bot there, its face says it. Inside the project tree the
 *    rows above already say the project, so it is left out there and the row is indented instead.
 *
 * Each line under the title is drawn only when it has something, and both start under the title, line two in the
 * muted grey of line three unless it asks for the eye (`QUIET_LINE_TONE`, `agentRow.ts`). The row around the body
 * owns the press, the hover and the tree; the body owns the row's height, its padding of `--spacing-xs` above and
 * below, so rows stand 8 apart and a three-line row never reads as one block with the next (operator decision 2026-12-06).
 *
 * `row` is the sidebar's shape, its marks and title on one line height.
 * `menu` is the same inside a menu's item, which pads itself.
 * `record` is the session record's child, a medium caption title over a micro
 * line, its mark set down to the title's first line.
 * `phone` is the phone list's row (mission-131): the same marks and lines at the phone's text sizes, the title line in
 * `text-title` and the lines under it in `text-body`, each as tall as its own text and none for a line whose parts drew nothing, and the row at least a touch target tall.
 */
export function SessionRowBody({
  mark,
  head,
  detail,
  foot,
  children,
  size = "row",
  markHidden = false,
  className,
  markClassName,
}: {
  /** The status mark, and in the sidebar the agent's mark beside it. */
  mark: ReactNode;
  /** The title line: the title, the small marks that belong to it and the right end. */
  head: ReactNode;
  /** Line two: the question or the result; null draws no line. */
  detail?: ReactNode;
  /** Line three: the project, a bot's or a tool's name, then the chips; null draws no line. */
  foot?: ReactNode;
  /** What stands under the lines: the buttons a row's ask offers. */
  children?: ReactNode;
  size?: SessionRowSize;
  /** The row's own name already says what the marks say. */
  markHidden?: boolean;
  className?: string;
  markClassName?: string;
}) {
  const look = SIZE[size];
  return (
    <span className={cn("flex min-w-0 flex-1 items-start", look.body, className)} data-session-row-body={size}>
      <span className={cn("flex shrink-0", look.mark, markClassName)} aria-hidden={markHidden || undefined}>{mark}</span>
      <span className={cn("min-w-0 flex-1", size !== "record" && "flex flex-col")}>
        <span className={look.head} data-session-row-head="true">{head}</span>
        {detail ? <span className={cn("flex min-w-0", look.detail)} data-session-row-detail="true">{detail}</span> : null}
        {foot ? <span className={cn("flex min-w-0 items-center gap-xs text-muted-foreground", look.foot)} data-session-row-foot="true">{foot}</span> : null}
        {children}
      </span>
    </span>
  );
}

export type SessionRowSize = "row" | "menu" | "record" | "phone";

/** Each size's classes for the row's parts; the lines, their order and what decides them are the same in every size. */
const SIZE: Record<SessionRowSize, { body: string; mark: string; head: string; detail: string; foot: string }> = {
  row: {
    body: "gap-xs py-xs",
    mark: "min-h-(--size-sidebar-line) items-center gap-xs",
    head: "flex min-h-(--size-sidebar-line) min-w-0 items-center gap-xs",
    detail: "text-caption leading-(--size-sidebar-line-detail)",
    foot: "mt-px min-h-(--size-sidebar-line-detail) text-caption leading-(--size-sidebar-line-detail)",
  },
  menu: {
    body: "gap-xs",
    mark: "min-h-(--size-sidebar-line) items-center gap-xs",
    head: "flex min-h-(--size-sidebar-line) min-w-0 items-center gap-xs",
    detail: "text-caption leading-(--size-sidebar-line-detail)",
    foot: "mt-px min-h-(--size-sidebar-line-detail) text-caption leading-(--size-sidebar-line-detail)",
  },
  record: {
    body: "gap-sm",
    mark: "mt-xs",
    head: "block min-w-0",
    detail: "text-caption leading-(--size-sidebar-line-detail)",
    foot: "mt-px min-h-(--size-sidebar-line-detail) text-caption leading-(--size-sidebar-line-detail)",
  },
  phone: {
    body: "min-h-(--size-touch-target) gap-xs py-md",
    mark: "min-h-lh items-center gap-xs text-title",
    head: "flex min-h-lh min-w-0 items-center gap-xs text-title",
    detail: "mt-xxs text-body",
    foot: "mt-xxs text-body empty:hidden",
  },
};

/** A row's project, bot or tool name at the head of its third line: muted, cut first, never wider than it needs. */
export function RowPlace({ children, ...data }: { children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  return <span aria-hidden="true" className="pointer-events-none min-w-0 shrink truncate text-muted-foreground" {...data}>{children}</span>;
}

/**
 * A row's device chip at the end of its third line. A short line is shared in order, not by share: how a run ended and
 * the place keep what they can, and the chip takes only what is left, from its mark and a letter up to its whole name.
 * It grows into that room rather than shrinking out of it: a shrink is shared, and a share of a pixel cuts a word.
 */
export function RowDevice({ label, ...rest }: { label: string; "aria-hidden"?: "true" } & Record<`data-${string}`, string | undefined>) {
  return <span className="pointer-events-none flex min-w-0 max-w-max shrink-0 grow basis-xxxl" {...rest}><DeviceChip label={label} className="max-w-full" /></span>;
}

/**
 * One session or milestone as a row in the shape of the sidebar's agent row
 * (PRD pr-card-and-session-record-redesign D-07, D-13, B7-B9, B16): the mark
 * at the left, then the title, its chips, and the right slot holding the
 * time, and under the title a caption line. The PR card's timeline draws it,
 * on the same `SessionRowBody` as the sidebar's row and the session record's
 * children, so the operator learns one shape.
 *
 * Nothing grows or moves under the pointer or the keyboard: `reveal` takes the
 * right slot's place while the pointer or focus is on the row (an ended
 * session's `대화 보기 · 이어서 하기`, a live one's `pane으로 가기`, a child's
 * `기록 보기`) and `right` hides meanwhile, as the sidebar rows do with
 * `REVEALED_CONTROL`. `below` is always drawn, for the `답하러 가기` an asking
 * row keeps (B8).
 */
export function SessionRow({
  mark,
  title,
  titleClassName,
  hint,
  chips,
  right,
  reveal,
  line,
  below,
  onPress,
  pressLabel,
  className,
  children,
  ...rest
}: {
  /** The status mark or the milestone square, in its colour. */
  mark: ReactNode;
  title: string;
  titleClassName?: string;
  /** The row's tooltip: the request, the parent, the device, what the line leaves out. */
  hint?: string | null;
  chips?: ReactNode;
  /** The right end of the first line: the time. */
  right?: ReactNode;
  /** What stands in the right slot while the pointer or the keyboard is on the row. */
  reveal?: ReactNode;
  /** The caption under the title; `wrap` lets a question wrap between words instead of truncating (B20). */
  line?: { text: string; className?: string; wrap?: boolean } | null;
  /** Under the second line, always shown. */
  below?: ReactNode;
  /** Pressing the row itself; the row is then a button and `pressLabel` names it. */
  onPress?: () => void;
  pressLabel?: string;
  children?: ReactNode;
} & Omit<HTMLAttributes<HTMLLIElement>, "title">) {
  const onKeyDown = (event: KeyboardEvent<HTMLLIElement>) => {
    if (!onPress || event.target !== event.currentTarget) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onPress();
    }
  };
  const row = (
    <li
      {...rest}
      role={onPress ? "button" : undefined}
      tabIndex={onPress || reveal ? 0 : undefined}
      aria-label={pressLabel ?? rest["aria-label"]}
      onClick={onPress ? (event) => {
        // A button inside the row is its own press.
        if ((event.target as HTMLElement).closest("button, a, [data-pr-mark-press]") !== null && event.target !== event.currentTarget) return;
        onPress();
      } : undefined}
      onKeyDown={onKeyDown}
      className={cn("group/row relative flex min-w-0 items-start gap-xs rounded-sm pr-xs pl-xs text-body outline-none hover:bg-accent focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring", onPress && "cursor-pointer", className)}
      data-session-row="true"
    >
      <SessionRowBody
        mark={mark}
        markHidden
        head={<>
          <span className={cn("min-w-0 flex-auto truncate", titleClassName ?? "text-foreground")} data-session-row-title="true">{title}</span>
          {chips}
          {reveal ? (
            <>
              <span className={cn("flex shrink-0 items-center gap-xxs", "hidden group-focus-within/row:flex group-hover/row:flex hoverless:flex")} data-session-row-reveal="true">{reveal}</span>
              {right ? <span className="flex shrink-0 items-center group-focus-within/row:hidden group-hover/row:hidden hoverless:hidden" data-session-row-right="true">{right}</span> : null}
            </>
          ) : right ? <span className="flex shrink-0 items-center" data-session-row-right="true">{right}</span> : null}
        </>}
        detail={line ? <span className={cn("min-w-0", line.wrap ? "whitespace-normal break-keep" : "truncate", line.className ?? "text-muted-foreground")} data-session-row-line="true">{line.text}</span> : null}
      >
        {below ? <span className="flex min-w-0 flex-wrap items-center gap-xs pt-xxs">{below}</span> : null}
        {children}
      </SessionRowBody>
    </li>
  );
  return hint ? <Hint label={hint} reveals>{row}</Hint> : row;
}

/** A milestone's mark: a small square in the event's colour, where a session row has its status mark. */
export function MilestoneMark({ className }: { className: string }) {
  return (
    <span aria-hidden="true" className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", className)} data-milestone-mark="true">
      <span className="size-(--size-status-mark) rounded-xs bg-current" />
    </span>
  );
}
