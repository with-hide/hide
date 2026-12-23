// The phone's find bar, over the conversation it finds in: the desktop's (`FindBarView`) at a finger's size, its count inside the
// field. The keyboard's search finds, and goes away so the words found can be read; ⌃ goes to older words and ⌄ to newer, as there.

import { ChevronDownIcon, ChevronUpIcon, SearchIcon, XIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";

const PRESS = "size-(--size-touch-target) text-muted-foreground";

/** The keyboard is up for the find's field: what stands over the box below steps aside, as it does while the box is written in. */
export const useFindWriting = create(() => false);

/** The way to it and out of it, at the right of the conversation's head. */
export function FindButton({ open, onPress, last = true }: { open: boolean; onPress: () => void; /** Nothing stands after it, so its sign ends at the page's inset. */ last?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="ghost" size="icon" className={cn("size-(--size-touch-target) text-foreground", last && "-mr-sm")} aria-label={t("shell.findInConversation")} aria-expanded={open} data-phone-find-open={open} onClick={onPress}>
      <SearchIcon aria-hidden="true" className="size-(--size-icon-lg)" />
    </Button>
  );
}

/** `count` says what the bar counts for a term (`threadFindCount`); `onStep` searches it, or goes to the next older hit (`1`) or newer. */
export function FindBar({ count, onStep, onClose }: { count: (term: string) => string; onStep: (term: string, by: -1 | 1) => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const [term, setTerm] = useState("");
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    field.current?.focus();
    useFindWriting.setState(document.activeElement === field.current, true);
    // Closed while it is written in, the field goes without a word of its blur.
    return () => useFindWriting.setState(false, true);
  }, []);
  const step = (by: -1 | 1) => { if (term.trim() !== "") onStep(term, by); };
  const said = count(term);
  return (
    <form className="flex shrink-0 items-center border-b border-border bg-card py-xs pr-xs pl-lg" data-phone-find="true" onSubmit={(event) => { event.preventDefault(); field.current?.blur(); step(1); }}>
      {/* The frame is the field, as the reply's is (`Composer`), so the count stands beside the words and never over them. */}
      <div className="mr-xs flex h-(--size-touch-target) min-w-0 flex-1 items-center gap-sm rounded-md border border-border bg-input px-md">
        <SearchIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
        <Input ref={field} value={term} placeholder={t("shell.findInConversation")} aria-label={t("shell.findInConversation")} enterKeyHint="search" autoComplete="off" autoCorrect="off" autoCapitalize="none"
          className="h-full flex-1 rounded-none border-none bg-transparent px-none text-title focus-visible:ring-0" data-phone-find-term="true" onFocus={() => useFindWriting.setState(true, true)} onBlur={() => useFindWriting.setState(false, true)} onChange={(event) => setTerm(event.target.value)} />
        {said ? <span role="status" className="max-w-1/2 shrink-0 truncate text-body tabular-nums text-muted-foreground" data-phone-find-count={said}>{said}</span> : null}
      </div>
      <Button type="button" variant="ghost" size="icon" className={PRESS} aria-label={t("shell.previousMatch")} data-phone-find-step="older" onClick={() => step(1)}><ChevronUpIcon className="size-(--size-icon-lg)" /></Button>
      <Button type="button" variant="ghost" size="icon" className={PRESS} aria-label={t("shell.nextMatch")} data-phone-find-step="newer" onClick={() => step(-1)}><ChevronDownIcon className="size-(--size-icon-lg)" /></Button>
      <Button type="button" variant="ghost" size="icon" className={PRESS} aria-label={t("shell.closeFind")} data-phone-find-close="true" onClick={onClose}><XIcon className="size-(--size-icon-lg)" /></Button>
    </form>
  );
}
