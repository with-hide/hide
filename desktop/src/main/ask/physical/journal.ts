// What Hide remembers of confirmed steps across a restart: that one started,
// and how it ended until its conversation was told. A step that started and
// whose end is not written may have been made, so a host that starts again
// tells its conversation that it is not known, and nothing makes it again.
// No word of the screen is kept: a request's id, its conversation, the kind
// of step and its state.

import fs from "node:fs";
import path from "node:path";
import type { ActScreenOutcome } from "../act/contract";

type Entry = { conversationId: string; outcome: ActScreenOutcome; started?: true };

/** The most kept; past it the oldest go. */
export const JOURNAL_MAX = 32;

const CUT_OFF = "the app quit or stopped while it was doing this step, so it may have been done: read the window, ask the operator to check, and never press it again";

const isEntry = (value: unknown): value is Entry => {
  const entry = value as Entry | null;
  return typeof entry === "object" && entry !== null && typeof entry.conversationId === "string" && typeof entry.outcome === "object" && entry.outcome !== null && typeof entry.outcome.id === "string" && typeof entry.outcome.did === "string" && typeof entry.outcome.outcome === "string";
};

export class FinalJournal {
  private entries: Entry[];

  constructor(private readonly file: string, private readonly failed: (code: string) => void) {
    this.entries = this.load();
  }

  private load(): Entry[] {
    let raw: string;
    try {
      raw = fs.readFileSync(this.file, "utf8");
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== "ENOENT") this.failed("unread");
      return [];
    }
    try {
      const held: unknown = JSON.parse(raw);
      if (Array.isArray(held)) return held.filter(isEntry).slice(-JOURNAL_MAX);
    } catch {
      // Told below: a file cut short says nothing of what it held.
    }
    this.failed("unparsed");
    return [];
  }

  /** What the last run left untold, each conversation's own: a step with no end written is one that is not known. */
  untold(): { conversationId: string; outcome: ActScreenOutcome }[] {
    return this.entries.map(({ conversationId, outcome }) => ({ conversationId, outcome }));
  }

  /** Writes down that request `id` starts; false when the disk did not take it, and then it must not start. */
  begin(id: string, conversationId: string): boolean {
    return this.keep({ conversationId, outcome: { id, outcome: "unconfirmed", did: CUT_OFF }, started: true });
  }

  /** How it ended, kept until its conversation is told (`told`). Only a step that started is. */
  end(conversationId: string, outcome: ActScreenOutcome): void {
    if (this.entries.some((entry) => entry.outcome.id === outcome.id)) this.keep({ conversationId, outcome });
  }

  told(id: string): void {
    if (!this.entries.some((entry) => entry.outcome.id === id)) return;
    this.entries = this.entries.filter((entry) => entry.outcome.id !== id);
    this.save();
  }

  private keep(entry: Entry): boolean {
    const before = this.entries;
    this.entries = [...before.filter((held) => held.outcome.id !== entry.outcome.id), entry].slice(-JOURNAL_MAX);
    if (this.save()) return true;
    if (entry.started) this.entries = before;
    return false;
  }

  /** On the disk before it answers: a new file put in the old one's place. */
  private save(): boolean {
    const next = `${this.file}.next`;
    try {
      fs.mkdirSync(path.dirname(this.file), { recursive: true });
      const handle = fs.openSync(next, "w", 0o600);
      try {
        fs.writeFileSync(handle, JSON.stringify(this.entries));
        fs.fsyncSync(handle);
      } finally {
        fs.closeSync(handle);
      }
      fs.renameSync(next, this.file);
      return true;
    } catch (error) {
      this.failed((error as NodeJS.ErrnoException).code ?? "unknown");
      return false;
    }
  }
}
