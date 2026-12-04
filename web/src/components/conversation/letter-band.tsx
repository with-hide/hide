// A letter in a conversation (mockup v3 section 5): one blue band of the same shape whether the session sent it or
// received it, only the arrow telling which. Pressing the band opens the whole letter in place and folds it again;
// only the other session's name opens that session, and the screen hands that name in.

import { ChevronDownIcon, ChevronUpIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { RowOverlayButton } from "../ui/row-button";
import type { Letter } from "./rows";
import { LETTER_ARROW, letterPeerName } from "../letter-mark";

/** The word a letter's kind is said in, wherever the letter is drawn (요청, 답장, 보고, 진행, 막힘, 감시; 편지 for one with no kind). */
export const LETTER_KIND_WORD = {
  request: "conversation.letter.kind.request",
  reply: "conversation.letter.kind.reply",
  report: "conversation.letter.kind.report",
  progress: "conversation.letter.kind.progress",
  block: "conversation.letter.kind.block",
  watch: "conversation.letter.kind.watch",
} as const;

/**
 * A letter's band: → when this session sent it, ← when it received it, then the other session's name (`name`, the
 * screen's own chip, else the name the record wrote, else `누군가` for a letter whose other side Hide cannot name, never
 * an empty slot; none when `name` is `false`, the screen's word that the message the band stands in is already its sender's, so the
 * writer is not read twice; operator 2026-12-04), the kind's word (요청, 답장, 보고, 진행, 막힘; 편지 for one with no
 * kind), its first line while folded, and a chevron. Open, the band holds the whole letter under its head, words a
 * reader can select. The band spans the column it stands in: a message's body column on the desktop, from the words'
 * left edge (operator 2026-12-04), the phone's row as its caller bleeds it (`className`). `trail` is a
 * screen's own word at the band's end, before the chevron (Desk's `읽음`/`안 읽음` on a letter it sent).
 */
export function LetterBand({ letter, open, onToggle, name, trail, className }: { letter: Letter; open: boolean; onToggle: () => void; name?: ReactNode | false; trail?: ReactNode; className?: string }) {
  const { t } = useInterfaceTranslation();
  const peer = letterPeerName(letter.peer) ?? t("conversation.letter.someone");
  const shown = name === false ? null : (name ?? peer);
  const Chevron = open ? ChevronUpIcon : ChevronDownIcon;
  return (
    <div className={cn("relative bg-terminal-letter-band px-md py-xs text-body text-terminal-letter-text", className)} data-conversation-letter={letter.direction} data-letter-kind={letter.kind ?? "letter"} data-letter-open={open ? "true" : undefined}>
      <RowOverlayButton className="rounded-none" aria-label={t(letter.direction === "sent" ? "conversation.letter.sent" : "conversation.letter.received", { name: peer })} aria-expanded={open} onClick={onToggle} />
      <div className="pointer-events-none relative flex min-w-0 items-center gap-sm">
        <span aria-hidden="true" className="w-(--size-icon) shrink-0 text-center font-bold">{LETTER_ARROW[letter.direction]}</span>
        {shown ? <span className="pointer-events-auto min-w-0 max-w-2/5 shrink-0 truncate font-semibold" data-letter-peer="true">{shown}</span> : null}
        <span className="shrink-0 rounded-xs border border-terminal-letter-text/40 px-xs text-micro">{t(letter.kind ? LETTER_KIND_WORD[letter.kind] : "conversation.letter.kind.letter")}</span>
        <span className="min-w-0 flex-1 truncate opacity-(--opacity-secondary)">{open ? null : letter.first}</span>
        {trail ? <span className="shrink-0 text-micro opacity-(--opacity-secondary)" data-letter-trail="true">{trail}</span> : null}
        <Chevron aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      </div>
      {open ? <p className="relative mt-xs whitespace-pre-wrap break-keep pl-[calc(var(--size-icon)+var(--spacing-sm))] leading-relaxed [overflow-wrap:anywhere]" data-letter-text="true">{letter.text}</p> : null}
    </div>
  );
}
