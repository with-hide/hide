import type { HTMLAttributes } from "react";
import { Button } from "./ui/button";
import { MoonIcon } from "lucide-react";
import { cn } from "../lib/utils";
import type { RowMark } from "../snapshot";
import { MARK_RESTING, MARK_WAITING, MARK_WORKING, MarkCircle } from "./mark-shapes";
import { Hint } from "./ui/tooltip";

/**
 * An agent's status mark: whose move is next, one size on every surface that
 * lists agents (docs/status-model.md, One meaning across surfaces). The core
 * names the mark; this draws it. Every mark is one circle of the same size
 * (operator decision 2026-12-02, after a designer's review asked for dot,
 * colour and motion in place of six shapes), filled or a ring: a grey dot is
 * work in progress, a coloured dot is the operator's to answer or read, and
 * the one ring is an agent at rest with nothing running (operator decision
 * 2026-12-03). The operator's turn is a warning dot (a question, an approval,
 * a block, a step only a person can take, an automation's, a Hide Bot
 * thread's unread ask); working is a grey dot that
 * breathes, waiting on proven work (D-25) the same grey dot held still and
 * as faint as the resting ring, so it never reads as a filled mark to look at,
 * the agent resting while its background task, children or checks run; to read is a dot in the foreground colour, green
 * only when the label read the turn as finished, and a stopped agent's View to look at is to read too, never the turn's
 * colour (operator decision 2026-12-03); quiet, an agent at rest with
 * nothing running, is a faint grey ring (sidebar-quiet-mark-indent D-02).
 * Colour stays for what waits on the operator, so working is grey rather than
 * a colour that reads as something to press (designer review, operator
 * decision 2026-12-03). Because every one of them is the same circle, a change
 * of mark moves its colour and fill rather than swapping a shape
 * (`MarkCircle`). An agent Hide put to sleep keeps a grey moon, the one shape
 * outside the circle (status-marks D-21). A row of unknown state, and a slot
 * with no live agent behind it (`null`: an ended session, a disconnected
 * device's row), keep the slot empty so titles line up (D-04, D-05). `read`
 * dims the mark to the read-turn opacity on every surface, as a caller's
 * `markTone` class dims a read turn (operator decisions 2026-11-24,
 * 2026-12-03): fainter than a read line, since a filled warning dot outweighs
 * a line of grey words and a read turn otherwise still asks for a look. A surface
 * with no second line passes `label`, the mark's words, so its hover and
 * accessible name tell a still waiting dot from a working one, and say the turn's
 * verb, which the one turn mark leaves to words (B36). Who started a row (an
 * automation, Hide AI, a bot) stands where its logo stands, never in this
 * mark (`AutomationMark`, `AgentMark`).
 */
const LOOKS: Record<Exclude<RowMark, "unknown" | "asleep">, { filled: boolean; className: string }> = {
  turn: { filled: true, className: "fill-warning stroke-warning" },
  look: { filled: true, className: "fill-foreground stroke-foreground" },
  going: { filled: true, className: MARK_WORKING },
  waiting: { filled: true, className: MARK_WAITING },
  done: { filled: true, className: "fill-success stroke-success" },
  unread: { filled: true, className: "fill-foreground stroke-foreground" },
  quiet: { filled: false, className: MARK_RESTING },
};

/** The circle a mark is drawn as, its fill, colour and breath; none for a mark that is no circle (unknown, asleep, none). */
export function markLook(mark: RowMark | null): { filled: boolean; className: string; working: boolean } | null {
  return mark === null || mark === "unknown" || mark === "asleep" ? null : { ...LOOKS[mark], working: mark === "going" };
}

/** `human` draws the turn on the row that declared a step only a person can take, whatever its own mark but an unknown one (PRD ask-human B14). */
export function StatusMark({ mark, label, read = false, human = false, className, ...rest }: { mark: RowMark | null; label?: string; read?: boolean; human?: boolean } & HTMLAttributes<HTMLSpanElement>) {
  const person = human && mark !== null && mark !== "unknown";
  const drawn = person ? "turn" : mark;
  const look = markLook(drawn);
  const shape = (
    <span
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
      data-mark={mark ?? undefined}
      data-mark-read={read ? "true" : undefined}
      data-mark-human={person ? "true" : undefined}
      className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", read && "opacity-(--opacity-read-turn)", className)}
      {...rest}
    >
      {look ? (
        <svg viewBox="0 0 12 12" className="size-full">
          <MarkCircle filled={look.filled} working={look.working} className={look.className} />
        </svg>
      ) : drawn === "asleep" ? (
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
