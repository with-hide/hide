// The files an operator's message in a session's conversation attached, as the phone reads them from what the agent recorded: each
// file a composer typed before the words as a quoted path, and each file the agent recorded beside them by its path (`files`, as
// Codex does around an image). Each is the desktop's sent file (`sentAttachment`), so a picture shows the thumbnail this page kept
// when it sent it (`keepSent`) or is read back by the name Hide kept it under (`useSentPictures`). A message whose images the agent
// kept without any path names no file: each image is a photo with no name, never tied to an upload by its order or its count.

import { sentAttachment, sentWords, type SentAttachment } from "../deskComposer";
import type { ConversationMessage } from "./protocol";

/**
 * The files an operator's message attached and the words after them: the quoted paths before its words and the files the agent
 * recorded beside them, each the desktop's sent file; where it names none, each image the agent recorded as a photo named `photo`.
 */
export function messageFiles(message: ConversationMessage, photo: string): { files: SentAttachment[]; words: string } {
  const typed = sentWords(message.text);
  const files = [...typed.files, ...(message.files ?? []).map((path) => sentAttachment(path))];
  const words = typed.words;
  // The agent's own limit on a message's images bounds them (Claude takes 100 at most).
  if (files.length === 0 && message.images) return { files: Array.from({ length: message.images }, () => ({ name: photo, size: null, preview: null, stored: null })), words };
  return { files, words };
}
