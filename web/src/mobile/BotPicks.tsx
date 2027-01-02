// The phone box's `@` bots (PRD bot-to-bot-talk 3): while the words end in an `@` word, the bots the desktop's `@` menu
// offers in that place (`mentionBots`) stand over the box, each a finger's height, its face, name and role's first
// sentence, a bot of another device with that device's name first, one that cannot be called dimmed with why; past three, the first three under a line whose
// `n개 모두 보기` opens the rest, as the desktop's group does. A press writes `@<name>` and keeps the bot by its id, which
// the send carries (`pickedBots`); the words are only drawn.

import { useMemo, useState } from "react";
import { mentionBots, mentionBotWords, takesWords, type MentionDesk, type MentionPlace } from "../botTalk";
import { BotFace } from "../components/bot-mark";
import { Button } from "../components/ui/button";
import { RowButton } from "../components/ui/row-button";
import { useTalkNames } from "../components/desk/bot-talk";
import { mentionAt, mentionGroup } from "../deskComposer";
import { useInterfaceTranslation } from "../i18n/translator";
import { deskRowOf } from "./botDesk";
import { pickedBots, type BotBox } from "./botThreads";
import { heldRow, setBotDraft, usePhone, type BotDraft } from "./store";

/** Where box `box` writes, as the `@` list reads it: a room's conversation, or a thread the phone holds; none for any other box. */
function usePlace(box: BotBox): MentionPlace | null {
  // The thread's newest row the phone holds, its frame's before a page's, as its page reads it (`BotThread`).
  const row = usePhone((s) => (box.kind !== "reply" ? null : (s.bots?.rows.find((one) => one.number === box.thread) ?? [s.botPage, s.botTalk].find((page) => page?.thread === box.thread)?.page?.row ?? heldRow(s, box.thread))));
  if (box.kind === "talk") return { room: box.bot };
  return row ? { row: deskRowOf(row) } : null;
}

/** What the `@` list and the line under the box read of the open computer's bots; null before it listed them, and from one that takes no `@` of a bot. */
function useDesk(): MentionDesk {
  const talks = usePhone((s) => s.botTalks);
  const frame = usePhone((s) => s.bots);
  const most = usePhone((s) => s.threadBots);
  return useMemo(() => (talks && frame ? { bots: frame.bots, device_bots: frame.device_bots, bot_talk: true, ...(most === undefined ? {} : { thread_bots: most }) } : null), [talks, frame, most]);
}

/** Who takes the message box `box` holds, once its words name a bot with `@`, as the desktop's says it under its box (`takesWords`); null while they name none. */
export function useTakesWords(box: BotBox, draft: BotDraft | undefined): string | null {
  const { t, i18n } = useInterfaceTranslation();
  const desk = useDesk();
  const place = usePlace(box);
  const names = useTalkNames(place !== null && "row" in place ? place.row : null);
  return desk && place ? takesWords(desk, place, pickedBots(draft?.bots, draft?.text ?? ""), names, t, i18n.language) : null;
}

export function BotPicks({ box, boxKey, draft }: { box: BotBox; boxKey: string; draft: BotDraft | undefined }) {
  const { t, i18n } = useInterfaceTranslation();
  const desk = useDesk();
  const rowsHeld = usePhone((s) => s.bots?.rows);
  const place = usePlace(box);
  const text = draft?.text ?? "";
  const at = mentionAt(text, text.length);
  // The `@` whose list `모두 보기` opened, by where it stands: the next one starts at three again.
  const [opened, setOpened] = useState<number | null>(null);
  const found = at && place && desk ? mentionBots(desk, place, at.query, rowsHeld, pickedBots(draft?.bots, text)) : [];
  if (!at || found.length === 0) return null;
  const { rows, more } = mentionGroup(found, { whole: at.query !== "", open: opened === at.start });
  const pick = (id: string, name: string) => {
    const words = `${text.slice(0, at.start)}@${name} `;
    const picked = draft?.bots ?? [];
    setBotDraft(boxKey, { text: words, bots: picked.some((one) => one.id === id) ? picked : [...picked, { kind: "bot", id, name }] });
  };
  return (
    <div role="listbox" aria-label={t("botTalk.menu.group")} className="mb-sm flex min-w-0 flex-col rounded-xl border border-border bg-popover py-xs shadow-overlay" data-phone-bot-picks={rows.length}>
      {more === 0 ? null : (
        <div className="flex items-center justify-between pl-md text-caption text-muted-foreground">
          <span>{t("botTalk.menu.group")}</span>
          <Button variant="text" size="inline" className="min-h-(--size-touch-target) px-md text-caption" aria-expanded={more === "open"} onClick={() => setOpened(more === "open" ? null : at.start)} data-phone-bot-picks-more="true">
            {more === "open" ? t("desk.mention.less") : t("desk.mention.more", { count: more })}
          </Button>
        </div>
      )}
      {rows.map(({ bot, dimmed }) => (
        <RowButton key={bot.id} role="option" aria-selected={false} disabled={dimmed !== null} className="min-h-(--size-touch-target) gap-sm px-md" onClick={() => pick(bot.id, bot.name)} data-phone-bot-pick={bot.id}>
          <BotFace bot={bot} size="line" />
          <span className="shrink-0 text-body font-medium">{bot.name}</span>
          <span className="min-w-0 flex-1 truncate text-right text-caption text-muted-foreground">{mentionBotWords({ bot, dimmed }, t, i18n.language)}</span>
        </RowButton>
      ))}
    </div>
  );
}
