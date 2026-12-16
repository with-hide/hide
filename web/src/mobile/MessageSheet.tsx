// A message held by a finger (contract B6; drawing 14-2): its tools in a sheet from the bottom, in the order the desktop's hover
// tools and menu have them (`여기서 스레드 열기`, `글 복사`, `인용해 답글`), while the message itself stands raised over the
// page's dim (`MessageHold`).

import { CopyIcon, MessageSquarePlusIcon, ReplyIcon, type LucideIcon } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import type { PostAction, QuotedPost } from "../components/desk/post-menu";
import { Button } from "../components/ui/button";
import { Sheet, SheetContent, SheetTitle } from "../components/ui/sheet";
import { namedText, quoteOf } from "../deskQuote";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { focusBotBox } from "./BotBox";
import { copyOnPhone } from "./parts";
import { setBotDraft } from "./store";

/** The room left between the raised message and the sheet, and between it and the page's head. */
const GAP = 8;

/** How far the raised message moves up so the sheet does not cover it, its top never past the page's head: a long one keeps its start in sight. */
function liftOver(sheet: HTMLElement): number {
  const rows = [...document.querySelectorAll<HTMLElement>("[data-desk-message-raised]")].map((row) => row.getBoundingClientRect());
  if (rows.length === 0) return 0;
  const top = Math.min(...rows.map((rect) => rect.top));
  const bottom = Math.max(...rows.map((rect) => rect.bottom));
  const head = document.querySelector("main > header")?.getBoundingClientRect().bottom ?? 0;
  return Math.max(0, Math.min(bottom + GAP - (window.innerHeight - sheet.offsetHeight), top - head - GAP));
}

/** The sheet's grip, which tells once how far the raised message moves up (`liftOver`), when the sheet it stands in is laid out. */
function SheetGrip({ onLift, className }: { onLift: (pixels: number) => void; className: string }) {
  const grip = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const sheet = grip.current?.closest<HTMLElement>("[data-slot=sheet-content]");
    if (sheet) onLift(liftOver(sheet));
  }, []);
  return <span ref={grip} aria-hidden="true" className={className} />;
}

/** `box` is the box a quote goes over; `onStart` opens a thread from the message, in a bot's lasting conversation alone (threads go one level deep). */
export function MessageSheet({ post, box, onStart, onLift, onClose }: { post: QuotedPost | null; box: string; onStart?: (item: number) => void; /** Told how far the raised message moves up, once the sheet stands. */ onLift: (pixels: number) => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const act = (action: PostAction) => {
    if (!post) return;
    onClose();
    switch (action) {
      case "start":
        return onStart?.(post.item);
      case "copy":
        return void copyOnPhone(namedText(post.text, post.mentions), "thread post");
      case "quote":
        setBotDraft(box, { quote: quoteOf(post.item, post.who, post.at_ms, post.text, post.mentions) });
        return focusBotBox(box);
    }
  };
  const row = (action: PostAction, Icon: LucideIcon, label: string, strong = false) => (
    <Button variant="ghost" className={cn("h-auto min-h-(--size-touch-target) w-full justify-start gap-lg px-lg py-lg text-title", strong ? "font-semibold" : "font-normal")} data-phone-message-action={action} onClick={() => act(action)}>
      <Icon aria-hidden="true" className="size-(--size-icon-lg) text-subtle-foreground" />
      {label}
    </Button>
  );
  return (
    <Sheet open={post !== null} onOpenChange={(open) => { if (!open) onClose(); }}>
      <SheetContent side="bottom" aria-describedby={undefined} className="phone-safe-bottom z-60 rounded-t-xl pt-sm" data-phone-message-sheet={post?.item} onOpenAutoFocus={(event) => event.preventDefault()} onCloseAutoFocus={(event) => event.preventDefault()}>
        <SheetTitle className="sr-only">{t("deskBots.post.menu")}</SheetTitle>
        <SheetGrip onLift={onLift} className="mx-auto mb-sm h-xs w-(--size-control-lg) shrink-0 rounded-full bg-muted-foreground opacity-(--opacity-dimmed)" />
        {onStart ? row("start", MessageSquarePlusIcon, t("deskBots.post.startHere"), true) : null}
        {row("copy", CopyIcon, t("deskBots.post.copy"))}
        {row("quote", ReplyIcon, t("deskBots.post.quote"))}
      </SheetContent>
    </Sheet>
  );
}
