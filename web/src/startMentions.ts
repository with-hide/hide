import { mentionAt, type MentionFile } from "./deskComposer";
import { fuzzyScore } from "./search";

// The index speaks slash-separated relative paths on every system. A query
// may end in a slash, but no part of it can choose a different root.
function relative(path: string) {
  return !/^(?:~|[a-z]:)|[\\"]|[\r\n]/i.test(path) && path.split("/").every((part) => part !== "" && part !== "." && part !== ".." && part !== ".git");
}

export function startMentionAt(text: string, caret: number) {
  // Keep the opening quote in the span pickWords replaces, out of the search.
  const quoted = /(?:^|\s)@("[^"\r\n]*)$/.exec(text.slice(0, caret))?.[1];
  const at = quoted ? { start: caret - quoted.length - 1, query: quoted } : mentionAt(text, caret);
  if (!at) return null;
  const search = quoted ? quoted.slice(1) : at.query;
  if (search && !relative(search.replace(/\/$/, ""))) return null;
  return { ...at, search };
}

/** Tab leaves the path open for the next component. Enter commits it through fileWords and pickWords. */
export function enterFolder(text: string, at: { start: number; query: string }, folder: MentionFile) {
  const path = folder.relative_path;
  const before = text.slice(0, at.start) + (/\s|@/.test(path) ? '@"' : "@") + path;
  return { text: before + text.slice(at.start + at.query.length + 1), caret: before.length };
}

/** Infer folders only from files the checkout index returned, so ignored paths and symlinks stay out. */
export function startMentionFiles(files: readonly MentionFile[], query: string): MentionFile[] {
  const split = query.lastIndexOf("/") + 1;
  const parent = query.slice(0, split);
  const needle = query.slice(split).toLowerCase();
  const children = new Set<string>();
  for (const { relative_path: path } of files) {
    if (!relative(path) || !path.startsWith(parent)) continue;
    if (parent || !needle) {
      const slash = path.indexOf("/", split);
      children.add(slash < 0 ? path : path.slice(0, slash + 1));
    } else {
      for (let slash = path.indexOf("/"); slash >= 0; slash = path.indexOf("/", slash + 1)) children.add(path.slice(0, slash + 1));
      children.add(path);
    }
  }
  const hits = [];
  for (const path of children) {
    const name = path.replace(/\/$/, "").split("/").at(-1)!;
    const score = fuzzyScore(name.toLowerCase(), needle);
    if (score !== null) hits.push({ path, score });
  }
  hits.sort((a, b) => b.score - a.score || Number(b.path.endsWith("/")) - Number(a.path.endsWith("/")));
  return hits.map(({ path }) => ({ relative_path: path }));
}
