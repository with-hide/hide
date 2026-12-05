import { MailIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/utils";
import { useInterfaceTranslation } from "../i18n/client";
import { Hint } from "./ui/tooltip";
import { letterThread } from "../desk";

/**
 * Letters, and Hide's own notices, wait on a pane because a draft may stand
 * in its composer, and the pane has rested long enough for the core to show
 * them (`letters_waiting`, `notices_waiting`, docs/delivery.md). In the pane
 * header the pill after the title is the button: the envelope, the count of
 * both from two, and the action word, which a narrow pane drops
 * (docs/UI_BEHAVIOR.md, Agent panes); its name counts letters and notices
 * apart. The popover fill and the border edge set it apart from a focused
 * header's secondary fill and an unfocused header's card fill in every
 * theme. It sits right above the composer, so the operator sees whether it
 * is empty before pressing; one press is one event, and the core rings as
 * its doorbell would. When they wait because the pane is too narrow, or
 * covered, for its composer to be read (`letters_reason: "unreadable"`), no
 * press can let them through: the same pill, with no action, says so on
 * hover, and widening the pane delivers them.
 */
export function PaneLetterButton({ paneId, letters, notices = 0, unreadable = false, onDeliver }: { paneId: string; letters: number; notices?: number; unreadable?: boolean; onDeliver: (paneId: string) => void }) {
  const { t } = useInterfaceTranslation();
  const total = letters + notices;
  const label = waitingLabel(t, unreadable ? "unreadable" : "deliver", letters, notices);
  if (unreadable) {
    return (
      <Hint label={label}>
        <span
          role="img"
          tabIndex={0}
          aria-label={label}
          className="flex h-(--size-sidebar-line) shrink-0 items-center gap-xs rounded-xs border border-hairline bg-secondary px-xs text-caption outline-none focus-visible:ring-1 focus-visible:ring-ring"
          data-pane-letters={letters}
          data-pane-notices={notices}
          data-pane-letters-unreadable="true"
        >
          <MailIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-subtle-foreground" />
          {total > 1 ? <span aria-hidden="true" className="font-mono text-subtle-foreground">{total}</span> : null}
          <span aria-hidden="true" className="hidden whitespace-nowrap text-subtle-foreground pane-wide:inline">
            {t("panes.letters.unreadable")}
          </span>
        </span>
      </Hint>
    );
  }
  return (
    <Hint label={label}>
      <button
        type="button"
        className="flex h-(--size-sidebar-line) shrink-0 items-center gap-xs rounded-xs border border-hairline bg-secondary px-xs text-caption outline-none hover:border-muted-foreground focus-visible:ring-1 focus-visible:ring-ring"
        data-pane-letters={letters}
        data-pane-notices={notices}
        onClick={() => onDeliver(paneId)}
      >
        <MailIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-subtle-foreground" />
        {total > 1 ? <span aria-hidden="true" className="font-mono text-subtle-foreground">{total}</span> : null}
        <span aria-hidden="true" className="hidden whitespace-nowrap text-foreground pane-wide:inline">
          {t("panes.letters.deliver")}
        </span>
      </button>
    </Hint>
  );
}

/** The pill's name: the letters alone as before, the notices alone, or both counted apart. */
function waitingLabel(t: ReturnType<typeof useInterfaceTranslation>["t"], kind: "deliver" | "unreadable", letters: number, notices: number): string {
  if (notices === 0) return t(`panes.letters.${kind}Label`, { count: letters });
  if (letters === 0) return t(`panes.letters.${kind}NoticesLabel`, { count: notices });
  return t(`panes.letters.${kind}BothLabel`, { letters, notices });
}

/**
 * The sidebar row's quiet mark for the same fact, letters or Hide's notices
 * alike: an envelope in the muted colour beside the time, with no number,
 * quieter than any status mark (`waitingWords` says which). The
 * row's own button says it to assistive technology, and clicking the row goes
 * to the pane as always.
 */
export function RowLetterMark() {
  return <MailIcon aria-hidden="true" className="pointer-events-none size-(--size-icon-sm) shrink-0 text-muted-foreground" data-agent-letters="true" />;
}

/**
 * The arrow every letter line draws before the other session: `←` for a letter it got, `→` for one it sent (operator
 * 2026-12-04). The one rule the session's rail, Desk, the phone's band and bot thread, the pane's turn card and the
 * session record draw.
 */
export const LETTER_ARROW: Record<"sent" | "received", string> = { sent: "→", received: "←" };

/**
 * The name a letter line gives its other side when the screen has nothing better: the session's name, or none, which
 * the line says as `누군가`, for a letter with no other side Hide can name and for unresolved registration or bot thread ids.
 * The core can supply a bot thread's display name directly.
 */
export function letterPeerName(peer: { name: string } | null): string | null {
  return peer?.name && letterThread(peer.name) === null && !/^agent-\d+$/u.test(peer.name) ? peer.name : null;
}

/**
 * A letter's envelope and who it is between, at the head of the letter's
 * line (PRD session-docs-and-assistant D-72): the session record's request
 * from a sender. `who` is the name, or a mention chip where the line names a
 * session; `label` is what assistive technology reads for the pair. `direction`
 * puts the arrow every letter line draws before the other session, `←` for one
 * it got and `→` for one it sent (operator 2026-12-04); none for a line that
 * names no single session (a run of letters).
 */
export function LetterTag({ who, label, direction, className }: { who: ReactNode; label: string; direction?: "sent" | "received"; className?: string }) {
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-xxs text-micro", className)} aria-label={label} data-letter-tag="true">
      <MailIcon aria-hidden="true" className="size-(--size-icon-sm) self-center" />
      {direction ? <span aria-hidden="true" data-letter-arrow="true">{LETTER_ARROW[direction]}</span> : null}
      {who}
    </span>
  );
}
