// The connection requests that wait for the operator, as their 내 차례 rows
// and in-window notices read them (PRD external-connections B21-B23). The
// core lists them on its own machine's scope (`connection_requests`), each
// with the request an answer names and the line a newer request of the same
// name keeps, which is what rings once.

import { deviceScope, type ConnectionRequestLine } from "./agentScope";
import { localDeviceId } from "./devices";
import { translate } from "./i18n/client";
import type { SnapshotRest } from "./snapshot";
import type { Notice } from "./ui";

const NONE: readonly ConnectionRequestLine[] = [];

export function waitingRequests(rest: SnapshotRest | null): readonly ConnectionRequestLine[] {
  return deviceScope(rest, localDeviceId(rest))?.connection_requests ?? NONE;
}

/** 요청이 바뀌었어요 (B23): the request pressed was cancelled or replaced, and what is drawn now is what waits. */
export function showRequestChanged(show: (notice: Notice) => void): void {
  show({ level: "info", text: translate("externalTools.pending.changed"), refreshable: false, key: "connection_request_changed" });
}

/** The requests to announce: the waiting ones whose line was neither there when the window first read them nor dismissed. */
export function arrivedRequests(waiting: readonly ConnectionRequestLine[], quiet: ReadonlySet<string>): ConnectionRequestLine[] {
  return waiting.filter((request) => !quiet.has(request.line));
}
