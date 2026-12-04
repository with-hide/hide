import { createContext, useContext, type ReactNode } from "react";

// A floating surface (menu, popover, select, tooltip) draws --popover over the
// page and --popover-nested inside a modal, where it stands above --dialog.
// React context crosses the portal a floating part renders through, which a
// CSS variable set on the modal would not.

const InModal = createContext(false);

export const modalSurfaceClass = "border-dialog-border bg-dialog shadow-modal";
export const modalCardClass = `${modalSurfaceClass} rounded-lg dark:rounded-dialog`;

/** Wraps a modal's content, so a floating surface opened from it draws one step above it. */
export function ModalSurface({ children }: { children: ReactNode }) {
  return <InModal.Provider value>{children}</InModal.Provider>;
}

/** The class a floating surface adds to its content: inside a modal, --popover becomes --popover-nested. */
export function useFloatingSurface(): string | undefined {
  return useContext(InModal) ? "[--popover:var(--popover-nested)]" : undefined;
}
