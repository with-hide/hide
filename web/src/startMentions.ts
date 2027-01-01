import { fileWords, mentionAt, type MentionFile } from "./deskComposer";

// The index speaks slash-separated relative paths on every system. A query
// may end in a slash, but no part of it can choose a different root.
function relative(path: string) {
  return !/^(?:~|[a-z]:)|[\\"]|[\r\n]/i.test(path) && path.replace(/\/$/, "").split("/").every((part) => part !== "" && part !== "." && part !== ".." && part !== ".git");
}

export function isStartPath(file: MentionFile) {
  return relative(file.relative_path);
}

export function startMentionAt(text: string, caret: number) {
  // A Tab into a spaced folder leaves a complete word even if the user stops
  // there. Characters typed just after its quote narrow the next component.
  const quoted = /(?:^|\s)@("[^"\r\n]*(?:\/"[^"@\s]*)?)$/.exec(text.slice(0, caret))?.[1];
  const at = quoted ? { start: caret - quoted.length - 1, query: quoted } : mentionAt(text, caret);
  if (!at) return null;
  const search = quoted ? quoted.slice(1).replace('"', "") : at.query;
  if (search && !relative(search)) return null;
  return { ...at, search };
}

export function enterFolder(text: string, at: { start: number; query: string }, folder: MentionFile) {
  const word = folder.relative_path.includes("@") ? `@"${folder.relative_path}"` : fileWords(folder);
  const before = text.slice(0, at.start) + word;
  return { text: before + text.slice(at.start + at.query.length + 1), caret: before.length };
}
