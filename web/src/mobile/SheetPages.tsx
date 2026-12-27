// A phone sheet that turns to a page of its own and back: the words slide out to the left as the page comes in from the right,
// inside the one sheet, so no sheet stands on a sheet. The start sheet turns to its lists and to who starts, a pull request's
// hand-over to who starts alone.

import { createContext, useContext, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { ChevronLeftIcon } from "lucide-react";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";

/** Whether the page is the side shown: one turned back stays drawn as it slides out, and is no longer what there is to go back from. */
const OnPage = createContext(false);

/** `words` is the sheet's own side and `page` what it turned to, each given the turn it makes. */
export function SheetPages<P extends string>({ field, words, page }: { /** The field that takes the keyboard again as the page turns back. */ field?: RefObject<HTMLElement | null>; words: (turn: (page: P) => void) => ReactNode; page: (page: P, back: () => void) => ReactNode }) {
  const [side, setSide] = useState<P | null>(null);
  // The page keeps being drawn while the sheet slides back from it, and each turn to one starts it over.
  const [shown, setShown] = useState<{ page: P; turn: number } | null>(null);
  const first = useRef<HTMLDivElement>(null);
  const second = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);
  // The sheet is as tall as the side it shows, and moves between the two heights as it slides.
  useLayoutEffect(() => {
    const at = (side ? second : first).current!;
    const fit = () => { box.current!.style.height = `${at.offsetHeight}px`; };
    fit();
    const watch = new ResizeObserver(fit);
    watch.observe(at);
    return () => watch.disconnect();
  }, [side]);
  // Turned back, the words can take the keyboard again, inside the press that turned them.
  const turned = shown !== null;
  useLayoutEffect(() => {
    if (turned && side === null) field?.current?.focus({ preventScroll: true });
  }, [turned, side, field]);
  const turn = (next: P) => {
    setShown((was) => ({ page: next, turn: (was?.turn ?? 0) + 1 }));
    setSide(next);
  };
  return (
    <div ref={box} className="phone-slide" data-phone-sheet-side={side ? "page" : "words"}>
      <div ref={first} inert={side !== null} className="phone-slide-words flex flex-col gap-xs">{words(turn)}</div>
      <div ref={second} inert={side === null} className="phone-slide-page flex flex-col">
        {shown ? <OnPage.Provider key={shown.turn} value={side !== null}>{page(shown.page, () => setSide(null))}</OnPage.Provider> : null}
      </div>
    </div>
  );
}

/** A page's head: the way back, which the app's own back presses while the page is shown (`data-phone-back`), and its name. */
export function SheetPageHead({ title, onBack }: { title: string; onBack: () => void }) {
  const { t } = useInterfaceTranslation();
  const on = useContext(OnPage);
  return (
    <div className="flex shrink-0 items-center gap-xs">
      <Button variant="ghost" size="icon" aria-label={t("common.back")} className="-ml-sm size-(--size-touch-target) text-foreground" onClick={onBack} data-phone-sheet-back="true" data-phone-back={on ? "sheet-page" : undefined}>
        <ChevronLeftIcon aria-hidden="true" className="size-(--size-icon-lg)" />
      </Button>
      <h2 className="text-headline font-semibold text-foreground">{title}</h2>
    </div>
  );
}
