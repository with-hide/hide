import type { HTMLAttributes } from "react";
import { Button } from "./ui/button";
import { MoonIcon } from "lucide-react";
import { cn } from "../lib/utils";
import type { RowMark } from "../snapshot";
import { Hint } from "./ui/tooltip";

/**
 * An agent's status mark: whose move is next, one size on every surface that
 * lists agents (docs/status-model.md, One meaning across surfaces). The core
 * names the mark; this draws it. The shapes differ without their
 * colours: the operator's turn is a `!` in a warning badge, a View to look
 * at the same badge with an eye (PRD unseen-agent-views D-15), a person's turn
 * the agent declared the same badge with a key (`human`, PRD ask-human D-09), an automation
 * run's turn or View the same badge with the repeat arrow (`automation`, operator decision
 * 2026-11-21), a once automation's the same badge with a clock (`automation="once"`, mission-104 S-4), in progress is a
 * three-quarter ring that turns while the agent works (operator decision 2026-11-13, replacing
 * D-02) and stands cut into dashes while it waits on proven work (D-25), to read is a small dot (green only when the label
 * read the turn as finished), and quiet, an agent at rest, a faint hollow ring
 * smaller and thinner than the in-progress one (sidebar-quiet-mark-indent D-02).
 * An agent Hide put to sleep keeps a grey moon, the one shape outside the four
 * (status-marks D-21). A row of unknown state, and a slot with no live agent
 * behind it (`null`: an ended session, a disconnected device's row), keep the
 * slot empty so titles line up (D-04, D-05). Each shape carries its own colour;
 * a mark drawn `read` (hollow) dims itself to the read-status opacity on every surface, as a caller's
 * `markTone` class dims a filled read turn (operator decision 2026-11-24). A surface with no second line passes
 * `label`, the mark's words, so its hover and accessible name tell a waiting
 * ring from a working one (B36).
 */
/** A filled badge (the operator's turn, a View to look at, a person's step) carries more weight than an outline at the same size, so it is drawn a little smaller inside the same box, about its centre. */
const FILLED_VIEW = "-1 -1 14 14";

/** Whose the badge is when an automation's run left it: a repeating automation's (the repeat arrow) or a once one's (a clock). */
export type AutomationBadge = "repeat" | "once";

/**
 * `asks` draws the unread dot in the warning colour: a Hide Bot thread whose unread reply asks the operator (PRD
 * hide-bot-threads D-30).
 */
export function StatusMark({ mark, label, read = false, human = false, automation = null, asks = false, className, ...rest }: { mark: RowMark | null; label?: string; read?: boolean; human?: boolean; automation?: AutomationBadge | null; asks?: boolean } & HTMLAttributes<HTMLSpanElement>) {
  const glyph = automation && !human && (mark === "turn" || mark === "look") ? automation : null;
  const shape = (
    <span
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
      data-mark={mark ?? undefined}
      data-mark-read={read ? "true" : undefined}
      data-mark-human={human && mark !== null ? "true" : undefined}
      data-mark-automation={glyph ?? undefined}
      className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", read && "opacity-(--opacity-read-status)", className)}
      {...rest}
    >
      {human && mark !== null ? (
        <svg viewBox={read ? "0 0 12 12" : FILLED_VIEW} className="size-full">
          {/* A step only a person can take: the same badge, a key in place of the `!`, on the declaring row whatever its own mark (PRD ask-human D-09, B14); read, it is hollow as a read `!` is. */}
          {read ? <circle cx="6" cy="6" r="5.35" fill="none" strokeWidth="1.3" className="stroke-warning" /> : <circle cx="6" cy="6" r="6" className="fill-warning" />}
          <circle cx="4.3" cy="6" r="1.7" fill="none" strokeWidth="1.2" className={read ? "stroke-warning" : "stroke-status-foreground"} />
          <path d="M5.9 5.4h3.9v1.2h-.6v1.4H8.1V6.6H5.9z" className={read ? "fill-warning" : "fill-status-foreground"} />
        </svg>
      ) : glyph === "once" ? (
        <svg viewBox={read ? "0 0 12 12" : FILLED_VIEW} className="size-full">
          {/* What a once automation's run left for the operator: the same badge, a clock in place of the repeat arrow (mission-104 S-4); read, it is hollow. */}
          {read ? <circle cx="6" cy="6" r="5.35" fill="none" strokeWidth="1.3" className="stroke-warning" /> : <circle cx="6" cy="6" r="6" className="fill-warning" />}
          <circle cx="6" cy="6" r="3.2" fill="none" strokeWidth="1.2" className={read ? "stroke-warning" : "stroke-status-foreground"} />
          <path d="M6 4.3V6l1.2.8" fill="none" strokeWidth="1.1" strokeLinecap="round" strokeLinejoin="round" className={read ? "stroke-warning" : "stroke-status-foreground"} />
        </svg>
      ) : glyph === "repeat" ? (
        <svg viewBox={read ? "0 0 12 12" : FILLED_VIEW} className="size-full">
          {/* What an automation run left for the operator: the same badge, the repeat arrow in place of the `!` or the eye, so the row reads as the automation's; read, it is hollow as a read `!` is. */}
          {read ? <circle cx="6" cy="6" r="5.35" fill="none" strokeWidth="1.3" className="stroke-warning" /> : <circle cx="6" cy="6" r="6" className="fill-warning" />}
          <path d="M8.75 6.4A2.8 2.8 0 1 1 7.7 3.75" fill="none" strokeWidth="1.25" strokeLinecap="round" className={read ? "stroke-warning" : "stroke-status-foreground"} />
          <path d="M6.6 2.35 9.35 2.6 8.3 5.15Z" className={read ? "fill-warning" : "fill-status-foreground"} />
        </svg>
      ) : mark === "turn" && read ? (
        <svg viewBox="0 0 12 12" className="size-full">
          {/* An ask the operator read and has not answered: the same `!`, hollow (needs-you-cleanup B10). */}
          <circle cx="6" cy="6" r="5.35" fill="none" strokeWidth="1.3" className="stroke-warning" />
          <path d="M5.3 3.1h1.4l-.23 4.1h-.94zM5.3 8.1h1.4v1.3H5.3z" className="fill-warning" />
        </svg>
      ) : mark === "turn" ? (
        <svg viewBox={FILLED_VIEW} className="size-full">
          <circle cx="6" cy="6" r="6" className="fill-warning" />
          <path d="M5.25 2.6h1.5l-.25 4.6h-1zM5.25 8.2h1.5v1.4h-1.5z" className="fill-status-foreground" />
        </svg>
      ) : mark === "look" ? (
        <svg viewBox={FILLED_VIEW} className="size-full">
          {/* The operator's turn to look at a View: the same badge, an eye in place of the `!` (PRD unseen-agent-views D-15). */}
          <circle cx="6" cy="6" r="6" className="fill-warning" />
          <path d="M2.2 6C3.1 4.3 4.4 3.4 6 3.4S8.9 4.3 9.8 6C8.9 7.7 7.6 8.6 6 8.6S3.1 7.7 2.2 6Z" className="fill-status-foreground" />
          <circle cx="6" cy="6" r="1.25" className="fill-warning" />
        </svg>
      ) : mark === "going" || mark === "waiting" ? (
        <svg viewBox="0 0 12 12" className={cn("size-full", mark === "going" && "motion-safe:animate-working-turn")}>
          {/* Three quarters from three o'clock round to twelve; it turns while the agent works, a reduced-motion setting holding it still. Waiting cuts it into five dashes and stands still (D-25). */}
          <path d="M10.05 6A4.05 4.05 0 1 1 6 1.95" fill="none" strokeWidth="1.9" className="stroke-agent-working" {...(mark === "waiting" ? { pathLength: 19, strokeDasharray: "2.2 2" } : {})} />
        </svg>
      ) : mark === "done" || mark === "unread" ? (
        <span className={cn("size-(--size-status-mark) rounded-full", mark === "done" ? "bg-success" : asks ? "bg-warning" : "bg-foreground")} />
      ) : mark === "quiet" ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <circle cx="6" cy="6" r="3.4" fill="none" strokeWidth="1.3" className="stroke-muted-foreground opacity-(--opacity-read-status)" />
        </svg>
      ) : mark === "asleep" ? (
        <MoonIcon className="size-full text-muted-foreground" />
      ) : null}
    </span>
  );
  return label ? <Hint label={label}>{shape}</Hint> : shape;
}

/**
 * The `볼 것` mark drawn on its own, outside a row that answers it: the eye
 * is the press that answers it there, bringing the newest View to look at
 * forward as pressing the row does (PRD unseen-agent-views B3), so no
 * surface draws an eye that does nothing.
 */
export function LookButton({ label, onLook, ...rest }: { label: string; onLook: () => void } & Omit<HTMLAttributes<HTMLButtonElement>, "onClick">) {
  return (
    <Hint label={label}>
      <Button
        type="button"
        variant="ghost"
        size="icon-xs"
        aria-label={label}
        className="size-auto shrink-0 rounded-full p-0"
        onMouseDown={(event) => event.preventDefault()}
        onClick={(event) => {
          event.stopPropagation();
          onLook();
        }}
        {...rest}
      >
        <StatusMark mark="look" />
      </Button>
    </Hint>
  );
}
