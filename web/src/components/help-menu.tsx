// The sidebar footer's Help menu (PRD sidebar-titlebar-refresh D-11, D-12,
// B13, B14): the shortcut sheet with its chord, the practice window, Copy
// diagnostics with the same text as Settings' About, the repository's
// new-issue page in the default browser, and the version, a line to read
// rather than an action. While an update of this app is ready (PRD auto-update
// D-03, B15) a dot sits on the menu's button and the menu opens with the ready
// version and Restart now; the ↑ button and its card beside Help are
// `update-ready.tsx`. Nothing else of this app's update shows here (D-21).
// While the window shows another computer's screen, the menu is that
// computer's (issue 3786): its version, its update history and its
// diagnostics, led by what can be done about a Hide older than this one.

import { CircleHelpIcon, LoaderCircleIcon } from "lucide-react";
import { useState } from "react";
import type { Actions } from "../actions";
import { computerName, shownComputer } from "../computers";
import { hostBridge } from "../host";
import { appUpdateUnconfirmed, type Peer } from "../pairing";
import { behind, historyVersion, keptOverSsh, updateBox } from "../peerUpdate";
import { useUiStore } from "../ui";
import { useInterfaceTranslation } from "../i18n/client";
import { openPractice } from "../practice/channel";
import { diagnosticsInputOf, diagnosticsText } from "../settings";
import { commandLabel } from "../shortcutLabels";
import { useShellStore } from "../store";
import { readyVersion, restartIntoUpdate, useUpdateStatus } from "../updates";
import { openUpdateHistory, updateHistoryAvailable, useReleaseNotes } from "../whatsNew";
import { Button } from "./ui/button";
import { DropdownMenu, DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuShortcut, DropdownMenuTrigger } from "./ui/dropdown-menu";
import { Hint } from "./ui/tooltip";
import { hintSide, menuSide, type MenuPlace } from "./menu-place";

/** Where Report an issue goes: the repository's new-issue page. */
export const NEW_ISSUE_URL = "https://github.com/with-hide/hide/issues/new";

/** How long `Copied` stays beside Copy diagnostics. */
const COPIED_SHOWN_MS = 1500;

export function HelpMenu({ actions, place = "footer" }: { actions: Actions; place?: MenuPlace }) {
  const { t } = useInterfaceTranslation();
  const version = useShellStore((s) => s.daemon?.version ?? null);
  // The computer whose screen this window shows: Help is that computer's.
  const screen = useUiStore((s) => s.remoteScreen);
  const peer = useShellStore((s) => shownComputer(s.rest, screen));
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const kept = useShellStore((s) => keptOverSsh(s.rest, peer));
  const there = peer && screen !== null ? { peer, device: screen, name: computerName(devices, peer, t), kept } : null;
  const older = there !== null && behind(there.peer, kept);
  const ownReady = readyVersion(useUpdateStatus());
  const ready = there ? null : ownReady;
  const releaseNotes = useReleaseNotes(actions.openLink.bind(actions));
  const label = older && there ? `${t("sidebar.help")} · ${t("sidebar.help.peerOlder", { name: there.name })}` : ready ? `${t("sidebar.help")} · ${t("sidebar.help.updateReady")}` : t("sidebar.help");
  const theirVersion = there?.peer.hide?.version ?? null;
  const chord = useShellStore((s) => commandLabel("shortcuts", s.rest?.ui_state));
  const [copy, setCopy] = useState<"idle" | "copied" | "failed">("idle");
  const copyDiagnostics = (event: Event) => {
    // The menu stays open so the outcome is read where it was asked for (B14).
    event.preventDefault();
    const text = diagnosticsText(diagnosticsInputOf(useShellStore.getState(), navigator.userAgent));
    void actions.copyText(text, "diagnostics").then((copied) => {
      if (!copied) return setCopy("failed");
      setCopy("copied");
      window.setTimeout(() => setCopy((now) => (now === "copied" ? "idle" : now)), COPIED_SHOWN_MS);
    });
  };
  return (
    <DropdownMenu onOpenChange={(open) => (open ? setCopy("idle") : undefined)}>
      <Hint label={label} side={hintSide(place)}>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon-sm" aria-label={label} data-help-menu-trigger="true" className="relative">
            <CircleHelpIcon />
            {older && there ? (
              <span role="img" aria-label={t("sidebar.help.peerOlder", { name: there.name })} className="absolute right-xxs top-xxs size-(--size-tab-status-dot) rounded-full bg-warning" data-help-update-dot="peer" />
            ) : ready ? (
              <span role="img" aria-label={t("sidebar.help.updateReady")} className="absolute right-xxs top-xxs size-(--size-tab-status-dot) rounded-full bg-primary" data-help-update-dot="true" />
            ) : null}
          </Button>
        </DropdownMenuTrigger>
      </Hint>
      <DropdownMenuContent align="end" side={menuSide(place)} aria-label={t("sidebar.help")} data-help-menu="true" data-help-computer={there?.peer.device_id ?? ""}>
        {there ? <PeerUpdateBox peer={there.peer} kept={there.kept} name={there.name} ours={version} actions={actions} /> : null}
        {ready ? (
          <>
            {/* The ready update leads the menu: what is ready, what a restart keeps, its notes and Restart now. */}
            <div className="m-xxs flex flex-col gap-xs rounded-sm border border-primary/30 bg-primary/10 p-sm" data-help-update-block={ready}>
              <div className="flex items-center gap-xs font-medium text-foreground">
                <span aria-hidden="true" className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-primary" />
                {t("sidebar.help.updateLine", { version: ready })}
              </div>
              <div className="flex flex-wrap items-center gap-xxs text-caption text-subtle-foreground">
                <span>{t("sidebar.help.updateKeep")}</span>
                <span aria-hidden="true">·</span>
                <DropdownMenuItem className="p-0 text-caption text-subtle-foreground underline focus:bg-transparent focus:text-foreground" onSelect={() => releaseNotes(ready)} data-help-update-notes="true">
                  {t("sidebar.updateCard.releaseNotes")}
                </DropdownMenuItem>
              </div>
              <DropdownMenuItem className="self-start bg-primary px-sm font-medium text-primary-foreground focus:bg-primary/90 focus:text-primary-foreground" onSelect={restartIntoUpdate} data-help-update={ready}>
                {t("settings.update.restartNow")}
              </DropdownMenuItem>
            </div>
          </>
        ) : null}
        <DropdownMenuItem data-help-item="shortcuts" onSelect={() => actions.openShortcuts()}>
          {t("sidebar.help.shortcuts")}
          {chord ? <DropdownMenuShortcut>{chord}</DropdownMenuShortcut> : null}
        </DropdownMenuItem>
        <DropdownMenuItem data-help-item="practice" onSelect={() => openPractice()}>
          {t("sidebar.help.practice")}
        </DropdownMenuItem>
        {updateHistoryAvailable() ? (
          <DropdownMenuItem data-help-item="update_history" onSelect={() => (theirVersion !== null ? releaseNotes(historyVersion(theirVersion)) : openUpdateHistory())}>
            {t("whatsNew.history")}
          </DropdownMenuItem>
        ) : null}
        {there ? (
          // That computer's own page copies its diagnostics once the menu
          // over its screen closed; a build from before cannot be asked.
          there.peer.hide?.tells === true && hostBridge()?.remoteScreens?.copyDiagnostics ? (
            <DropdownMenuItem data-help-item="copy_diagnostics" onSelect={() => hostBridge()?.remoteScreens?.copyDiagnostics?.(there.device)}>
              {t("settings.copyDiagnostics")}
            </DropdownMenuItem>
          ) : null
        ) : (
        <DropdownMenuItem data-help-item="copy_diagnostics" onSelect={copyDiagnostics}>
          {t("settings.copyDiagnostics")}
          {copy === "copied" ? (
            <span role="status" className="ml-auto text-caption text-success" data-help-copied="true">
              {t("common.copied")}
            </span>
          ) : copy === "failed" ? (
            <span role="alert" className="ml-auto text-caption text-destructive" data-help-copy-failed="true">
              {t("sessions.copyFailed")}
            </span>
          ) : null}
        </DropdownMenuItem>
        )}
        <DropdownMenuItem data-help-item="report_issue" onSelect={() => actions.openLink(NEW_ISSUE_URL, true)}>
          {t("sidebar.help.reportIssue")}
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        {there ? (
          <DropdownMenuLabel className="font-mono text-caption font-normal text-muted-foreground" data-help-version={theirVersion ?? ""}>
            {t("sidebar.help.peerVersion", { name: there.name, version: theirVersion ?? t("settings.unavailable") })}
          </DropdownMenuLabel>
        ) : (
          <DropdownMenuLabel className="font-mono text-caption font-normal text-muted-foreground" data-help-version={version ?? ""}>
            {`hide ${version ?? t("settings.unavailable")}`}
          </DropdownMenuLabel>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * What Help leads with on the screen of a computer whose Hide is older than
 * this one's (issue 3786; `updateBox`): its version and this
 * one's, what an update keeps, the update and the choice to keep it matched
 * for an official install that updates itself; where it stands once asked;
 * and the one line saying to update or install it there for one that takes
 * no update from here.
 */
function PeerUpdateBox({ peer, kept, name, ours, actions }: { peer: Peer; kept: boolean; name: string; ours: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const box = updateBox(peer, kept);
  if (!box) return null;
  const line =
    box.kind === "source"
      ? t("sidebar.help.peerSourceLine", { name, version: box.version })
      : box.kind === "manual"
        ? t("sidebar.help.peerVersionLine", { name, version: box.version })
        : t("sidebar.help.peerUpdateLine", { name, from: box.version, to: ours ?? "" });
  const says =
    box.kind === "source"
      ? t("sidebar.help.peerSource")
      : box.kind === "manual"
        ? t("sidebar.help.peerManual")
        : box.kind === "failed"
          ? t(appUpdateUnconfirmed(peer.update) ? "sidebar.help.peerUnconfirmed" : "sidebar.help.peerFailed", { reason: t(box.reason) })
          : box.kind === "updating"
            ? `${t("sidebar.help.peerUpdating")} · ${t("sidebar.help.updateKeep")}`
            : t("sidebar.help.updateKeep");
  // The menu stays open, so where the ask goes is read where it was made.
  const update = (event: Event) => {
    event.preventDefault();
    actions.pairing("update", { device: peer.key });
  };
  const match = (event: Event, on: boolean) => {
    event.preventDefault();
    actions.pairing("auto_match", { device: peer.key, on });
  };
  return (
    <div className="m-xxs flex flex-col gap-xs rounded-sm border border-warning/30 bg-warning/10 p-sm" data-help-peer-update={box.kind}>
      <div className="flex items-center gap-xs font-medium text-foreground">
        <span aria-hidden="true" className="size-(--size-tab-status-dot) shrink-0 rounded-full bg-warning" />
        {line}
      </div>
      <div className="flex items-center gap-xxs break-keep text-caption text-subtle-foreground">
        {box.kind === "updating" ? <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 motion-safe:animate-spin" /> : null}
        <span>{says}</span>
      </div>
      {box.kind === "update" || box.kind === "failed" ? (
        <>
          <DropdownMenuItem className="self-start bg-primary px-sm font-medium text-primary-foreground focus:bg-primary/90 focus:text-primary-foreground" onSelect={update} data-help-peer-update-go={peer.device_id}>
            {box.kind === "failed" ? t("sidebar.help.peerRetry") : t("sidebar.help.peerUpdate", { name })}
          </DropdownMenuItem>
          <DropdownMenuCheckboxItem indicator="box" className="text-caption" checked={box.autoMatch} onSelect={(event) => match(event, !box.autoMatch)} data-help-peer-auto-match={box.autoMatch ? "on" : "off"}>
            {t("sidebar.help.peerAutoMatch")}
          </DropdownMenuCheckboxItem>
        </>
      ) : null}
    </div>
  );
}

