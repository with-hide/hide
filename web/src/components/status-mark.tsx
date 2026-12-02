import type { HTMLAttributes } from "react";
import { Button } from "./ui/button";
import { MoonIcon } from "lucide-react";
import { cn } from "../lib/utils";
import type { RowMark } from "../snapshot";
import { Hint } from "./ui/tooltip";

/**
 * An agent's status mark: whose move is next, one size on every surface that
 * lists agents (docs/status-model.md, One meaning across surfaces). The core
 * names the mark; this draws it. Every mark is one dot of the same size
 * (operator decision 2026-12-02, after a designer's review asked for dot,
 * colour and motion in place of six shapes), and the shapes still differ
 * without their colours: the operator's turn is a warning ring around a dot
 * (a question, an approval, a block, a View to look at, a step only a person
 * can take, an automation's, a Hide Bot thread's unread ask), in progress is
 * a filled dot in the working colour that fades and comes back while the
 * agent works and stands still while it waits on proven work (D-25), to read
 * is a filled dot (green only when the label read the turn as finished),
 * and quiet, an agent at rest, a faint hollow ring
 * (sidebar-quiet-mark-indent D-02). An agent Hide put to sleep keeps a grey
 * moon, the one shape outside the dots (status-marks D-21). A row of unknown
 * state, and a slot with no live agent behind it (`null`: an ended session,
 * a disconnected device's row), keep the slot empty so titles line up (D-04,
 * D-05). `read` dims the mark to the read-status opacity on every surface, as
 * a caller's `markTone` class dims a read turn (operator decision
 * 2026-11-24). A surface with no second line passes `label`, the mark's
 * words, so its hover and accessible name tell a waiting dot from a working
 * one, and say the turn's verb, which the one turn shape leaves to words
 * (B36). Who started a row (an automation, Hide AI, a bot) stands where its
 * logo stands, never in this mark (`AutomationMark`, `AgentMark`).
 */
/** The quiet ring kept as it was (sidebar-quiet-mark-indent D-02): its radius and stroke in the mark's 12-unit box. */
const QUIET = 3.4;
const QUIET_STROKE = 1.3;
/** Every dot reaches the quiet ring's outer edge, so every mark is one size, about 8 px in the 12 px slot, and scales with it. */
const DOT = QUIET + QUIET_STROKE / 2;
/** The turn's ring: its outer edge on the dot's edge, a 1.5 stroke, and a dot at its centre with a one-unit gap. */
const TURN_RING = DOT - 0.75;
const TURN_CORE = 1.5;

/**
 * `human` draws the turn on the row that declared a step only a person can take, whatever its own mark (PRD ask-human
 * B14); `asks` draws an unread Hide Bot thread whose reply asks the operator as a turn (PRD hide-bot-threads D-30).
 */
export function StatusMark({ mark, label, read = false, human = false, asks = false, className, ...rest }: { mark: RowMark | null; label?: string; read?: boolean; human?: boolean; asks?: boolean } & HTMLAttributes<HTMLSpanElement>) {
  const turn = mark !== null && (human || mark === "turn" || mark === "look" || (asks && mark === "unread"));
  const shape = (
    <span
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
      data-mark={mark ?? undefined}
      data-mark-read={read ? "true" : undefined}
      data-mark-human={human && mark !== null ? "true" : undefined}
      className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", read && "opacity-(--opacity-read-status)", className)}
      {...rest}
    >
      {turn ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <circle cx="6" cy="6" r={TURN_RING} fill="none" strokeWidth="1.5" className="stroke-warning" />
          <circle cx="6" cy="6" r={TURN_CORE} className="fill-warning" />
        </svg>
      ) : mark === "going" || mark === "waiting" ? (
        <svg viewBox="0 0 12 12" className={cn("size-full", mark === "going" && "motion-safe:animate-working-pulse")}>
          {/* It fades and comes back while the agent works and stands still while it waits (D-25); a reduced-motion setting holds it still, and the row's words tell the two apart. */}
          <circle cx="6" cy="6" r={DOT} className="fill-agent-working" />
        </svg>
      ) : mark === "done" || mark === "unread" ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <circle cx="6" cy="6" r={DOT} className={mark === "done" ? "fill-success" : "fill-foreground"} />
        </svg>
      ) : mark === "quiet" ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <circle cx="6" cy="6" r={QUIET} fill="none" strokeWidth={QUIET_STROKE} className="stroke-muted-foreground opacity-(--opacity-read-status)" />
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
