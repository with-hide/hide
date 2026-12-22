// The keys over the terminal's reply (with-hide/hide issue 3978): the ones this phone was given (`terminalKeys.ts`), six to a row, in
// their order. A key held opens the choice of them (`KeyChooser`). ✥ folds every row but its own; Ctrl, Alt and ⇧ hold for the next
// key, on the rows or typed in the reply; every other key is a plain tap that sends one press. A computer before `terminal_chords`
// is shown the keys it takes, and one before `terminal_keys` its five.

import { useEffect, useId, useState, type MouseEvent } from "react";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { useLongPress } from "../lib/useLongPress";
import { cn } from "../lib/utils";
import { toggleArrowRow, useArrowRow } from "./arrowRow";
import { sendKey } from "./connection";
import { KeyChooser } from "./KeyChooser";
import { KEY, KeyFace } from "./KeyFace";
import { ARROWS, FIRST_KEYS, holdKey, keyLabel, keyName, keyRows, letGo, MODIFIERS, useTerminalKeys, withHeld, type Modifier } from "./terminalKeys";
import { MAX_WAITING_KEYS, usePhone } from "./store";

const GAP = "gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]";
/**
 * Half of a row of more than four. Its columns are equal until a word needs more, and the halves stand one under the other once
 * their words no longer fit side by side, as on a narrow phone with larger text, so no word is cut and no key gets too small to press.
 */
const HALF = cn("grid flex-1 grid-cols-[repeat(3,minmax(max-content,1fr))]", GAP);
const SHORT = cn("grid flex-1 auto-cols-fr grid-flow-col", GAP);

const modifier = (key: string): key is Modifier => (MODIFIERS as readonly string[]).includes(key);
const reply = () => document.querySelector<HTMLElement>("[data-phone-reply]");
/** A key takes no focus, so the phone's keyboard stays up under it. */
const keepFocus = (event: MouseEvent) => event.preventDefault();

function Key({ name, disabled, rows, open, onChoose }: { name: string; disabled: boolean; /** The rows ✥ folds. */ rows: string; open: boolean; /** Held; null where the keys are not this phone's to choose. */ onChoose: ((key: string) => void) | null }) {
  const { t } = useInterfaceTranslation();
  const held = useTerminalKeys((s) => s.held);
  const hold = useLongPress(onChoose ? () => onChoose(name) : null);
  const face = <KeyFace name={name} />;
  if (name === ARROWS) {
    return <Button variant={open ? "tint" : "secondary"} aria-label={keyName(name, t)} aria-expanded={open} aria-controls={rows} data-phone-arrows="true" className={KEY} onMouseDown={keepFocus} onClick={toggleArrowRow} {...hold}>{face}</Button>;
  }
  if (modifier(name)) {
    const on = held.includes(name);
    // Held, the next key is most often a letter, which only the phone's keyboard has.
    const press = () => { holdKey(name); if (!on) reply()?.focus(); };
    return <Button variant={on ? "tint" : "secondary"} aria-label={keyName(name, t)} aria-pressed={on} disabled={disabled} data-phone-key={name} className={KEY} onMouseDown={keepFocus} onClick={press} {...hold}>{face}</Button>;
  }
  const press = () => {
    const sent = withHeld(useTerminalKeys.getState().held, name);
    if (sent === null) return;
    letGo();
    sendKey(sent);
  };
  return <Button variant="secondary" aria-label={keyName(name, t)} disabled={disabled || withHeld(held, name) === null} data-phone-key={name} className={KEY} onMouseDown={keepFocus} onClick={press} {...hold}>{face}</Button>;
}

/** `disabled` is the reply bar's own: the pane is gone or asleep, or the computer is not connected. */
export function QuickKeys({ disabled }: { disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const takesMore = usePhone((s) => s.terminalKeys);
  const chords = usePhone((s) => s.terminalChords);
  const keys = useTerminalKeys((s) => s.keys);
  // A key on its way holds no other back: the next ones wait behind it, until as many wait as may. Anything else on its way, and a ■ that waits, does.
  const held = usePhone((s) => (s.pendingInput !== null && s.pendingInput.kind !== "key") || s.stopWaits || s.waitingKeys.length >= MAX_WAITING_KEYS);
  const open = useArrowRow((s) => s.open);
  const [choosing, setChoosing] = useState<string | null>(null);
  const folds = useId();
  const off = disabled || held;
  // A modifier holds for the terminal it was pressed over.
  useEffect(() => letGo, []);
  if (!takesMore) {
    return (
      <div className="grid grid-cols-5 gap-sm" role="group" aria-label={t("mobile.quickKeys")}>
        {FIRST_KEYS.map((name) => <Button key={name} variant="secondary" aria-label={keyName(name, t)} disabled={off} data-phone-key={name} className="h-(--size-touch-target) min-w-0 touch-manipulation rounded-md px-xs font-mono text-body font-normal active:fill-hovered" onClick={() => sendKey(name)}>{keyLabel(name)}</Button>)}
      </div>
    );
  }
  const rows = keyRows(keys, chords);
  const own = rows.findIndex((row) => row.includes(ARROWS));
  const id = (at: number) => `${folds}-${at}`;
  const folded = rows.flatMap((_, at) => (at === own ? [] : [id(at)])).join(" ");
  const draw = (name: string) => <Key key={name} name={name} disabled={off} rows={folded} open={open} onChoose={chords ? setChoosing : null} />;
  return (
    <div className={cn("-mx-sm flex flex-col", GAP)} role="group" aria-label={t("mobile.quickKeys")}>
      {rows.map((row, at) => {
        const foldable = own >= 0 && at !== own;
        return (
          <div key={at} id={id(at)} hidden={foldable && !open} className={cn("flex flex-wrap", GAP)} data-phone-arrow-row={foldable ? (open ? "open" : "closed") : undefined}>
            {row.length > 4 ? <><div className={HALF}>{row.slice(0, 3).map(draw)}</div><div className={HALF}>{row.slice(3).map(draw)}</div></> : <div className={SHORT}>{row.map(draw)}</div>}
          </div>
        );
      })}
      {chords ? <KeyChooser chosen={choosing} onChoose={setChoosing} /> : null}
    </div>
  );
}
