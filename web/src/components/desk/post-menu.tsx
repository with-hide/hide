// A post's right-click in a thread and its quote (PRD Hide Bot 2 D-13, D-29, B12, B14, drawings ③ and ⑥ `스레드 안의
// 글 · 첨부`): the post's words copied or quoted over the thread's reply box, a file's own open, reveal and path, the
// quote waiting over the box, and the quote block a sent reply carries.

import { CopyIcon, EllipsisIcon, MessageSquarePlusIcon, ReplyIcon, XIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { DeskMention } from "../../desk";
import { quotedText, type DeskQuote, type SentQuote } from "../../deskQuote";
import { formatDateTime } from "../../i18n/format";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { revealExternalEntry, type RevealHost } from "../../revealExternal";
import type { DeskAttachment } from "../../snapshot";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "../entry-menu";
import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { useEscapeLayer } from "../ui/layer";
import { Hint } from "../ui/tooltip";

/** A post of a thread as its menu and its quote read it; `who` is null for the operator's own. */
export type QuotedPost = { item: number; who: string | null; at_ms: number; text: string; mentions: readonly DeskMention[] };

/** `start` opens a new thread from the message (contract B6), which only a bot's conversation offers: threads go one level deep. */
export type PostAction = "start" | "copy" | "quote";

/** What a Hide Bot thread's post offers: its words copied, or quoted over the thread's box. */
const POST_ACTIONS: readonly PostAction[] = ["copy", "quote"];
export type FileAction = "open" | "reveal_external" | "copy_path";

/** What a thread's conversation does with a post's menu; absent, its posts have none. */
export type DeskPostMenu = {
  /** The messages stand in a bot's conversation, where each can start a thread. */
  starts?: boolean;
  onPost: (post: QuotedPost, action: PostAction) => void;
  /** A file of a post: `open` reaches here only for a file that is no picture, which opens in its default application. */
  onFile: (file: DeskAttachment, action: FileAction) => void;
  /** The host's file manager item, or none in a browser tab; the machine Hide Bot keeps its files on and this window's. */
  files: { reveal: RevealHost; device: string; node: string };
};

type Translate = ReturnType<typeof useInterfaceTranslation>["t"];

/** The words a post's head says: who wrote it and when, `나 · 13:20`. */
export function postHead(t: Translate, language: string, who: string | null, at_ms: number): string {
  return `${who ?? t("desk.list.me")} · ${formatDateTime(requireInterfaceLanguage(language), at_ms, { hour: "2-digit", minute: "2-digit", hour12: false })}`;
}

function postEntries(t: Translate, starts = false): MenuEntry<PostAction | FileAction>[] {
  return [
    ...(starts ? [{ id: "start" as const, label: t("deskBots.post.startHere"), unavailable: null }] : []),
    { id: "copy", label: t("deskBots.post.copy"), unavailable: null },
    { id: "quote", label: t("deskBots.post.quote"), unavailable: null },
  ];
}

/** A file's items after the post's: a picture opens here, any other file in its default application on this computer. */
export function fileEntries(t: Translate, { files, starts }: Pick<DeskPostMenu, "files" | "starts">, picture: boolean): MenuEntry<PostAction | FileAction>[] {
  const elsewhere = files.device !== files.node ? t("explorer.revealHereOnly") : null;
  return [
    ...postEntries(t, starts),
    { id: "open", label: t("common.open"), unavailable: picture ? null : files.reveal ? elsewhere : t("deskBots.post.openAppOnly"), separated: true },
    ...revealExternalEntry(files.reveal, files.device, files.node, t),
    { id: "copy_path", label: t("workspace.menu.copyPath"), unavailable: null },
  ];
}

/** The right-click of a post's words: copy them, or quote the post over the reply box. */
export function PostMenu({ post, menu, children }: { post: QuotedPost; menu: DeskPostMenu | undefined; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  if (!menu) return <>{children}</>;
  return (
    <EntryContextMenu label={t("deskBots.post.menu")} items={() => postEntries(t, menu.starts)} onSelect={(action) => menu.onPost(post, action as PostAction)} data-desk-post-menu={String(post.item)}>
      {children}
    </EntryContextMenu>
  );
}

/**
 * A message's tools over its top right while it is hovered, the keyboard is in it (`:focus-visible`, never after a
 * mouse press) or its `⋯` is open; at rest they are clear but stay in the tab order, so Tab reaches them and shows them (Doop page `가독성 (Slack처럼) 12-03`, HoverTools): icons only, each named in its
 * tooltip (operator 2026-12-04), `스레드 열기` first where a bot's conversation offers it (`starts`, contract B6; an icon
 * like the rest since operator 2026-12-18), then `글 복사`, `인용해 답글` where the box takes a quote (a Hide Bot thread's; a session's
 * box takes none), and `⋯`, the same as a menu. The message carries `group/message` and `relative` (`ThreadMessage`).
 */
export function PostTools({ actions = POST_ACTIONS, starts = false, over = "message", onAction }: {
  actions?: readonly PostAction[];
  starts?: boolean;
  /**
   * `bubble`: over the operator's bubble at the right, standing clear above it with its right edge on the bubble's (Doop 18),
   * in the room its message keeps for it (`ThreadMessage` `mine`).
   */
  over?: "message" | "bubble";
  onAction: (action: PostAction) => void;
}) {
  const { t } = useInterfaceTranslation();
  return (
    <span className={cn("pointer-events-none absolute z-10 flex", over === "bubble" ? "-top-xs right-lg" : "-top-xs right-md", "h-(--size-control) items-center gap-xxs rounded-md bg-popover px-xxs opacity-0 shadow-overlay ring-1 ring-border group-hover/message:pointer-events-auto group-hover/message:opacity-100 group-has-[:focus-visible]/message:pointer-events-auto group-has-[:focus-visible]/message:opacity-100 group-has-[[data-state=open]]/message:pointer-events-auto group-has-[[data-state=open]]/message:opacity-100")} data-desk-post-tools={over}>
      {starts ? (
        <Hint label={t("deskBots.post.start")}>
          <Button variant="ghost" size="icon-sm" aria-label={t("deskBots.post.start")} onClick={() => onAction("start")} data-desk-post-tool="start"><MessageSquarePlusIcon aria-hidden="true" className="size-(--size-icon-sm)" /></Button>
        </Hint>
      ) : null}
      <Hint label={t("deskBots.post.copy")}>
        <Button variant="ghost" size="icon-sm" aria-label={t("deskBots.post.copy")} onClick={() => onAction("copy")} data-desk-post-tool="copy"><CopyIcon aria-hidden="true" className="size-(--size-icon-sm)" /></Button>
      </Hint>
      {actions.includes("quote") ? (
        <Hint label={t("deskBots.post.quote")}>
          <Button variant="ghost" size="icon-sm" aria-label={t("deskBots.post.quote")} onClick={() => onAction("quote")} data-desk-post-tool="quote"><ReplyIcon aria-hidden="true" className="size-(--size-icon-sm)" /></Button>
        </Hint>
      ) : null}
      <EntryDropdown label={t("deskBots.post.menu")} hint={t("deskBots.post.menu")} items={() => postEntries(t, starts).filter((entry) => entry.id === "start" || actions.includes(entry.id as PostAction))} onSelect={(action) => onAction(action as PostAction)}
        trigger={<Button variant="ghost" size="icon-sm" aria-label={t("deskBots.post.menu")} data-desk-post-tool="more"><EllipsisIcon aria-hidden="true" className="size-(--size-icon-sm)" /></Button>} />
    </span>
  );
}

/** A post's quote over its words (B14): the quoted post's head and line; a press finds that post, or opens its thread. */
export function QuoteBlock({ quote, onFind }: { quote: Pick<SentQuote, "head" | "line"> & { item?: number }; onFind?: () => void }) {
  const { t } = useInterfaceTranslation();
  const body = (
    <>
      <span className="block truncate text-micro text-muted-foreground">{quote.head}</span>
      <span className="line-clamp-2 text-caption text-subtle-foreground">{quote.line}</span>
    </>
  );
  const className = "mb-xs block w-full min-w-0 border-l-2 border-border pl-sm text-left whitespace-normal";
  return onFind ? (
    <Button variant="text" size="inline" className={`${className} h-auto justify-start`} aria-label={t("deskBots.quote.find", { head: quote.head })} onClick={onFind} data-desk-quote={quote.item}>{body}</Button>
  ) : <span className={className} data-desk-quote={quote.item ?? "answer"}>{body}</span>;
}

/**
 * The post a box will quote, over it (B14): `<who> · <time> 글에 답글` over a thread's box, `<who> · <time> 스레드 인용`
 * over a room's new-post box (`인용해 말하기`, a quote of another thread), its line, and `✕`, a finger's height on the phone.
 */
export function QuoteBand({ quote, size = "desktop", onRemove }: { quote: DeskQuote; size?: "desktop" | "phone"; onRemove: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  if (quote.asks !== undefined) return <AnswerBand thread={quote.thread} line={quote.line} size={size} onRemove={onRemove} />;
  const head = postHead(t, i18n.language, quote.who, quote.at_ms);
  return (
    <div className="flex min-w-0 items-start gap-xs border-l-2 border-border pl-sm" data-desk-quote-band={quote.item} data-desk-quote-thread={quote.thread}>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-micro text-muted-foreground">{quote.thread === undefined ? t("deskBots.quote.band", { head }) : t("deskBots.quote.bandPost", { head })}</span>
        <span className="block truncate text-caption text-subtle-foreground">{quote.line}</span>
      </span>
      <Button variant="ghost" size="icon-xs" className={cn(size === "phone" && "size-(--size-touch-target) shrink-0")} aria-label={t("deskBots.quote.remove")} onClick={onRemove} data-desk-quote-remove="true"><XIcon /></Button>
    </div>
  );
}

/**
 * The question the box's next message answers (`답하기`), in the question's colour: `질문에 답하기`, or `#n 질문에 답하기`
 * for a question asked in another thread, and its words. `✕` and Esc take it out, the words written staying.
 */
export function AnswerBand({ thread, line, size = "desktop", onRemove }: { thread?: number; line: string; size?: "desktop" | "phone"; onRemove: () => void }) {
  const { t } = useInterfaceTranslation();
  useEscapeLayer(true, onRemove, false, true);
  return (
    <div className="flex min-w-0 items-start gap-xs border-l-2 border-open-ask pl-sm" data-answer-band={thread ?? "here"}>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-micro text-open-ask">{thread === undefined ? t("desk.asks.answering") : t("desk.asks.answeringThread", { thread })}</span>
        <span className="block truncate text-caption text-subtle-foreground">{line}</span>
      </span>
      <Button variant="ghost" size="icon-xs" className={cn(size === "phone" && "size-(--size-touch-target) shrink-0")} aria-label={t("desk.asks.answerCancel")} onClick={onRemove} data-answer-cancel="true"><XIcon /></Button>
    </div>
  );
}

/** An answer to thread `quote.thread`'s question as the conversation it was written in draws it: which thread it answered, then its words. */
export function answeredElsewhere(quote: DeskQuote, t: Parameters<typeof postHead>[0], words: string): string {
  return quotedText(quote, `#${quote.thread} ${t("desk.asks.answered")}`, words);
}

/** The words a post sends with what its box quotes: a post by its writer and time, a question it answers as `질문에 답함`. */
export function withQuote(quote: DeskQuote, t: Parameters<typeof postHead>[0], language: string, words: string): string {
  if (quote.asks === undefined) return quotedText(quote, postHead(t, language, quote.who, quote.at_ms), words);
  // The answer goes to the question's own thread, whose items the link counts in.
  return quotedText({ ...quote, thread: undefined }, t("desk.asks.answered"), words);
}
