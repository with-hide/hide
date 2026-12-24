// Which keys stand over the phone's terminal, and in what order (with-hide/hide issue 3978): the keys there now, each moved or taken
// off once pressed, the ones that can be added, and one made of Ctrl, Alt or ⇧ with a character. A choice applies at once and
// stays on this phone.

import { useState } from "react";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "../components/ui/sheet";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { GAP, KEY, KeyFace, KeyRow } from "./KeyFace";
import { chooseKeys, keyLabel, keyName, MAX_KEYS, MODIFIERS, movedKey, OFFERED_KEYS, ROW, typedKey, useTerminalKeys, withHeld, type Modifier } from "./terminalKeys";

const ROWS = cn("flex flex-wrap", GAP);
const inRows = (keys: readonly string[]) => Array.from({ length: Math.ceil(keys.length / ROW) }, (_, at) => keys.slice(at * ROW, (at + 1) * ROW));
/** A key in the sheet, narrower than on the rows where the sheet's inset leaves a small phone less room. */
const CELL = cn(KEY, "min-w-[calc(var(--size-touch-target)-var(--spacing-xs))] px-xxs");
const HEAD = "pt-lg pb-sm text-body text-muted-foreground";

/** `chosen` is the key it was opened on and the one the moves are for; null closes it. */
export function KeyChooser({ chosen, onChoose }: { chosen: string | null; onChoose: (key: string | null) => void }) {
  const { t } = useInterfaceTranslation();
  const keys = useTerminalKeys((s) => s.keys);
  const [held, setHeld] = useState<readonly Modifier[]>(["ctrl"]);
  const [typed, setTyped] = useState("");
  const full = keys.length >= MAX_KEYS;
  const picked = chosen !== null && keys.includes(chosen) ? chosen : null;
  const made = typed === "" || held.length === 0 ? null : withHeld(held, typed);
  const add = (key: string) => { chooseKeys([...keys, key]); onChoose(key); };
  const move = (by: -1 | 1) => { if (picked) chooseKeys(movedKey(keys, picked, by)); };
  const remove = () => {
    if (!picked) return;
    const at = keys.indexOf(picked);
    const left = keys.filter((key) => key !== picked);
    chooseKeys(left);
    onChoose(left[Math.min(at, left.length - 1)]!);
  };
  return (
    <Sheet open={chosen !== null} onOpenChange={(open) => { if (!open) onChoose(null); }}>
      <SheetContent side="bottom" data-phone-key-chooser={picked ?? ""} onOpenAutoFocus={(event) => event.preventDefault()}>
        <SheetHeader>
          <SheetTitle>{t("mobile.keys.title")}</SheetTitle>
          <Button variant="text" size="inline" className="-my-sm min-h-(--size-touch-target) text-body" data-phone-keys-reset="true" onClick={() => chooseKeys(null)}>{t("mobile.keys.reset")}</Button>
        </SheetHeader>
        <SheetDescription className="sr-only">{t("mobile.keys.description")}</SheetDescription>
        <p className="pb-sm text-body text-muted-foreground">{t("mobile.keys.now")}</p>
        <div className={cn("flex flex-col", GAP)} role="group" aria-label={t("mobile.keys.now")} data-phone-keys-now={keys.length}>
          {inRows(keys).map((row) => <div key={row[0]} className={ROWS}><KeyRow>{row.map((key) => <Button key={key} variant={key === picked ? "tint" : "secondary"} aria-label={keyName(key, t)} aria-pressed={key === picked} className={CELL} data-phone-chosen-key={key} onClick={() => onChoose(key)}><KeyFace name={key} /></Button>)}</KeyRow></div>)}
        </div>
        {/* Three alike, the last on a line of its own once their words no longer fit side by side. */}
        <div className={cn(ROWS, "pt-sm")}>
          <Button variant="outline" className="h-(--size-touch-target) min-w-max grow basis-[30%] bg-transparent px-xs text-body font-normal" disabled={!picked || keys[0] === picked} data-phone-key-move="forward" onClick={() => move(-1)}>{t("mobile.keys.forward")}</Button>
          <Button variant="outline" className="h-(--size-touch-target) min-w-max grow basis-[30%] bg-transparent px-xs text-body font-normal" disabled={!picked || keys.at(-1) === picked} data-phone-key-move="back" onClick={() => move(1)}>{t("mobile.keys.back")}</Button>
          {/* The last key stays: holding one is the way back here. */}
          <Button variant="outline" className="h-(--size-touch-target) min-w-max grow basis-[30%] bg-transparent px-xs text-body font-normal" disabled={!picked || keys.length === 1} data-phone-key-remove="true" onClick={remove}>{t("mobile.keys.remove")}</Button>
        </div>
        <p className={HEAD}>{t("mobile.keys.more")}</p>
        <div className={cn("flex flex-col", GAP)} role="group" aria-label={t("mobile.keys.more")}>
          {inRows(OFFERED_KEYS.filter((key) => !keys.includes(key))).map((row) => <div key={row[0]} className={ROWS}><KeyRow>{row.map((key) => <Button key={key} variant="secondary" aria-label={keyName(key, t)} disabled={full} className={CELL} data-phone-offered-key={key} onClick={() => add(key)}><KeyFace name={key} /></Button>)}</KeyRow></div>)}
        </div>
        <p className={HEAD}>{t("mobile.keys.make")}</p>
        <form className={ROWS} onSubmit={(event) => { event.preventDefault(); if (made && !keys.includes(made) && !full) { add(made); setTyped(""); } }}>
          <KeyRow>
          {MODIFIERS.map((one) => <Button key={one} type="button" variant={held.includes(one) ? "tint" : "secondary"} aria-label={keyName(one, t)} aria-pressed={held.includes(one)} className={CELL} data-phone-make-held={one} onClick={() => setHeld(held.includes(one) ? held.filter((kept) => kept !== one) : [...held, one])}><KeyFace name={one} /></Button>)}
          {/* It asks its row for a finger's width, never for the widest letter of the font, which some systems give a field of one character. */}
          <Input size={1} value={typed} aria-label={t("mobile.keys.character")} autoCapitalize="none" autoComplete="off" autoCorrect="off" className="h-(--size-mobile-key) w-(--size-touch-target) min-w-full px-none text-center text-title" data-phone-make-key="true" onChange={(event) => { const key = typedKey(typed, event.target.value); setTyped(key?.length === 1 ? key.toUpperCase() : ""); }} />
          <Button type="submit" className="col-span-2 h-(--size-mobile-key) px-xs text-body" disabled={!made || full || keys.includes(made)} data-phone-make-add="true">{made ? t("mobile.keys.add", { key: keyLabel(made) }) : t("mobile.keys.addNone")}</Button>
          </KeyRow>
        </form>
      </SheetContent>
    </Sheet>
  );
}
