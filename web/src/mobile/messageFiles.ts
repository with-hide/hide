// The files an operator's message in a session's conversation attached, as the phone reads them from what the agent recorded: each
// file a composer typed before the words as a quoted path, and each file the agent recorded beside them by its path (`files`, as
// Codex does around an image). Each is the desktop's sent file (`sentAttachment`), so a picture shows the thumbnail this page kept
// when it sent it (`keepSent`) or is read back by the name Hide kept it under (`useSentPictures`). A message whose images the agent
// kept without any path names no file: each image is a photo with no name, never tied to an upload by its order or its count.

import { sentAttachment, type SentAttachment } from "../deskComposer";
import type { ConversationMessage } from "./protocol";

/**
 * The files an operator's message attached, read from the front of its words: each a path in double quotes, as the computer types an
 * attached file, then the words, with each file's path as written. A message that does not start with one is all words.
 */
export function attachedOf(text: string): { paths: string[]; words: string } {
  const paths: string[] = [];
  let rest = text;
  for (;;) {
    const match = /^"((?:[^"\\]|\\.)*)"(?: |$)/.exec(rest);
    if (!match) break;
    const path = match[1]!.replace(/\\(.)/g, "$1");
    if (!/^(?:\/|[A-Za-z]:[\\/])/.test(path)) break;
    paths.push(path);
    rest = rest.slice(match[0].length);
  }
  return { paths, words: paths.length > 0 ? rest : text };
}

/**
 * The files an operator's message attached and the words after them: the quoted paths before its words and the files the agent
 * recorded beside them, each the desktop's sent file; where it names none, each image the agent recorded as a photo named `photo`.
 */
export function messageFiles(message: ConversationMessage, photo: string): { files: SentAttachment[]; words: string } {
  const { paths, words } = attachedOf(message.text);
  const files = [...paths, ...(message.files ?? [])].map((path) => sentAttachment(path));
  // The agent's own limit on a message's images bounds them (Claude takes 100 at most).
  if (files.length === 0 && message.images) return { files: Array.from({ length: message.images }, () => ({ name: photo, size: null, preview: null, stored: null })), words };
  return { files, words };
}
