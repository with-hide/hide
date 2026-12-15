// @vitest-environment jsdom
import { afterEach, expect, it } from "vitest";

import { DESK_ROOM_CLOSED, type DeskRoomWindow } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { installShownThread } from "./windowThread";

afterEach(() => useUiStore.setState({ screen: null, remoteScreen: null, deskRoom: DESK_ROOM_CLOSED } as never));

const room = (next: Partial<DeskRoomWindow>) => useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, thread: 5, ...next } });

// The core reads the thread a window names, so the window names one only while it draws that thread's replies.
it("names the thread whose replies the window draws, and again to a new connection", () => {
  useShellStore.setState({ connection: "live" } as never);
  useUiStore.setState({ screen: { kind: "desk" }, remoteScreen: null, deskRoom: DESK_ROOM_CLOSED } as never);
  const sent: (number | null)[] = [];
  const remove = installShownThread((thread) => sent.push(thread));
  room({});
  // A session at the left leaves the thread's replies at the right (operator decision 2026-12-09, thread #66).
  room({ left: { session: { pane: "w1:p1", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" } });
  room({});
  room({ settings: { id: "hide" } });
  room({});
  useUiStore.setState({ remoteScreen: "mini" });
  useUiStore.setState({ remoteScreen: null });
  useUiStore.setState({ screen: { kind: "workspace" } } as never);
  useUiStore.setState({ screen: { kind: "desk" } } as never);
  useShellStore.setState({ connection: "connecting" } as never);
  useShellStore.setState({ connection: "live" } as never);
  remove();
  expect(sent).toEqual([null, 5, null, 5, null, 5, null, 5, 5]);
});
