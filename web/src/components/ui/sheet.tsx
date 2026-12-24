import { Dialog as SheetPrimitive } from "radix-ui";
import { createContext, useContext, useEffect, useRef, type ComponentProps, type ReactNode, type RefObject } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { LayerRoot, useLayerOpen, useLayerRootOpen, useReturnFocus } from "./layer";
import { modalSurfaceClass, ModalSurface } from "./floating-surface";
import { followPull } from "./sheet-pull";

// A panel that slides over one edge of the window (shadcn Sheet), on the same
// Escape layers and focus return as Dialog. `side="bottom"` is the phone's, and
// one kind of sheet whatever opens it: it comes up and goes down over
// `--motion-sheet`, is pulled down by a finger to close (`sheet-pull.ts`), and
// draws its own grip, side and bottom room, height and head, over what the
// caller's class says of them.

function Sheet({ open, defaultOpen, onOpenChange, ...props }: ComponentProps<typeof SheetPrimitive.Root>) {
  const [current, change] = useLayerOpen(open, defaultOpen, onOpenChange);
  return <LayerRoot value={current}><SheetPrimitive.Root data-slot="sheet" open={current} onOpenChange={change} {...props} /></LayerRoot>;
}

/** Whether what is drawn stands in a sheet from the bottom, whose head is the same in all of them. */
const FromBottom = createContext(false);

function SheetTrigger(props: ComponentProps<typeof SheetPrimitive.Trigger>) {
  return <SheetPrimitive.Trigger data-slot="sheet-trigger" {...props} />;
}

function SheetClose(props: ComponentProps<typeof SheetPrimitive.Close>) {
  return <SheetPrimitive.Close data-slot="sheet-close" {...props} />;
}

type SheetContentProps = ComponentProps<typeof SheetPrimitive.Content> & { side?: "top" | "right" | "bottom" | "left"; returnFocusTo?: () => HTMLElement | null };

const OVERLAY = "fixed inset-0 z-50 bg-scrim";
const SURFACE = `fixed z-50 flex flex-col text-body text-popover-foreground outline-none ${modalSurfaceClass}`;

function SheetContent({ className, children, side = "right", onCloseAutoFocus, returnFocusTo, ...props }: SheetContentProps) {
  const surface = useRef<HTMLDivElement>(null);
  const open = useLayerRootOpen();
  const returnFocus = useReturnFocus(open, returnFocusTo ? { target: returnFocusTo, within: () => surface.current } : undefined);
  const bottom = side === "bottom";
  const overlay = useRef<HTMLDivElement>(null);
  // A sheet that is going keeps drawing what it held: its owner has often let go of that already.
  const held = useRef(children);
  if (open) held.current = children;
  return (
    <ModalSurface>
      <FromBottom.Provider value={bottom}>
        <SheetPrimitive.Portal>
          <SheetPrimitive.Overlay ref={overlay} data-slot="sheet-overlay" className={cn(OVERLAY, bottom && "sheet-dim")} />
          <SheetPrimitive.Content
            ref={surface}
            data-slot="sheet-content"
            data-modal-surface="true"
            data-side={side}
            className={bottom ? cn(SURFACE, BOTTOM) : cn(
              SURFACE,
              side === "right" && "inset-y-0 right-0 w-(--size-panel-ideal) max-w-full border-l",
              side === "left" && "inset-y-0 left-0 w-(--size-panel-ideal) max-w-full border-r",
              side === "top" && "inset-x-0 top-0 h-auto border-b",
              className,
            )}
            onCloseAutoFocus={(event) => {
              onCloseAutoFocus?.(event);
              if (!event.defaultPrevented) returnFocus(event);
            }}
            {...props}
          >
            {bottom ? <BottomSheet dim={overlay} className={className}>{held.current}</BottomSheet> : children}
          </SheetPrimitive.Content>
        </SheetPrimitive.Portal>
      </FromBottom.Provider>
    </ModalSurface>
  );
}

/**
 * A sheet from the bottom is as tall as what it holds, up to a finger's height under the top inset; in a browser it stands over the
 * keyboard, which covers the page (`viewport.ts`).
 */
const BOTTOM = "sheet-rise inset-x-0 bottom-[calc(100%-var(--phone-viewport-height,100%))] h-auto max-h-[calc(var(--phone-viewport-height,100%)-env(safe-area-inset-top)-var(--size-touch-target))] overflow-hidden rounded-t-xl border-t";

/**
 * The grip a finger pulls the sheet by over what it holds, which scrolls when it is longer, and the way out a screen reader has where a
 * finger pulls or presses the dim. The caller's class lays out what the sheet holds; its room and its scroll are the sheet's.
 */
function BottomSheet({ dim, className, children }: { dim: RefObject<HTMLElement | null>; className?: string; children: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const grip = useRef<HTMLDivElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => followPull(grip.current!.parentElement!, dim.current, () => close.current?.click()), [dim]);
  return (
    <>
      <div ref={grip} aria-hidden="true" data-slot="sheet-grip" className="flex h-xl shrink-0 items-center justify-center">
        <span className="h-xs w-(--size-control-lg) rounded-full bg-muted-foreground opacity-(--opacity-dimmed)" />
      </div>
      <div data-slot="sheet-body" className={cn("flex flex-col [&>p]:shrink-0", className, "phone-safe-bottom [--phone-foot:var(--spacing-lg)] max-h-full min-h-0 overflow-y-auto overscroll-contain rounded-none px-xl pt-none")}>{children}</div>
      <SheetPrimitive.Close ref={close} data-slot="sheet-close" className="sr-only">{t("common.close")}</SheetPrimitive.Close>
    </>
  );
}

/** A sheet's head. In a sheet from the bottom it is one row, the title and an action of the sheet's own at the right, that stays while the rest scrolls. */
function SheetHeader({ className, ...props }: ComponentProps<"div">) {
  const bottom = useContext(FromBottom);
  return <div data-slot="sheet-header" className={cn("flex flex-col gap-xs p-md", className, bottom && "sticky top-0 z-10 -mx-xl shrink-0 flex-row items-center justify-between gap-md bg-dialog px-xl pt-none pb-md")} {...props} />;
}

function SheetFooter({ className, ...props }: ComponentProps<"div">) {
  return <div data-slot="sheet-footer" className={cn("mt-auto flex flex-col gap-xs p-md", className)} {...props} />;
}

function SheetTitle({ className, ...props }: ComponentProps<typeof SheetPrimitive.Title>) {
  const bottom = useContext(FromBottom);
  return <SheetPrimitive.Title data-slot="sheet-title" className={cn("text-title font-semibold text-foreground", className, bottom && "px-none pt-none text-headline font-semibold text-foreground")} {...props} />;
}

function SheetDescription({ className, ...props }: ComponentProps<typeof SheetPrimitive.Description>) {
  return <SheetPrimitive.Description data-slot="sheet-description" className={cn("text-body text-subtle-foreground", className)} {...props} />;
}

export { Sheet, SheetClose, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle, SheetTrigger };
