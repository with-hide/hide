// What Hide's own page may ask Electron for: the clipboard, and the microphone for dictation (docs/ui-behavior/
// voice-input.md), sound only. A camera, a screen, a location or a notification is refused, as is any permission a
// page that is not Hide's asks for; the caller decides which page is Hide's.

/** The clipboard reads and writes the shell's copy and paste use. */
export const CLIPBOARD_PERMISSIONS: ReadonlySet<string> = new Set(["clipboard-read", "clipboard-sanitized-write"]);

/** A request's details as Electron gives them; a `media` request's `mediaTypes` names what it would capture. */
export type RequestDetails = object & { mediaTypes?: readonly string[] };

/** A check's details as Electron gives them; `mediaType` names what a `media` check is about. */
export type CheckDetails = { mediaType?: string };

/** Whether Hide's own page may have `permission`: the clipboard, or a capture of sound alone. */
export function shellRequestAllowed(permission: string, details: RequestDetails): boolean {
  if (CLIPBOARD_PERMISSIONS.has(permission)) return true;
  if (permission !== "media") return false;
  const kinds = "mediaTypes" in details && Array.isArray(details.mediaTypes) ? details.mediaTypes : [];
  return kinds.length > 0 && kinds.every((kind) => kind === "audio");
}

/** Whether Hide's own page holds `permission` when it asks without requesting: the same rule, a check naming one kind. */
export function shellCheckAllowed(permission: string, details: CheckDetails): boolean {
  if (CLIPBOARD_PERMISSIONS.has(permission)) return true;
  return permission === "media" && details.mediaType === "audio";
}
