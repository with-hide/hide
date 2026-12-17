import { createContext, useEffect, useMemo, useRef, useState } from "react";
import { findAnswerPaths, writtenPaths, type AnswerFolder, type AnswerPlace, type FoundAnswerPath } from "../../answerPaths";
import { fileIcon } from "../../fileIcons";
import { holdsCommandKey } from "../../host";
import { cn } from "../../lib/utils";
import type { MarkdownChip } from "../../MarkdownText";
import { localDeviceId } from "../../snapshot";
import { useShellStore } from "../../store";
import { FileMark } from "../file-mark";
import { Button } from "../ui/button";
import { Hint } from "../ui/tooltip";
import { UnseenMark } from "./desk-job-card";
import { PreviewTile } from "./preview-tile";
import { useSessionChipBridge } from "./session-chip";

const LOOK = "inline-flex max-w-full min-w-0 items-center gap-xxs rounded-xs bg-secondary px-xxs align-middle text-foreground hover:bg-accent";

function fileName(path: string): string {
  return path.replace(/\/+$/, "").split("/").pop() || path;
}

/**
 * A file an answer names (feedback 2 frame M [2]), drawn as the session chip
 * is (its kind's icon and its name). A project's file shows its tile and
 * full path under the pointer, a file outside every project its path. A
 * press reports the file and whether ⌘ (Ctrl off macOS) was held; where it
 * opens is `actions.openFileLink`'s, as a terminal's link to it. A file a bot
 * or its sessions opened that no one looked at yet carries 개요's 볼 것 mark,
 * as its row in 개요's files does (operator decision 2026-12-17).
 */
export function FilePathChip({ file, onOpen }: { file: FoundAnswerPath; onOpen: (file: FoundAnswerPath, external: boolean) => void }) {
  const name = fileName(file.path);
  const unseen = useShellStore((s) => file.kind === "project" && unseenFile(s.deskJobs?.glance.files ?? null, file.device, file.path, localDeviceId(s.rest)));
  const face = (
    <Button variant="text" size="inline" className={cn(LOOK)} data-desk-file-chip={file.kind} data-desk-file-chip-unseen={unseen ? "true" : undefined} onClick={(event) => onOpen(file, holdsCommandKey(event))}>
      <FileMark icon={fileIcon(name)} />
      <span className="truncate">{name}</span>
      {unseen ? <UnseenMark /> : null}
    </Button>
  );
  if (file.kind === "outside") return <Hint label={file.path}>{face}</Hint>;
  return (
    <Hint label={file.path} side="bottom" content={(
      <span className="flex w-(--size-desk-output-thumb) flex-col gap-xxs" data-desk-file-chip-card={file.path}>
        <PreviewTile file={{ id: `file:${file.device}:${file.path}`, label: name, path: file.path, url: null, device: file.device, root: file.root }} named={false} />
        <span className="break-all text-micro text-muted-foreground">{file.path}</span>
      </span>
    )}>
      {face}
    </Hint>
  );
}

/** Whether a View of `path` on `device` that 개요's files list is not looked at yet; a View with no device is this machine's. */
export function unseenFile(files: readonly { seen: boolean; device_id: string | null; path: string | null }[] | null, device: string, path: string, local: string): boolean {
  return files?.some((one) => !one.seen && one.path === path && (one.device_id ?? local) === device) ?? false;
}

/**
 * The chips for the file paths `text` writes, once each is found: a path
 * that names nothing stays words. While the words are still `live` (an
 * answer being written) only its finished lines are read, so a path still
 * being written is never looked up and the paths are read again once per
 * line, not per chunk; nothing is looked up for a session no checkout holds
 * (`place` null).
 */
/** A Hide Bot thread's project folders, which its own words' relative paths are read under (`AnswerPlace.folders`); none elsewhere. */
export const AnswerFolders = createContext<readonly AnswerFolder[]>([]);

/** No file chips, one array, so an answer with no file found keeps its chips array while its words change. */
const NO_FILE_CHIPS: MarkdownChip[] = [];
const NO_FOLDERS: readonly AnswerFolder[] = [];

/** The part of `text` its paths are read from: all of it once written, else up to its last finished line, which streaming never changes again. */
export function settledWords(text: string, live: boolean): string {
  return live ? text.slice(0, text.lastIndexOf("\n") + 1) : text;
}

export function useFilePathChips(text: string, place: AnswerPlace | null, live: boolean, onOpen: (file: FoundAnswerPath, external: boolean) => void): MarkdownChip[] {
  const bridge = useSessionChipBridge();
  const latest = useRef(onOpen);
  latest.current = onOpen;
  // A string is compared by its value, so a chunk that finishes no line reads no paths again.
  const settled = settledWords(text, live);
  const written = useMemo(() => (!place ? [] : writtenPaths(settled)), [settled, place]);
  const [found, setFound] = useState<Map<string, FoundAnswerPath>>(() => new Map());
  const device = place?.device ?? null;
  const cwd = place?.cwd ?? null;
  // A thread's folders are kept as one value while their content holds (`threadFoldersKey`), so they read again only on a change.
  const folders = place?.folders ?? NO_FOLDERS;
  useEffect(() => {
    if (written.length === 0 || device === null) return undefined;
    let current = true;
    const rest = useShellStore.getState().rest;
    void findAnswerPaths(written.map((one) => one.written), { device, cwd, folders }, rest, localDeviceId(rest)).then((answer) => {
      if (current) setFound(answer);
    });
    return () => {
      current = false;
    };
  }, [written, device, cwd, folders]);
  return useMemo(() => {
    // Built from the finished lines alone, the words streaming does not change, so a chunk that ends no line keeps every chip.
    const chips: MarkdownChip[] = [];
    for (const one of written) {
      const file = found.get(one.written);
      if (!file) continue;
      chips.push({ token: settled.slice(one.from, one.to), at: [one.from], node: bridge(<FilePathChip file={file} onOpen={(chosen, external) => latest.current(chosen, external)} />) });
    }
    return chips.length ? chips : NO_FILE_CHIPS;
  }, [written, found, settled, bridge]);
}
