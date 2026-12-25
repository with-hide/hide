// The translator alone, which reads no shell state: the phone's strip draws with these words too.
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import type { ThreadLeftover } from "../../snapshot";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import type { BoxFold } from "./thread-asks";

/**
 * Words left in the terminal's input, standing over the input box of a session's conversation beside Desk, in a
 * pane's conversation mode and on the phone alike (`docs/delivery.md`, Words left in the terminal's input): one line,
 * `터미널 입력칸에 남은 말 · <the words>`, or after a send the core refused for them `터미널 입력칸에 남은 말이 있어 안
 * 보냈어요 · <the words>`, with `그대로 보내기` (one Enter where the terminal holds them) and `터미널에서 고치기` (the
 * pane's terminal). Hide never erases or moves the words; the strip only says where they are. The words are the
 * core's, read from the terminal's screen; `disabled` holds `그대로 보내기` while another send is on its way.
 */
export function LeftoverStrip({ leftover, disabled = false, dimmed = false, touch = false, fold, onSend, onTerminal }: {
  leftover: ThreadLeftover;
  disabled?: boolean;
  dimmed?: boolean;
  /** The phone's: each press is a touch target tall. */
  touch?: boolean;
  /** Under the phone's keyboard the strip is one line, whose press opens it again. */
  fold?: BoxFold;
  onSend: () => void;
  onTerminal?: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const head = t(leftover.refused ? "desk.leftover.refused" : "desk.leftover.held");
  // The terminal draws a wrapped line as two; the strip joins them, and wraps to two lines of its own before it cuts the words.
  const words = leftover.text.replace(/\s*\n\s*/g, " ");
  const folded = fold?.folded ?? false;
  const press = cn("shrink-0 text-caption", folded && "relative", touch && "min-h-(--size-touch-target)");
  return (
    <section
      aria-label={head}
      className={cn("flex min-w-0 items-center gap-x-sm rounded-xl bg-secondary px-md py-xs text-caption", folded ? "relative" : touch && "flex-wrap", dimmed && "opacity-(--opacity-dimmed)")}
      data-leftover-strip={leftover.refused ? "refused" : "held"}
      onMouseDown={fold ? (event) => event.preventDefault() : undefined}
    >
      {folded && fold ? <RowOverlayButton className="rounded-xl" aria-label={`${head} · ${words}`} aria-expanded={false} onClick={fold.onUnfold} data-tray-unfold="true" /> : null}
      {/* The phone's narrow strip gives the words their own row, the presses under them. */}
      <span className={cn("min-w-0 flex-1 text-subtle-foreground", folded ? "pointer-events-none relative truncate" : "line-clamp-2 break-words", touch && !folded && "basis-full pt-xs")} title={leftover.text}>
        {head} · <span className="font-semibold text-foreground" data-leftover-words="true">{words}</span>
      </span>
      <Button variant="text" size="inline" className={cn(press, touch && "ml-auto")} disabled={disabled} onClick={onSend} data-leftover-send="true">
        {t("desk.leftover.send")}
      </Button>
      {onTerminal && !folded ? (
        <Button variant="text" size="inline" className={press} onClick={onTerminal} data-leftover-terminal="true">
          {t("desk.leftover.terminal")}
        </Button>
      ) : null}
    </section>
  );
}
