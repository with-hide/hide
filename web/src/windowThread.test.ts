// @vitest-environment jsdom
import { afterEach, expect, it } from "vitest";

import { DESK_ROOM_CLOSED, type DeskRoomWindow } from "./deskRoom";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { installShownTalk } from "./windowThread";

afterEach(() => useUiStore.setState({ screen: null, remoteScreen: null, deskRoom: DESK_ROOM_CLOSED } as never));

const room = (next: Partial<DeskRoomWindow>) => useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, tab: "threads", thread: 5, shown: true, ...next } });

// The core reads the conversations a window names, so the window names one only while it draws its messages.
it("names the thread and the conversation the window draws, and again to a new connection", () => {
  useShellStore.setState({ connection: "live", deskThreads: { rows: [], live_rows: [], bots: [{ bot: "hide", conversation: { number: 99 } }] } } as never);
  useUiStore.setState({ screen: { kind: "desk" }, remoteScreen: null, deskRoom: DESK_ROOM_CLOSED } as never);
  const sent: [number | null, number | null][] = [];
  const remove = installShownTalk((shown) => sent.push([shown.thread, shown.conversation]));
  room({});
  // A session at the left leaves the thread's replies at the right (operator decision 2026-12-09, thread #66) and dims the conversation.
  room({ left: { session: { pane: "w1:p1", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" } });
  room({});
  room({ settings: { id: "hide" } });
  room({});
  // Over a narrow room's conversation only the thread is read.
  useUiStore.setState({ deskNarrow: true });
  useUiStore.setState({ deskNarrow: false });
  // Nor under a panel widened over it with ⤢ (mission-168 review).
  room({ wide: true });
  room({ wide: false });
  useUiStore.setState({ remoteScreen: "mini" });
  useUiStore.setState({ remoteScreen: null });
  useUiStore.setState({ screen: { kind: "workspace" } } as never);
  useUiStore.setState({ screen: { kind: "desk" } } as never);
  useShellStore.setState({ connection: "connecting" } as never);
  useShellStore.setState({ connection: "live" } as never);
  remove();
  expect(sent).toEqual([[null, 99], [5, 99], [5, null], [5, 99], [null, 99], [5, 99], [5, null], [5, 99], [5, null], [5, 99], [null, null], [5, 99], [null, null], [5, 99], [5, 99]]);
});
