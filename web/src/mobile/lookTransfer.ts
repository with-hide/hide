// The read of one View, or of one changed file's lines, in flight on this phone (PRD mobile-companion-ui B23, D-10, D-20): hided sends a head, then chunks
// under a window of four the phone confirms one by one, then an end. One read at a time, named by its request id; a frame of
// any other read is a late frame of one the phone gave up, and is dropped without a confirmation.

import { addChunk, beginAssembly, finishAssembly, type Assembly } from "./lookContent";
import type { ServerFrame } from "./protocol";
import { lookOn, showLook } from "./store";

let assembly: Assembly | null = null;

/** The read in flight is over, finished or given up. */
export function dropTransfer(): void {
  assembly = null;
}

function current(requestId: string): boolean {
  const look = lookOn()?.look;
  return look?.requestId === requestId || look?.reading?.requestId === requestId;
}

/**
 * Applies a head, a chunk or an end of the read in flight; `confirm` sends the phone's `look_ack` for a chunk it took. True when
 * the frame ended the read, whole or as one that failed, so the next may be asked.
 */
export function onLookTransfer(frame: ServerFrame, confirm: (requestId: string, seq: number) => void): boolean {
  switch (frame.type) {
    case "look_head": {
      if (!current(frame.request_id)) return false;
      assembly = beginAssembly(frame);
      if (!assembly) showLook(frame.request_id, { state: "failed" });
      return !assembly;
    }
    case "look_chunk": {
      if (!assembly || assembly.requestId !== frame.request_id) return false;
      const next = addChunk(assembly, frame.seq, frame.data);
      if (!next) {
        assembly = null;
        showLook(frame.request_id, { state: "failed" });
        return true;
      }
      assembly = next;
      confirm(frame.request_id, frame.seq);
      return false;
    }
    case "look_end": {
      if (!assembly || assembly.requestId !== frame.request_id) return false;
      const done = assembly;
      assembly = null;
      showLook(frame.request_id, finishAssembly(done) ?? { state: "failed" });
      return true;
    }
    default:
      return false;
  }
}
