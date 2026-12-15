import { useCallback, useEffect, useRef } from "react";

/** A Hide Bot box the core is told is written in (mission-132): a thread's reply box, or a bot's post box (no bot for a core before many bots). */
export type DeskTypingBox = { thread: number } | { bot: string | null };

/** Whether a box's words make it written in: anything but spaces. */
function writtenIn(text: string): boolean {
  return text.trim() !== "";
}

/**
 * One box's signal to the core (mission-132): `true` at the edit that puts words in it, `false` once its words are
 * gone (cleared, or sent and emptied) or it is left while told; words a box held when it came back are news only once
 * they are edited, so opening a thread with a draft opens no agent. Each step answers what to tell, or null.
 */
export class TypingSignal {
  private told = false;

  /** The operator changed the box's words to `text`. */
  edited(text: string): true | null {
    if (this.told || !writtenIn(text)) return null;
    this.told = true;
    return true;
  }

  /** The box shows `text`, by an edit or not (a send that emptied it). */
  shows(text: string): false | null {
    if (!this.told || writtenIn(text)) return null;
    this.told = false;
    return false;
  }

  /** The box goes: Hide Bot left, or the window shows another thread or bot. */
  left(): false | null {
    if (!this.told) return null;
    this.told = false;
    return false;
  }
}

/**
 * Tells the core when `box` starts and stops being written in (`TypingSignal`), through `tell` (`actions.deskTyping`);
 * the answer is the box's edit, called with its new words.
 */
export function useDeskTyping(box: DeskTypingBox, text: string, tell: (box: DeskTypingBox, typing: boolean) => void): (text: string) => void {
  const key = "thread" in box ? `thread:${box.thread}` : `bot:${box.bot ?? ""}`;
  const signal = useRef(new TypingSignal());
  const now = useRef({ box, tell });
  now.current = { box, tell };
  useEffect(() => {
    if (signal.current.shows(text) === false) now.current.tell(now.current.box, false);
  }, [text]);
  useEffect(() => {
    const held = now.current.box;
    const own = signal.current;
    return () => {
      if (own.left() === false) now.current.tell(held, false);
    };
  }, [key]);
  return useCallback((next: string) => {
    if (signal.current.edited(next)) now.current.tell(now.current.box, true);
  }, []);
}
