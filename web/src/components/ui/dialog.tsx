import { Dialog as DialogPrimitive } from "radix-ui";
import { XIcon } from "lucide-react";
import { useRef, type ComponentProps } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { LayerRoot, useLayerOpen, useLayerRootOpen, useReturnFocus } from "./layer";
import { modalCardClass, ModalSurface } from "./floating-surface";

/** Radix's dialog root, with its open state joined to the shell's Escape layers. */
function Dialog({ open, defaultOpen, onOpenChange, baseEscape = false, ...props }: ComponentProps<typeof DialogPrimitive.Root> & { baseEscape?: boolean }) {
  const [current, change] = useLayerOpen(open, defaultOpen, onOpenChange, baseEscape);
  return <LayerRoot value={current}><DialogPrimitive.Root data-slot="dialog" open={current} onOpenChange={change} {...props} /></LayerRoot>;
}

function DialogTrigger(props: ComponentProps<typeof DialogPrimitive.Trigger>) {
  return <DialogPrimitive.Trigger data-slot="dialog-trigger" {...props} />;
}

function DialogClose(props: ComponentProps<typeof DialogPrimitive.Close>) {
  return <DialogPrimitive.Close data-slot="dialog-close" {...props} />;
}

function DialogOverlay({ className, ...props }: ComponentProps<typeof DialogPrimitive.Overlay>) {
  return <DialogPrimitive.Overlay data-slot="dialog-overlay" className={cn("fixed inset-0 z-50 bg-scrim", className)} {...props} />;
}

/** A modal's box: a card in the middle of the window, or a picture's viewer that fills it with no box at all. */
const CONTENT = {
  dialog: `fixed left-1/2 top-1/2 z-50 flex max-h-[calc(100%-var(--spacing-xxl))] w-(--size-worktree-dialog) max-w-[calc(100%-var(--spacing-xxl))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden border text-body text-popover-foreground outline-none ${modalCardClass}`,
  viewer: "fixed inset-0 z-50 flex flex-col text-body text-foreground outline-none",
} as const;

/**
 * The modal surface. Closing hands the keyboard back to whatever held it when
 * the dialog opened, a terminal included, or to `returnFocusTo` when its owner
 * names the place. `initialFocus="container"` focuses
 * the surface itself, so an irreversible choice has no default (design 6).
 * `variant="viewer"` is a picture opened large over the place it came from:
 * the content fills the window with no surface of its own, and the scrim
 * under it also blurs what is behind it; every other modal is a card that
 * only dims it.
 */
function DialogContent({
  className,
  children,
  showCloseButton = false,
  initialFocus = "first",
  onOpenAutoFocus,
  onCloseAutoFocus,
  returnFocusTo,
  variant = "dialog",
  ...props
}: ComponentProps<typeof DialogPrimitive.Content> & { showCloseButton?: boolean; initialFocus?: "first" | "container"; returnFocusTo?: () => HTMLElement | null; variant?: keyof typeof CONTENT }) {
  const { t } = useInterfaceTranslation();
  const surface = useRef<HTMLDivElement>(null);
  const returnFocus = useReturnFocus(useLayerRootOpen(), returnFocusTo ? { target: returnFocusTo, within: () => surface.current } : undefined);
  return (
    <ModalSurface>
      <DialogPrimitive.Portal>
        <DialogOverlay className={variant === "viewer" ? "backdrop-blur-(--blur-scrim)" : undefined} />
        <DialogPrimitive.Content
          ref={surface}
          data-slot="dialog-content"
          data-modal-surface="true"
          className={cn(CONTENT[variant], className)}
          onOpenAutoFocus={(event) => {
            onOpenAutoFocus?.(event);
            if (event.defaultPrevented || initialFocus !== "container") return;
            event.preventDefault();
            surface.current?.focus();
          }}
          onCloseAutoFocus={(event) => {
            onCloseAutoFocus?.(event);
            if (!event.defaultPrevented) returnFocus(event);
          }}
          {...props}
        >
          {children}
          {showCloseButton ? (
            <DialogPrimitive.Close
              data-slot="dialog-close"
              aria-label={t("common.close")}
              className="absolute right-md top-md rounded-xs text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring [&_svg]:size-(--size-icon)"
            >
              <XIcon />
            </DialogPrimitive.Close>
          ) : null}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </ModalSurface>
  );
}

function DialogHeader({ className, ...props }: ComponentProps<"div">) {
  return <div data-slot="dialog-header" className={cn("flex flex-col gap-xs px-lg pt-lg", className)} {...props} />;
}

function DialogBody({ className, ...props }: ComponentProps<"div">) {
  return <div data-slot="dialog-body" className={cn("min-h-0 flex-1 overflow-auto px-lg py-md", className)} {...props} />;
}

/**
 * A quiet button (ghost) that opens or closes a row keeps its padding inside the row: its word, not its
 * invisible box, lines up with the text above, so it stands on the same left (or right) edge as the body.
 */
const QUIET_EDGE = "[&>[data-variant=ghost][data-size=default]:first-child]:-ml-md [&>[data-variant=ghost][data-size=sm]:first-child]:-ml-sm [&>[data-variant=ghost][data-size=default]:last-child]:-mr-md [&>[data-variant=ghost][data-size=sm]:last-child]:-mr-sm";

function DialogFooter({ className, ...props }: ComponentProps<"div">) {
  return <div data-slot="dialog-footer" className={cn("flex flex-wrap items-center justify-end gap-sm px-lg pb-lg", QUIET_EDGE, className)} {...props} />;
}

function DialogTitle({ className, ...props }: ComponentProps<typeof DialogPrimitive.Title>) {
  return <DialogPrimitive.Title data-slot="dialog-title" className={cn("text-title font-semibold text-foreground", className)} {...props} />;
}

function DialogDescription({ className, ...props }: ComponentProps<typeof DialogPrimitive.Description>) {
  return <DialogPrimitive.Description data-slot="dialog-description" className={cn("text-body text-subtle-foreground", className)} {...props} />;
}

export { Dialog, DialogBody, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogOverlay, DialogTitle, DialogTrigger };
