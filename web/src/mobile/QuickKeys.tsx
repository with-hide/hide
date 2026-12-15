// The keys over the terminal's reply (with-hide/hide issue 3978). A computer whose hello says `terminal_keys` gets two rows: the arrows,
// which `✥` folds and unfolds, over Esc, Tab, ⇧Tab, Ctrl-C, `✥` and Enter. One before it gets the five keys it takes, as before.
// Every key is a plain tap that sends one key press; `✥` sends nothing.

import { MoveIcon } from "lucide-react";
import { useId } from "react";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { toggleArrowRow, useArrowRow } from "./arrowRow";
import { sendKey } from "./connection";
import { QUICK_KEY, type QuickKey } from "./protocol";
import { MAX_WAITING_KEYS, usePhone } from "./store";

/** What a computer before `terminal_keys` takes. */
const FIRST_KEYS: readonly QuickKey[] = ["enter", "escape", "up", "down", "ctrl_c"];
const ARROWS: readonly QuickKey[] = ["left", "up", "down", "right"];

const GAP = "gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]";
/** A key on the two rows: at least a touch target wide and as wide as its word, whose size lets six stand side by side on a 320 px phone. */
const KEY = "h-(--size-mobile-key) min-w-(--size-touch-target) touch-manipulation rounded-lg px-none font-mono text-micro font-normal active:fill-hovered";
/**
 * Half of the lower row. Its columns are equal until a word needs more, and the halves stand one under the other once their words
 * no longer fit side by side, as on a narrow phone with larger text, so no word is cut and no key gets too small to press.
 */
const HALF = cn("grid flex-1 grid-cols-[repeat(3,minmax(max-content,1fr))]", GAP);

function Key({ name, disabled, className }: { name: QuickKey; disabled: boolean; className: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="secondary" aria-label={t(QUICK_KEY[name].name)} disabled={disabled} data-phone-key={name} className={className} onClick={() => sendKey(name)}>
      {QUICK_KEY[name].label}
    </Button>
  );
}

/** `disabled` is the reply bar's own: the pane is gone or asleep, or the computer is not connected. */
export function QuickKeys({ disabled }: { disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const takesMore = usePhone((s) => s.terminalKeys);
  // A key on its way holds no other back: the next ones wait behind it, until as many wait as may. Anything else on its way, and a ■ that waits, does.
  const held = usePhone((s) => (s.pendingInput !== null && s.pendingInput.kind !== "key") || s.stopWaits || s.waitingKeys.length >= MAX_WAITING_KEYS);
  const open = useArrowRow((s) => s.open);
  const arrows = useId();
  const off = disabled || held;
  if (!takesMore) {
    return (
      <div className="grid grid-cols-5 gap-sm" role="group" aria-label={t("mobile.quickKeys")}>
        {FIRST_KEYS.map((name) => <Key key={name} name={name} disabled={off} className="h-(--size-touch-target) min-w-0 rounded-md px-xs font-mono text-body" />)}
      </div>
    );
  }
  return (
    <div className={cn("-mx-sm flex flex-col", GAP)} role="group" aria-label={t("mobile.quickKeys")}>
      <div id={arrows} hidden={!open} className={cn("grid grid-cols-4", GAP)} data-phone-arrow-row={open ? "open" : "closed"}>
        {ARROWS.map((name) => <Key key={name} name={name} disabled={off} className={cn(KEY, "text-(length:--size-icon-lg)")} />)}
      </div>
      <div className={cn("flex flex-wrap", GAP)}>
        <div className={HALF}>
          <Key name="escape" disabled={off} className={KEY} />
          <Key name="tab" disabled={off} className={KEY} />
          <Key name="shift_tab" disabled={off} className={KEY} />
        </div>
        <div className={HALF}>
          <Key name="ctrl_c" disabled={off} className={KEY} />
          <Button variant={open ? "tint" : "secondary"} aria-label={t("mobile.key.arrows")} aria-expanded={open} aria-controls={arrows} data-phone-arrows="true" className={KEY} onClick={toggleArrowRow}>
            <MoveIcon aria-hidden="true" className="size-(--size-control-sm)" />
          </Button>
          <Key name="enter" disabled={off} className={KEY} />
        </div>
      </div>
    </div>
  );
}
