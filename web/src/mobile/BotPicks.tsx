// The phone box's `@` bots (PRD bot-to-bot-talk 3): while the words end in an `@` word, the bots the desktop's `@` menu
// offers in that place (`mentionBots`) stand over the box, each a finger's height, its face, name and role's first
// sentence, a third one a thread cannot take dimmed with why. A press writes `@<name>` and keeps the bot by its id, which
// the send carries (`pickedBots`); the words are only drawn.

import { mentionBots, type MentionPlace } from "../botTalk";
import { BotFace } from "../components/bot-mark";
import { RowButton } from "../components/ui/row-button";
import { mentionAt } from "../deskComposer";
import { useInterfaceTranslation } from "../i18n/translator";
import { deskRowOf } from "./botDesk";
import type { BotBox } from "./botThreads";
import { heldRow, setBotDraft, usePhone, type BotDraft } from "./store";

/** Where box `box` writes, as the `@` list reads it: a room's conversation, or a thread the phone holds; none for any other box. */
function usePlace(box: BotBox): MentionPlace | null {
  // The thread's newest row the phone holds, its frame's before a page's, as its page reads it (`BotThread`).
  const row = usePhone((s) => (box.kind !== "reply" ? null : (s.bots?.rows.find((one) => one.number === box.thread) ?? [s.botPage, s.botTalk].find((page) => page?.thread === box.thread)?.page?.row ?? heldRow(s, box.thread))));
  if (box.kind === "talk") return { room: box.bot };
  return row ? { row: deskRowOf(row) } : null;
}

export function BotPicks({ box, boxKey, draft }: { box: BotBox; boxKey: string; draft: BotDraft | undefined }) {
  const { t } = useInterfaceTranslation();
  const talks = usePhone((s) => s.botTalks);
  const frame = usePhone((s) => s.bots);
  const place = usePlace(box);
  const text = draft?.text ?? "";
  const at = mentionAt(text, text.length);
  const rows = at && place && frame && talks ? mentionBots({ bots: frame.bots, bot_talk: true }, place, at.query) : [];
  if (!at || rows.length === 0) return null;
  const pick = (id: string, name: string) => {
    const words = `${text.slice(0, at.start)}@${name} `;
    const picked = draft?.bots ?? [];
    setBotDraft(boxKey, { text: words, bots: picked.some((one) => one.id === id) ? picked : [...picked, { kind: "bot", id, name }] });
  };
  return (
    <div role="listbox" aria-label={t("botTalk.menu.group")} className="mb-sm flex min-w-0 flex-col rounded-xl border border-border bg-popover py-xs shadow-overlay" data-phone-bot-picks={rows.length}>
      {rows.map(({ bot, dimmed }) => (
        <RowButton key={bot.id} role="option" aria-selected={false} disabled={dimmed} className="min-h-(--size-touch-target) gap-sm px-md" onClick={() => pick(bot.id, bot.name)} data-phone-bot-pick={bot.id}>
          <BotFace bot={{ default: bot.default, name: bot.name, look: bot.look, photo: null }} size="line" />
          <span className="shrink-0 text-body font-medium">{bot.name}</span>
          <span className="min-w-0 flex-1 truncate text-right text-caption text-muted-foreground">{dimmed ? t("botTalk.menu.full") : (bot.role ?? "")}</span>
        </RowButton>
      ))}
    </div>
  );
}
