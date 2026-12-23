// The practice chapters: every file in `chapters/`, each default-exporting one
// chapter named like its file, listed by number, with their words. A chapter
// is added by adding its file; nothing here names one.

import { clientI18n } from "../i18n/translator";
import type { PracticeProgress } from "./channel";
import type { PracticeChapter } from "./chapter";
import { addChapterWords } from "./words";

// A chapter's words load with it, so wherever a chapter plays its words are there.
addChapterWords(clientI18n);

const files = import.meta.glob<PracticeChapter>("./chapters/*.ts", { eager: true, import: "default" });

function listed(modules: Record<string, PracticeChapter>): PracticeChapter[] {
  const chapters = Object.entries(modules).map(([path, chapter]) => {
    const file = path.slice(path.lastIndexOf("/") + 1, -".ts".length);
    if (chapter.id !== file) throw new Error(`Practice chapter ${chapter.id} is in ${path}`);
    return chapter;
  });
  chapters.sort((left, right) => left.number - right.number);
  chapters.forEach((chapter, index) => {
    const before = chapters[index - 1];
    if (before?.number === chapter.number) throw new Error(`Practice chapters ${before.id} and ${chapter.id} share number ${chapter.number}`);
    // The list draws a section's chapters together under its heading, below the chapters of none, in the order they play.
    if (before && before.section !== chapter.section && (chapter.section === undefined || chapters.slice(0, index).some((one) => one.section === chapter.section))) {
      throw new Error(`Practice chapter ${chapter.id} is numbered apart from its section's chapters`);
    }
  });
  return chapters;
}

export const CHAPTERS: readonly PracticeChapter[] = listed(files);

/** Chapters with matching steps can preserve progress and completion across versions. */
export function currentProgress(progress: PracticeProgress): PracticeProgress {
  const current = { ...progress };
  for (const { id, version, resumeStep } of CHAPTERS) {
    const old = progress[id];
    if (old && old.version < version && resumeStep) {
      current[id] = { version, step: resumeStep(old.version, old.step), finished: old.finished };
    }
  }
  return current;
}

/** The chapter `chapter` leads on to: the one it names, else the one after it in the list, or null after the last. */
export function nextChapter(chapter: PracticeChapter): PracticeChapter | null {
  if (chapter.next === undefined) return CHAPTERS[CHAPTERS.indexOf(chapter) + 1] ?? null;
  const named = CHAPTERS.find((row) => row.id === chapter.next);
  if (!named) throw new Error(`Practice chapter ${chapter.id} leads on to ${chapter.next}, which no chapter is`);
  return named;
}
