// The top of a thread started from a message of its bot's conversation (contract B5, B23; drawings 03, 07, 08): that
// message as a quote, whose press goes to it in the conversation, and who opened the thread, said here and nowhere else.

import { ChevronDownIcon, ChevronUpIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { mentionWords, type DeskItem } from "../../desk";
import { callDeskThreads } from "../../deskThreadCall";
import type { ThreadStart } from "../../deskBoxes";
import { splitQuote } from "../../deskQuote";
import { useInterfaceTranslation } from "../../i18n/client";
import { withParticle } from "../../i18n/particle";
import { cn } from "../../lib/utils";
import { markdownPlainText } from "../../markdownPlain";
import type { DeskThreadMessage, DeskThreadOpener, DeskThreadOrigin, DeskThreadPage } from "../../snapshot";
import { useShellStore } from "../../store";
import { MessageAside } from "../conversation/thread-message";
import { PicturePreview } from "../conversation/image-preview";
import { RAIL_ALONE, RailLetterLine, type RailSize } from "../conversation/rail";
import { RuleLine } from "../conversation/rule-line";
import { Button } from "../ui/button";
import type { BotNames } from "../../botTalk";
import { useTalkNames } from "./bot-talk";
import { MarkedText, SentFiles } from "./desk-chat";
import { shownThreadItems } from "./desk-thread-panel";
import { postHead } from "./post-menu";
import { useOverflowing } from "./useOverflowing";

/** The message a thread starts from, as its quote reads it. */
export type StartMessage = DeskThreadMessage & { author: DeskThreadOpener };

/** Who wrote reply `item` of `bot`'s conversation: that bot, or one called there. */
export function replyWriter(item: { bot?: string }, bot: { id: string; name: string }, names: BotNames): { id: string; name: string } {
  return item.bot === undefined || item.bot === bot.id ? { id: bot.id, name: bot.name } : { id: item.bot, name: names(item.bot) };
}

/** A conversation's item as the message a thread starts from; null for one no thread can start from. */
function startMessage(item: DeskItem, bot: { id: string; name: string }, names: BotNames): StartMessage | null {
  if (item.kind === "user") return { item: item.id, author: item.author ?? { kind: "operator" }, text: item.text, mentions: item.mentions, attachments: item.attachments ?? [], at_unix_ms: item.at_ms };
  if (item.kind === "reply") return { item: item.id, author: { kind: "bot", ...replyWriter(item, bot, names) }, text: item.text, mentions: [], attachments: [], at_unix_ms: item.at_ms };
  return null;
}

/**
 * The message a new thread not sent yet starts from, which only the conversation's page holds: the centre's while it has
 * read that far, else read from the core. Null until it came, and when the conversation no longer keeps it.
 */
export function useStartMessage(start: ThreadStart | null, bot: { id: string; name: string }): StartMessage | null {
  const at = start ? `${start.conversation}:${start.item}` : "";
  const names = useTalkNames();
  const [found, setFound] = useState<{ at: string; message: StartMessage | null }>({ at: "", message: null });
  useEffect(() => {
    if (!start) return;
    const own = (items: readonly DeskItem[]) => {
      const item = items.find((one) => one.id === start.item);
      return item ? startMessage(item, bot, names) : null;
    };
    const held = own(shownThreadItems(start.conversation));
    if (held) return setFound({ at, message: held });
    let left = false;
    void callDeskThreads({ read: { thread: start.conversation, through: start.item } }).then((answer) => {
      if (left) return;
      if (!answer.ok) return useShellStore.getState().noteDiagnostic(`desk thread start: ${answer.code}`);
      const { head, items } = answer.value;
      setFound({ at, message: own([{ kind: "user", id: head.item, text: head.text, at_ms: head.at_unix_ms, mentions: head.mentions, attachments: head.attachments, author: head.author }, ...items]) });
    });
    return () => {
      left = true;
    };
  }, [at, bot.id]);
  return found.at === at ? found.message : null;
}

/**
 * The quote and the line under it. The words read plain, up to six lines with `더 보기` for the rest; a thread whose own first
 * post it is (⌘↵, a post from before the conversation) shows its files here, since the thread does not repeat it. `opened`
 * is who opened the thread, null while it is not sent yet, when the line says what it will start knowing. `phone`: its presses reach
 * a finger's height, the words where they stood.
 */
export function OriginQuote({ message, opened, bot, size = "desktop", onShow }: { message: StartMessage | null; opened: DeskThreadOrigin["opened_by"] | null; bot: string; size?: RailSize; onShow: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const block = useRef<HTMLParagraphElement>(null);
  const [whole, setWhole] = useState(false);
  const author = message?.author;
  const own = author === undefined || author.kind === "operator";
  const words = message === null ? "" : own ? splitQuote(message.text).words : markdownPlainText(mentionWords(message.text));
  const long = useOverflowing(block, !whole, words);
  const subject = withParticle(bot, "subject", i18n.language);
  const reach = size === "phone" && "relative -my-md min-h-(--size-touch-target) py-md";
  return (
    <div className="mx-auto w-full max-w-(--size-editor-measure) px-lg pt-lg" data-desk-origin={message?.item ?? "none"}>
      {message ? (
        <div className="min-w-0 border-l-(length:--size-selected-edge) border-border pl-[calc(var(--spacing-sm)+var(--spacing-xxs))]">
          <div className="flex min-w-0 items-baseline gap-sm text-micro text-muted-foreground">
            <span className="min-w-0 flex-1 truncate">{postHead(t, i18n.language, own ? null : author.name, message.at_unix_ms)}</span>
            <Button variant="text" size="inline" className={cn("shrink-0 text-caption text-subtle-foreground", reach)} onClick={onShow} data-desk-thread-start="show">{t("desk.talk.showStart")}</Button>
          </div>
          <p ref={block} className={cn("mt-xxs min-w-0 whitespace-pre-wrap break-keep text-body text-subtle-foreground", !whole && "line-clamp-6")} data-desk-origin-words="true">
            {own ? <MarkedText text={words} mentions={message.mentions} /> : words}
          </p>
          {long || whole ? (
            <Button variant="text" size="inline" className={cn("text-caption text-muted-foreground", reach)} aria-expanded={whole} onClick={() => setWhole(!whole)} data-desk-origin-more="true">
              {t(whole ? "desk.list.postLess" : "desk.list.postMore")}
              {whole ? <ChevronUpIcon aria-hidden="true" /> : <ChevronDownIcon aria-hidden="true" />}
            </Button>
          ) : null}
          {message.attachments.length > 0 ? <div className="mt-xs"><PicturePreview><SentFiles attachments={message.attachments} small /></PicturePreview></div> : null}
        </div>
      ) : null}
      <RuleLine align="start" className="pt-md pb-xs" data-desk-origin-opened={opened ?? "new"}>
        {opened === null ? t("desk.talk.startKnows", { subject }) : message === null ? t("desk.talk.startGone") : t(`desk.talk.startedBy.${opened}`, { subject })}
      </RuleLine>
    </div>
  );
}

/**
 * What the bot told the thread as it opened it, folded into one line under the quote that opens in place: its own words, so
 * never drawn as the operator's message.
 */
export function OpeningWords({ head, bot, size = "desktop" }: { head: Pick<DeskThreadPage["head"], "item" | "text" | "mentions">; bot: string; size?: RailSize }) {
  const { t, i18n } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const first = markdownPlainText(mentionWords(head.text)).split("\n")[0] ?? "";
  return (
    <div className="mx-auto w-full max-w-(--size-editor-measure)" data-desk-opening-words={head.item}>
      <MessageAside size={size === "phone" ? size : undefined}>
        <RailLetterLine
          letter={{ key: `head${head.item}`, direction: "received", peer: null, kind: null, first, text: head.text, command: null }}
          tag="received" open={open} onToggle={() => setOpen(!open)} link={RAIL_ALONE} size={size}
          name={t("desk.talk.conversationOf", { who: withParticle(bot, "with", i18n.language) })} note={first}
          words={(text) => <MarkedText text={text} mentions={head.mentions} />}
        />
      </MessageAside>
    </div>
  );
}
