// The files of a reply as the phone draws them on its box while they upload (Doop 08): the session's reply bar and a Hide Bot box. A
// photo is its thumbnail; any other file is its mark, name and size. Once sent, a message draws them with the desktop's parts
// (`SentFileList`). Drawn from values only, so a practice chapter draws the same parts.

import { CircleAlertIcon, ImageIcon, PlusIcon, XIcon } from "lucide-react";
import { FileMark } from "../components/file-mark";
import { Button } from "../components/ui/button";
import { fileIcon } from "../fileIcons";
import { formatBytes } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { DrawnFile, FileNotice } from "./uploads";

function useSize(): (bytes: number) => string {
  const { i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return (bytes) => formatBytes(language, bytes);
}

/** The `+` that opens the system's picker, at the start of the reply field. */
export function AttachButton({ onPick, disabled }: { onPick: () => void; disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button type="button" variant="ghost" size="icon" aria-label={t("mobile.attach.add")} disabled={disabled} data-phone-attach="true" className="size-(--size-touch-target) shrink-0 rounded-full text-muted-foreground" onClick={onPick}>
      <PlusIcon aria-hidden="true" className="size-(--size-icon-lg)" />
    </Button>
  );
}

/** A file that was in stays drawn so while the computer is asked whether it still has it. */
const drawn = (file: DrawnFile): DrawnFile["state"] => (file.lost === "kept" ? "ready" : file.state);

/** The band under a file's mark while its bytes go up. */
function Band({ file }: { file: DrawnFile }) {
  if (drawn(file) !== "uploading" && file.state !== "preparing") return null;
  const share = file.size > 0 ? Math.round((file.sent / file.size) * 100) : 0;
  return (
    <span className="absolute inset-x-xs bottom-xs h-xxs overflow-hidden rounded-full bg-border" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={share}>
      <span className="block h-full rounded-full bg-agent-working" style={{ width: `${share}%` }} />
    </span>
  );
}

/** The `×` at a file's corner: only that file leaves. Its press reaches the touch target past the small circle it draws. */
function RemoveButton({ name, onRemove }: { name: string; onRemove: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Button type="button" variant="ghost" size="icon" aria-label={t("mobile.attach.remove", { name })} data-phone-attach-remove={name} className="absolute -top-md -right-md size-(--size-touch-target) rounded-full hover:bg-transparent" onClick={onRemove}>
      <span className="flex size-(--size-icon-lg) items-center justify-center rounded-full border border-border bg-secondary text-foreground">
        <XIcon aria-hidden="true" className="size-(--size-icon-sm)" />
      </span>
    </Button>
  );
}

function ComposerItem({ file, onRemove, onRetry }: { file: DrawnFile; onRemove: () => void; onRetry: () => void }) {
  const { t } = useInterfaceTranslation();
  const size = useSize();
  const failed = file.state === "failed";
  const mark = failed ? (
    <CircleAlertIcon aria-hidden="true" className="size-(--size-icon-lg) text-destructive" />
  ) : file.kind === "photo" ? (
    <ImageIcon aria-hidden="true" className="size-(--size-icon-lg) text-muted-foreground" />
  ) : (
    <FileMark icon={fileIcon(file.name)} className="size-(--size-icon-lg)" />
  );
  const face =
    file.kind === "photo" && file.thumb && !failed ? (
      <span className="relative block size-(--size-mobile-attach-thumb) overflow-hidden rounded-md border border-border bg-secondary">
        <img src={file.thumb} alt="" className={cn("size-full object-cover", drawn(file) !== "ready" && "opacity-(--opacity-dimmed)")} />
        <Band file={file} />
      </span>
    ) : (
      <span className={cn("flex h-(--size-mobile-attach-thumb) max-w-(--size-mobile-attach-chip) items-center gap-sm rounded-lg border bg-card pr-md pl-xs", failed ? "border-destructive" : "border-border")}>
        <span className="relative flex size-(--size-touch-target) shrink-0 items-center justify-center rounded-md bg-secondary">
          {mark}
          <Band file={file} />
        </span>
        <span className="min-w-0 text-left">
          <span className="block truncate text-body text-foreground">{file.name}</span>
          <span className={cn("block text-caption text-muted-foreground", !failed && "font-mono")}>{failed ? t("mobile.attach.retry") : file.size > 0 ? size(file.size) : " "}</span>
        </span>
      </span>
    );
  return (
    <li className="relative shrink-0 pt-xs pr-xs" data-phone-attached={drawn(file)}>
      {failed ? (
        <Button type="button" variant="ghost" className="h-auto rounded-lg p-none hover:bg-transparent" aria-label={t("mobile.attach.retryNamed", { name: file.name })} onClick={onRetry}>
          {face}
        </Button>
      ) : (
        <span aria-label={file.name} role="img">{face}</span>
      )}
      <RemoveButton name={file.name} onRemove={onRemove} />
    </li>
  );
}

/** The files on the reply bar, in the order picked, scrolled sideways when they pass the width. */
export function ComposerFiles({ files, onRemove, onRetry }: { files: readonly DrawnFile[]; onRemove: (id: string) => void; onRetry: (id: string) => void }) {
  const { t } = useInterfaceTranslation();
  if (files.length === 0) return null;
  return (
    <ul className="-mx-lg flex gap-md overflow-x-auto px-lg pb-xs" aria-label={t("mobile.attach.files")} data-phone-attachments="true">
      {files.map((file) => (
        <ComposerItem key={file.id} file={file} onRemove={() => onRemove(file.id)} onRetry={() => onRetry(file.id)} />
      ))}
    </ul>
  );
}

/** The line's words for a file the computer refused, by its code (`hided/src/attachments.rs`): it has no room, or could not write it; for one the phone stopped, since the link kept dropping under it (`cut`); any other is an upload that went wrong on the way. */
const REFUSED = { staging_full: "mobile.attach.failedFull", stage_failed: "mobile.attach.failedSave", cut: "mobile.attach.cut" } as const;
const LEFT_OUT = {
  too_large: "mobile.attach.tooLarge", too_many: "mobile.attach.tooMany", too_much: "mobile.attach.tooMuch", too_held: "mobile.attach.tooHeld",
  unreadable: "mobile.attach.unreadable", photo_failed: "mobile.attach.photoFailed", photo_kind: "mobile.attach.photoKind",
} as const;

/** The lines under the files: why one is red, how many are in while the others go up again, and what was left out and why. */
export function FileNoticeLines({ notices }: { notices: readonly FileNotice[] }) {
  const { t } = useInterfaceTranslation();
  const size = useSize();
  const text = (notice: FileNotice): string => {
    if (notice.kind === "daily_limit") return t("mobile.attach.dailyLimit");
    if (notice.kind === "again") return t("mobile.attach.again", { in: notice.in, of: notice.of });
    if (notice.kind === "failed") return t(notice.reason !== null && notice.reason in REFUSED ? REFUSED[notice.reason as keyof typeof REFUSED] : "mobile.attach.failed", { name: notice.name });
    return t(LEFT_OUT[notice.kind], { name: notice.files.map((file) => (notice.kind === "too_large" ? `${file.name} (${size(file.size)})` : file.name)).join(", "), left: notice.files.length });
  };
  return notices.map((notice) => (
    <p key={notice.kind} className={cn("pb-xs break-keep text-body", notice.kind === "daily_limit" || notice.kind === "failed" ? "text-destructive" : "text-muted-foreground")} role="status" data-phone-attach-notice={notice.kind}>
      {text(notice)}
    </p>
  ));
}
