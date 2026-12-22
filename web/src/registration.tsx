// One registration Add a project sends, and the answer it waits for. Every
// way of adding (Browse folder, a device's path, Create new project) sends one
// `create_workspace` and reads the answer the same way: the registrations
// growing closes the dialog, and a refusal (hided's `path_refused`, the core's
// error, worded by its kind, or the one the shell can see itself) stays inside
// it, naming the folder. A folder outside home is answered with a question
// rather than a refusal, hided's or the device's alike (PRD wsl-device B15),
// about the folder the answer names: the one sent, or the root of the project
// outside home it belongs to, which is what a registration adds.

import { useEffect, useState } from "react";
import { addedProject, folderLabel, onCDrive, projectIdsOn, refusalText, trimFolder } from "./addProject";
import { Button } from "./components/ui/button";
import { useInterfaceTranslation } from "./i18n/client";
import { Status } from "./components/settings-rows";
import type { WorkspaceRegistration } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { coreErrorText } from "./coreError";
import { useErrorSince } from "./errorSince";

/**
 * A folder sent as `create_workspace`, with the ids of its device's projects
 * then (`projectIdsOn`): a new id is the answer, whatever else was removed
 * meanwhile, and whichever spelling (canonical, or a device's own) the
 * registration keeps; a temporary project the add takes counts as new.
 */
type Sent = { device: string; path: string; at: number; known: ReadonlySet<string> };

export type Shown = { path: string; reason: string; text: string; home?: boolean };

/** The core's kind for a device helper's answer that its folder is outside that device's home. */
const DEVICE_ASKS = "workspace.create_refused.needs_confirmation";

export type Registration = {
  sent: Sent | null;
  /** The refusal the dialog shows, whoever answered it. */
  shown: Shown | null;
  /** Sent and not answered yet. */
  pending: boolean;
  /** Sends one registration through `dispatch`, forgetting any earlier answer. */
  send: (device: string, path: string, dispatch: () => void) => void;
  /** A refusal the shell tells itself, before anything is sent. */
  refuse: (path: string, reason: string) => void;
  /** Forgets what was sent and answered, as a new host or view does. */
  reset: () => void;
};

/**
 * `onAdded` hears the project the registration added, as the dialog closes on it, for a surface that opened
 * the dialog to take the project (`AddProjectOpener`).
 */
export function useRegistration(registrations: readonly WorkspaceRegistration[], onAdded?: (project: WorkspaceRegistration) => void): Registration {
  const { t } = useInterfaceTranslation();
  const pathRefusal = useShellStore((s) => s.pathRefusal);
  const [sent, setSent] = useState<Sent | null>(null);
  const [shellRefusal, setShellRefusal] = useState<{ path: string; reason: string } | null>(null);
  const coreError = useErrorSince(sent?.at ?? null, ["workspace.create", "workspace.remove_in_flight", "workspace.control_unavailable"]);
  const hided = sent && pathRefusal?.kind === "create_workspace" && pathRefusal.path === sent.path ? pathRefusal : null;
  const shown = shellRefusal
    ? { ...shellRefusal, text: refusalText(shellRefusal.reason, t) }
    : sent && hided
      ? { path: hided.confirm ?? sent.path, reason: hided.reason, text: refusalText(hided.reason, t, hided.home === true), ...(hided.home ? { home: true } : {}) }
      : sent && coreError
        ? coreError.kind === "workspace.create_registered"
          ? { path: sent.path, reason: "already_registered", text: refusalText("already_registered", t) }
          : coreError.kind === DEVICE_ASKS
            ? { path: coreError.confirm ?? sent.path, reason: "needs_confirmation", text: refusalText("needs_confirmation", t, coreError.home === true), ...(coreError.home ? { home: true } : {}) }
            : { path: sent.path, reason: coreError.kind, text: coreErrorText(coreError, t, "coreError.project.addFailed") }
        : null;

  // The project appearing is the answer; the dialog closes on it. Once the add was answered with a refusal or a
  // question, only its own folder is: another project that appears then is another add's and leaves the question up.
  const added = sent === null ? undefined : addedProject(sent.device, sent.known, shown === null ? registrations : registrations.filter((row) => trimFolder(row.path) === sent.path));
  useEffect(() => {
    if (!added) return;
    onAdded?.(added);
    useUiStore.getState().closeOverlay("add_project");
    // Once per project added: the callback is the holder's and may be a new function each render.
  }, [added?.id]);

  return {
    sent,
    shown,
    pending: sent !== null && shown === null,
    send: (device, path, dispatch) => {
      setShellRefusal(null);
      useShellStore.getState().clearPathRefusal();
      setSent({ device, path, at: Date.now(), known: projectIdsOn(device, registrations) });
      dispatch();
    },
    refuse: (path, reason) => {
      setSent(null);
      setShellRefusal({ path, reason });
    },
    reset: () => {
      setSent(null);
      setShellRefusal(null);
    },
  };
}

/**
 * `Adding <folder>…` while a registration is pending, then the refusal naming the folder. A folder
 * outside home is asked about once instead, with `onConfirm` sending it again with the operator's
 * confirmation, and with the line that a folder on the PC's C drive may be slow in WSL; `drives` is
 * where the host shows the PC's drives when it is a WSL device.
 */
export function RegistrationStatus({
  registration,
  onConfirm,
  drives,
}: {
  registration: Registration;
  onConfirm?: (path: string) => void;
  drives?: string | null;
}) {
  const { t } = useInterfaceTranslation();
  const { sent, shown, pending } = registration;
  return (
    <>
      {pending && sent ? (
        <Status tone="pending" data-registration-pending="true">
          {t("registration.adding", { folder: folderLabel(sent.path) })}
        </Status>
      ) : null}
      {shown && shown.reason === "needs_confirmation" && onConfirm ? (
        // One light box: the question, then the path with its Add, the question's primary action, at the right.
        <div className="flex min-w-0 flex-col gap-xs rounded-md bg-secondary p-md" data-registration-confirm={shown.path}>
          <Status tone="warn">{shown.text}</Status>
          {onCDrive(shown.path, drives) ? (
            <span className="text-body text-muted-foreground" data-registration-slow="true">
              {t("addProject.slowDrive")}
            </span>
          ) : null}
          <div className="flex min-w-0 items-center gap-sm">
            <span className="min-w-0 flex-1 break-all font-mono text-caption text-muted-foreground">{shown.path}</span>
            <Button autoFocus onClick={() => onConfirm(shown.path)} data-registration-confirm-add="true">
              {t("common.add")}
            </Button>
          </div>
        </div>
      ) : shown ? (
        <div role="alert" className="flex min-w-0 flex-col gap-xxs" data-registration-reason={shown.reason} data-registration-path={shown.path}>
          <Status tone="error">{shown.text}</Status>
          <span className="break-all font-mono text-caption text-muted-foreground">{shown.path}</span>
        </div>
      ) : null}
    </>
  );
}
