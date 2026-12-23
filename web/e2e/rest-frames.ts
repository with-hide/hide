// The core's `rest` as the page's own snapshot frames bring it, for a spec that reads there what no screen draws.
// A frame carries only what changed, a long list as its changed rows (docs/adr/0009, Changed rows), so what one frame
// holds is not the state: this lays each on the one before, as the page does.

import type { Page } from "@playwright/test";
import type { RestPatch } from "../src/generated/hided-ws";
import { patchedRest } from "../src/restPatch";
import type { SnapshotRest } from "../src/snapshot";

type StateFrame = { type?: string; payload?: { revision?: number; rest?: Record<string, unknown> | null; rest_patch?: RestPatch } };

/** Calls `read` with the whole `rest` after each frame that moved it; call it before the page connects. */
export function onRest(page: Page, read: (rest: Record<string, unknown>) => void): void {
  page.on("websocket", (socket) => {
    let rest: Record<string, unknown> = {};
    let revision = 0;
    socket.on("framereceived", ({ payload: text }) => {
      if (typeof text !== "string" || !/^\{"type":"(snapshot|delta)"/.test(text)) return;
      const { type, payload = {} } = JSON.parse(text) as StateFrame;
      if (type === "snapshot") rest = payload.rest ?? {};
      else if (payload.rest || payload.rest_patch) {
        const changed = payload.rest ?? {};
        const next = { ...rest, ...changed };
        for (const group of ["navigator", "terminal", "status"]) if (changed[group]) next[group] = { ...(rest[group] as object), ...(changed[group] as object) };
        rest = next;
      }
      if (payload.rest_patch) rest = patchedRest(rest as SnapshotRest, revision, payload.rest_patch) as Record<string, unknown>;
      revision = payload.revision ?? revision;
      if (payload.rest || payload.rest_patch) read(rest);
    });
  });
}
