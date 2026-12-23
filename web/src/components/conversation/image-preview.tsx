// A conversation's pictures opened large (docs/ui-behavior/session-thread.md,
// Session thread): the pictures of one message over the whole window, which a
// blurred scrim keeps in sight behind them. A conversation holds the one open
// picture above its rows (`PicturePreview`), so a row that scrolls out of the
// drawn range does not close it; each message opens its own pictures there.
// Inside a bot room the room takes them instead (`RoutePictures`) and draws
// them beside the conversation (`docked`), as it opens a file.

import { ChevronLeftIcon, ChevronRightIcon, XIcon } from "lucide-react";
import { createContext, useCallback, useContext, useEffect, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode } from "react";
import type { AcpContentBlock } from "../../desk";
import type { SentAttachment } from "../../deskComposer";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { useZoomableImage } from "../../viewers/zoomableImage";
import { Button } from "../ui/button";
import { Dialog, DialogClose, DialogContent, DialogTitle } from "../ui/dialog";
import { useEscapeLayer } from "../ui/layer";
import { Hint } from "../ui/tooltip";

/**
 * One picture a message shows: an address the page can draw it from, and the name it reads as. A picture still being read has
 * no address yet (`null`): its room stays empty until it arrives, as a mission step's kept picture read from the computer does.
 */
export type PreviewImage = { src: string | null; name: string; /** It could not be read, so its room says so rather than waiting. */ failed?: true };

/** The address an image the session saw or made is drawn from, or null for a cut image that keeps only its place. */
export function threadImageSource(block: AcpContentBlock): string | null {
  return block.type === "image" && block.data ? `data:${block.mimeType};base64,${block.data}` : null;
}

/** One message's pictures in the order it draws them, and where each thing it draws stands among them. */
export type MessagePictures = {
  images: PreviewImage[];
  /** For each file the message sent, its place in `images`, or null when this window draws no picture of it. */
  files: (number | null)[];
  /** Each image the record holds that can be drawn, with its place in `images`. */
  blocks: { src: string; at: number }[];
};

/** The files a message sent that this window still draws, then the images its record holds, each named `blockName`: those that came with it, and those read back since (`readBack`, a phone's). */
export function messagePictures(files: readonly SentAttachment[], blocks: readonly AcpContentBlock[], blockName: string, readBack: readonly string[] = []): MessagePictures {
  const images: PreviewImage[] = [];
  const placed = files.map((file) => (file.preview ? images.push({ src: file.preview, name: file.name }) - 1 : null));
  const drawn = [...blocks.map(threadImageSource), ...readBack].flatMap((src) => (src ? [{ src, at: images.push({ src, name: blockName }) - 1 }] : []));
  return { images, files: placed, blocks: drawn };
}

export type OpenPicture = (images: readonly PreviewImage[], at: number) => void;
const OpenPictureContext = createContext<OpenPicture | null>(null);
const RoutedPictures = createContext<OpenPicture | null>(null);

/** Hands the pictures every conversation inside opens to `open` (a bot room, which draws them beside the conversation). */
export function RoutePictures({ open, children }: { open: OpenPicture; children: ReactNode }) {
  return <RoutedPictures.Provider value={open}>{children}</RoutedPictures.Provider>;
}

/** Holds the one picture a conversation has open, drawn over the window while it is open, or opened where `RoutePictures` says. */
export function PicturePreview({ children }: { children: ReactNode }) {
  const routed = useContext(RoutedPictures);
  if (routed) return <OpenPictureContext.Provider value={routed}>{children}</OpenPictureContext.Provider>;
  return <OwnPicturePreview>{children}</OwnPicturePreview>;
}

function OwnPicturePreview({ children }: { children: ReactNode }) {
  const [shown, setShown] = useState<{ images: readonly PreviewImage[]; at: number } | null>(null);
  const open = useCallback<OpenPicture>((images, at) => setShown({ images, at }), []);
  return (
    <OpenPictureContext.Provider value={open}>
      {children}
      {shown ? <ImagePreview images={shown.images} at={shown.at} onAt={(at) => setShown(at === null ? null : { images: shown.images, at })} /> : null}
    </OpenPictureContext.Provider>
  );
}

/** Opens a message's pictures at one of them; null outside a conversation that holds a `PicturePreview`, where pictures are not presses. */
export function useOpenPicture(): OpenPicture | null {
  return useContext(OpenPictureContext);
}

/** Marks the places a press closes the preview on: everything but the picture and the buttons. */
const BLANK = "data-image-preview-blank";
const blankAt = (target: EventTarget | null) => target instanceof HTMLElement && target.hasAttribute(BLANK);

/** Words on the scrim stand on their own small surface, so they read over whatever the blur shows. */
const PILL = "rounded-full bg-popover px-sm py-xxs text-caption shadow-overlay";

/**
 * The picture at `at` of one message's `images`, mounted only while open, so
 * it takes the keyboard from the press that opened it and hands it back on
 * close. Esc, ✕ or a press that starts and ends beside the picture closes it,
 * and with more than one picture ‹ › and the arrow keys go round them.
 */
export function ImagePreview({ images, at, onAt, docked = false }: { images: readonly PreviewImage[]; at: number; onAt: (at: number | null) => void; /** Drawn in the place it is given (a bot room's panel or a thread's left) rather than over the window: Esc and ✕ close it, and it hands the keyboard back as it closes. */ docked?: boolean }) {
  const { t } = useInterfaceTranslation();
  const image = images[at];
  const several = images.length > 1;
  const pressedBlank = useRef(false);
  const step = (by: 1 | -1) => {
    if (several) onAt((at + by + images.length) % images.length);
  };
  const close = () => onAt(null);
  const press = (event: PointerEvent<HTMLElement>) => {
    pressedBlank.current = blankAt(event.target);
  };
  // A press that starts on the picture and ends beside it is a drag gone astray, not a press beside it.
  const click = (event: MouseEvent<HTMLElement>) => {
    if (pressedBlank.current && blankAt(event.target)) close();
    pressedBlank.current = false;
  };
  const keys = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    step(event.key === "ArrowLeft" ? -1 : 1);
  };
  const turn = (by: 1 | -1) => {
    const label = t(by < 0 ? "desk.thread.imagePrevious" : "desk.thread.imageNext");
    return (
      <div className="flex shrink-0 items-center px-md" {...{ [BLANK]: "" }}>
        {several ? (
          <Hint label={label}>
            <Button variant="outline" size="icon" className="rounded-full shadow-overlay" aria-label={label} onClick={() => step(by)} data-image-preview-step={by}>
              {by < 0 ? <ChevronLeftIcon aria-hidden="true" /> : <ChevronRightIcon aria-hidden="true" />}
            </Button>
          </Hint>
        ) : null}
      </div>
    );
  };
  if (!image) return null;
  const stage = (
    <>
      <div className="flex min-h-0 flex-1" {...{ [BLANK]: "" }}>
        {turn(-1)}
        <Picture key={`${at}:${image.src}`} image={image} />
        {turn(1)}
      </div>
      <div className="flex h-(--size-control) shrink-0 items-center justify-center pb-md" {...{ [BLANK]: "" }}>
        {several ? <span className={cn(PILL, "font-mono text-muted-foreground")} data-image-preview-count="true">{at + 1} / {images.length}</span> : null}
      </div>
    </>
  );
  if (docked) return <DockedPreview name={image.name} at={at} onClose={close} onKeyDown={keys}>{stage}</DockedPreview>;
  return (
    <Dialog open onOpenChange={(open) => { if (!open) close(); }}>
      <DialogContent variant="viewer" initialFocus="container" aria-describedby={undefined} onPointerDown={press} onClick={click} onKeyDown={keys} data-image-preview={at} {...{ [BLANK]: "" }}>
        <div className="flex shrink-0 items-center justify-between gap-sm p-md" {...{ [BLANK]: "" }}>
          <DialogTitle className={cn(PILL, "min-w-0 truncate font-normal text-foreground")}>{image.name}</DialogTitle>
          <DialogClose asChild>
            <Button variant="outline" size="icon" className="rounded-full shadow-overlay" aria-label={t("common.close")}><XIcon aria-hidden="true" /></Button>
          </DialogClose>
        </div>
        {stage}
      </DialogContent>
    </Dialog>
  );
}

/**
 * The picture in the place a bot room gives it, beside the conversation it was pressed in: its name and `✕` over it, Esc
 * closing it before anything opened earlier, the keyboard on it while it is open and back where it was once it closes.
 */
function DockedPreview({ name, at, onClose, onKeyDown, children }: { name: string; at: number; onClose: () => void; onKeyDown: (event: KeyboardEvent<HTMLElement>) => void; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const frame = useRef<HTMLElement>(null);
  useEscapeLayer(true, onClose);
  useEffect(() => {
    const before = document.activeElement;
    frame.current?.focus();
    return () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);
  return (
    <section ref={frame} tabIndex={-1} className="flex min-h-0 min-w-0 flex-1 flex-col bg-background outline-none" aria-label={name} onKeyDown={onKeyDown} data-image-preview={at} data-image-preview-docked="true">
      <div className="flex shrink-0 items-center justify-between gap-sm border-b border-border py-sm pr-sm pl-md">
        <h2 className="min-w-0 truncate text-caption font-normal text-foreground">{name}</h2>
        <Hint label={t("common.close")}>
          <Button variant="ghost" size="icon-sm" aria-label={t("common.close")} onClick={onClose} data-image-preview-close="true"><XIcon aria-hidden="true" /></Button>
        </Hint>
      </div>
      {children}
    </section>
  );
}

/**
 * The picture itself, whole in its room and never enlarged past its own size,
 * zoomed and dragged as the image viewer's (`viewers/zoomableImage.ts`).
 */
function Picture({ image }: { image: PreviewImage }) {
  const { t } = useInterfaceTranslation();
  const view = useZoomableImage(null);
  // While the picture is larger than its room a press drags it, so only the room around a picture that fits closes.
  const blank = view.pannable ? {} : { [BLANK]: "" };
  if (view.failed || image.failed) {
    return (
      <div className="flex min-w-0 flex-1 items-center justify-center" {...{ [BLANK]: "" }}>
        <span className={cn(PILL, "text-muted-foreground")} data-image-preview-failed="true">{t("desk.thread.imageFailed")}</span>
      </div>
    );
  }
  if (image.src === null) return <div className="flex min-w-0 flex-1" data-image-preview-loading="true" {...{ [BLANK]: "" }} />;
  return (
    <div {...view.scroller} {...blank} data-image-preview-picture="true">
      <div {...view.sizer} {...blank}>
        <img src={image.src} alt={image.name} {...view.image} className={cn(view.image.className, "rounded-sm shadow-modal dark:shadow-overlay")} />
      </div>
    </div>
  );
}
