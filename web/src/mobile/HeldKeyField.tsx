// Where the character that goes with a held Ctrl, Alt or ⇧ is typed: an empty field of its own over the reply's words. Typed among
// the words, a Korean keyboard would join it to the last syllable there, which is then neither the key nor the words. It stands
// there unseen while nothing is held, so the focus moves to it and back within one press and the phone's keyboard stays up.

import { useLayoutEffect, useRef } from "react";
import { Textarea } from "../components/ui/textarea";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { sendKey } from "./connection";
import { keyLabel, letGo, typedKey, useTerminalKeys, withHeld } from "./terminalKeys";

const reply = () => document.querySelector<HTMLElement>("[data-phone-reply]");
/** Puts the keyboard's next character where a held key takes it. */
export const focusHeldKey = (): void => document.querySelector<HTMLElement>("[data-phone-held-key]")?.focus();

/** `className` is the reply field's own look; `onFocus` and `onBlur` are the reply's, for which this is the same field. */
export function HeldKeyField({ className, off, onFocus, onBlur }: { className: string; /** Nobody is there to press a key for. */ off: boolean; onFocus: () => void; onBlur: () => void }) {
  const { t } = useInterfaceTranslation();
  const held = useTerminalKeys((s) => s.held);
  const holding = off ? undefined : held.at(-1);
  const field = useRef<HTMLTextAreaElement>(null);
  // Let go, or gone with the terminal, the words have the cursor again where it was. A reply switched off takes none, and what is
  // typed must not go on into a field no one sees.
  useLayoutEffect(() => {
    if (holding || document.activeElement !== field.current) return;
    reply()?.focus();
    if (document.activeElement === field.current) field.current?.blur();
  }, [holding]);
  useLayoutEffect(() => {
    const own = field.current;
    return () => { if (document.activeElement === own) reply()?.focus(); };
  }, []);
  const press = (typed: string) => {
    // Several at once are pasted, dictated or a suggested word, no key of which was pressed.
    const key = [...typed].length === 1 ? typedKey("", typed) : null;
    const sent = key === null ? null : withHeld(useTerminalKeys.getState().held, key);
    // One that cannot go now, or that no terminal has, leaves the modifier held.
    if (holding && sent !== null && sendKey(sent)) letGo();
  };
  const hint = holding ? t(`mobile.keys.with.${holding}`, { before: held.slice(0, -1).map((one) => `${keyLabel(one)}+`).join("") }) : "";
  return (
    <Textarea
      ref={field}
      bare
      rows={1}
      value=""
      onChange={(event) => press(event.target.value)}
      onFocus={onFocus}
      onBlur={onBlur}
      placeholder={hint}
      aria-label={hint}
      aria-hidden={!holding}
      tabIndex={holding ? 0 : -1}
      // The reply's own, so the phone's keyboard is not drawn anew, or in another language, as the focus moves.
      enterKeyHint="enter"
      autoComplete="off"
      data-phone-held-key={holding ?? ""}
      className={cn(className, "absolute inset-0", !holding && "pointer-events-none opacity-0")}
    />
  );
}
