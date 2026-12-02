import type { HTMLAttributes } from "react";
import { Button } from "./ui/button";
import { MoonIcon } from "lucide-react";
import { cn } from "../lib/utils";
import type { RowMark } from "../snapshot";
import { MARK_EDGE, MarkDot, MarkGlow, MarkRing } from "./mark-shapes";
import { Hint } from "./ui/tooltip";

/**
 * An agent's status mark: whose move is next, one size on every surface that
 * lists agents (docs/status-model.md, One meaning across surfaces). The core
 * names the mark; this draws it. Every mark is one dot of the same size
 * (operator decision 2026-12-02, after a designer's review asked for dot,
 * colour and motion in place of six shapes). The operator's turn and an
 * agent at rest keep a shape of their own: the turn is a warning ring around
 * a dot (a question, an approval, a block, a View to look at, a step only a person
 * can take, an automation's, a Hide Bot thread's unread ask). A filled dot
 * is an agent that moves or has something to read, and a hollow ring one at
 * rest, its colour saying whether work it started still runs: working is a
 * filled dot in the working colour with a soft light spreading behind it,
 * waiting on proven work (D-25) a ring in that colour, the agent resting
 * while its background task, children or checks run (operator decision
 * 2026-12-02), to read a filled dot (green only when the label read the turn
 * as finished), and quiet, an agent at rest with nothing running, a faint
 * grey ring (sidebar-quiet-mark-indent D-02). An agent Hide put to sleep keeps a grey
 * moon, the one shape outside the dots (status-marks D-21). A row of unknown
 * state, and a slot with no live agent behind it (`null`: an ended session,
 * a disconnected device's row), keep the slot empty so titles line up (D-04,
 * D-05). `read` dims the mark to the read-status opacity on every surface, as
 * a caller's `markTone` class dims a read turn (operator decision
 * 2026-11-24). A surface with no second line passes `label`, the mark's
 * words, so its hover and accessible name tell a waiting ring from a working
 * one, and say the turn's verb, which the one turn shape leaves to words
 * (B36). Who started a row (an automation, Hide AI, a bot) stands where its
 * logo stands, never in this mark (`AutomationMark`, `AgentMark`).
 */
/** The turn's ring: its outer edge on every mark's edge, a 1.5 stroke, and a dot at its centre with a gap of about one unit. */
const TURN_STROKE = 1.5;
const TURN_RING = MARK_EDGE - TURN_STROKE / 2;
const TURN_CORE = 1.5;

/** `human` draws the turn on the row that declared a step only a person can take, whatever its own mark but an unknown one (PRD ask-human B14). */
export function StatusMark({ mark, label, read = false, human = false, className, ...rest }: { mark: RowMark | null; label?: string; read?: boolean; human?: boolean } & HTMLAttributes<HTMLSpanElement>) {
  const person = human && mark !== null && mark !== "unknown";
  const turn = mark === "turn" || mark === "look" || person;
  const shape = (
    <span
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
      data-mark={mark ?? undefined}
      data-mark-read={read ? "true" : undefined}
      data-mark-human={person ? "true" : undefined}
      className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", read && "opacity-(--opacity-read-status)", className)}
      {...rest}
    >
      {turn ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <circle cx="6" cy="6" r={TURN_RING} fill="none" strokeWidth={TURN_STROKE} className="stroke-warning" />
          <circle cx="6" cy="6" r={TURN_CORE} className="fill-warning" />
        </svg>
      ) : mark === "going" ? (
        <svg viewBox="0 0 12 12" className="size-full overflow-visible">
          <MarkGlow className="fill-agent-working" />
          <MarkDot className="fill-agent-working" />
        </svg>
      ) : mark === "waiting" ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <MarkRing className="stroke-agent-working" />
        </svg>
      ) : mark === "done" || mark === "unread" ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <MarkDot className={mark === "done" ? "fill-success" : "fill-foreground"} />
        </svg>
      ) : mark === "quiet" ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <MarkRing className="stroke-muted-foreground opacity-(--opacity-read-status)" />
        </svg>
      ) : mark === "asleep" ? (
        <MoonIcon className="size-full text-muted-foreground" />
      ) : null}
    </span>
  );
  return label ? <Hint label={label}>{shape}</Hint> : shape;
}

/**
 * The `볼 것` mark drawn on its own, outside a row that answers it: the mark
 * is the press that answers it there, bringing the newest View to look at
 * forward as pressing the row does (PRD unseen-agent-views B3), so no
 * surface draws a turn mark that does nothing.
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
