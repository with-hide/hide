// A conversation's picture opened large (docs/ui-behavior/session-thread.md,
// Pictures opened large): the pictures of one message over the whole window,
// which a blurred scrim keeps in sight behind them. It takes plain values, so
// every conversation that draws a message's pictures opens them the same way.

import { ChevronLeftIcon, ChevronRightIcon, XIcon } from "lucide-react";
import { useMemo, useState, type KeyboardEvent, type MouseEvent } from "react";
import type { SentAttachment } from "../../deskComposer";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { usePan } from "../../viewers/usePan";
import { useViewerZoom, type LayoutAt } from "../../viewers/useViewerZoom";
import { imageLayout, type Size } from "../../viewers/viewerZoom";
import { Button } from "../ui/button";
import { Dialog, DialogClose, DialogContent, DialogTitle } from "../ui/dialog";
import { Hint } from "../ui/tooltip";

/** One picture a message shows: an address the page can draw it from, and the name it reads as. */
export type PreviewImage = { src: string; name: string };

/** The pictures of one message in the order it draws them: the files it sent that this window still draws, then the images its record holds. */
export function messagePictures(files: readonly SentAttachment[], images: readonly PreviewImage[] = []): PreviewImage[] {
  return [...files.flatMap((file) => (file.preview ? [{ src: file.preview, name: file.name }] : [])), ...images];
}

/** Marks the places a press closes the preview on: everything but the picture and the buttons. */
const BLANK = "data-image-preview-blank";

/**
 * The picture at `at` of one message's `images`, opened large; null keeps it
 * closed. Esc, ✕ or a press beside the picture closes it, and with more than
 * one picture ‹ › and the arrow keys go round them.
 */
export function ImagePreview({ images, at, onAt }: { images: readonly PreviewImage[]; at: number | null; onAt: (at: number | null) => void }) {
  const { t } = useInterfaceTranslation();
  const image = at === null ? undefined : images[at];
  const several = images.length > 1;
  const step = (by: 1 | -1) => {
    if (at !== null && several) onAt((at + by + images.length) % images.length);
  };
  const close = () => onAt(null);
  const pressBlank = (event: MouseEvent<HTMLElement>) => {
    if (event.target instanceof HTMLElement && event.target.hasAttribute(BLANK)) close();
  };
  const keys = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    step(event.key === "ArrowLeft" ? -1 : 1);
  };
  const turn = (by: 1 | -1) => (
    <div className="flex shrink-0 items-center px-md" {...{ [BLANK]: "" }}>
      {several ? (
        <Hint label={t(by < 0 ? "desk.thread.imagePrevious" : "desk.thread.imageNext")}>
          <Button variant="outline" size="icon" className="rounded-full shadow-overlay" aria-label={t(by < 0 ? "desk.thread.imagePrevious" : "desk.thread.imageNext")} onClick={() => step(by)} data-image-preview-step={by}>
            {by < 0 ? <ChevronLeftIcon aria-hidden="true" /> : <ChevronRightIcon aria-hidden="true" />}
          </Button>
        </Hint>
      ) : null}
    </div>
  );
  return (
    <Dialog open={image !== undefined} onOpenChange={(open) => { if (!open) close(); }}>
      <DialogContent
        scrim="blur"
        initialFocus="container"
        aria-describedby={undefined}
        className="inset-0 flex h-full max-h-full w-full max-w-full translate-x-0 translate-y-0 flex-col rounded-none border-0 bg-transparent shadow-none"
        onClick={pressBlank}
        onKeyDown={keys}
        data-image-preview={at ?? undefined}
        {...{ [BLANK]: "" }}
      >
        <div className="flex shrink-0 items-center justify-between gap-sm p-md" {...{ [BLANK]: "" }}>
          <DialogTitle className="min-w-0 truncate rounded-full bg-popover px-sm py-xxs text-caption font-normal text-foreground shadow-overlay">{image?.name}</DialogTitle>
          <DialogClose asChild>
            <Button variant="outline" size="icon" className="rounded-full shadow-overlay" aria-label={t("common.close")}><XIcon aria-hidden="true" /></Button>
          </DialogClose>
        </div>
        <div className="flex min-h-0 flex-1" {...{ [BLANK]: "" }}>
          {turn(-1)}
          {image ? <Picture key={`${at}:${image.src}`} image={image} /> : null}
          {turn(1)}
        </div>
        <div className="flex h-(--size-control) shrink-0 items-center justify-center pb-md" {...{ [BLANK]: "" }}>
          {several && at !== null ? <span className="rounded-full bg-popover px-sm py-xxs font-mono text-caption text-muted-foreground shadow-overlay" data-image-preview-count="true">{at + 1} / {images.length}</span> : null}
        </div>
      </DialogContent>
    </Dialog>
  );
}

/**
 * The picture itself: whole in its room, never enlarged past its own size,
 * zoomed by a pinch or a Ctrl wheel around the pointer and dragged while it
 * is larger than its room, as the image viewer does (`viewers/viewerZoom.ts`).
 */
function Picture({ image }: { image: PreviewImage }) {
  const { t } = useInterfaceTranslation();
  const [natural, setNatural] = useState<Size | null>(null);
  const [failed, setFailed] = useState(false);
  const layoutAt = useMemo<LayoutAt>(() => (natural ? (zoom, viewport) => imageLayout(natural, zoom, viewport) : null), [natural]);
  const { zoom, layout, viewport, scroller, scrollerRef } = useViewerZoom(null, layoutAt);
  const box = layout?.boxes[0];
  const pannable = !!layout && !!viewport && (layout.width > viewport.width || layout.height > viewport.height);
  const pan = usePan(scroller, pannable);
  // While the picture is larger than its room a press drags it, so only a press beside a picture that fits closes.
  const blank = pannable ? {} : { [BLANK]: "" };
  if (failed) return <p className="flex flex-1 items-center justify-center text-caption text-muted-foreground" data-image-preview-failed="true" {...{ [BLANK]: "" }}>{t("desk.thread.imageFailed")}</p>;
  return (
    <div
      ref={scrollerRef}
      className={cn("relative min-h-0 min-w-0 flex-1 overflow-auto [overflow-anchor:none]", pannable && (pan.dragging ? "cursor-grabbing" : "cursor-grab"))}
      data-image-preview-zoom={zoom}
      {...blank}
      {...pan.handlers}
    >
      <div className="relative" style={layout ? { width: layout.width, height: layout.height } : undefined} {...blank}>
        <img
          src={image.src}
          alt={image.name}
          draggable={false}
          className="absolute select-none rounded-sm shadow-modal"
          // Preflight caps an image at its container's width, and `max-w-none`
          // is the zero spacing token here, so the drawn size is lifted inline.
          style={box ? { left: box.left, top: box.top, width: box.width, height: box.height, maxWidth: "none" } : { visibility: "hidden" }}
          onLoad={(event) => {
            const drawn = event.currentTarget;
            if (drawn.naturalWidth > 0 && drawn.naturalHeight > 0) setNatural({ width: drawn.naturalWidth, height: drawn.naturalHeight });
            else setFailed(true);
          }}
          onError={() => setFailed(true)}
        />
      </div>
    </div>
  );
}
