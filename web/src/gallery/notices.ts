// The gallery's stand-in for the core's notice list: a scene seeds the stores
// with sections written by hand and no list, so the gallery lays the one the
// core would publish beside them, from the scene's own sections. A mission
// stands in 내 차례 while something of it waits on the operator as the map
// draws it (`turnItems`), and a Hide Bot thread's lines are the core's
// (`thread_items` and the scope's `desk_asks`), none while Hide Bot is off;
// a paired machine's lines stand in the group it told each in.
// Dev-only, as the gallery is.

import { awaitsOperator, missionOpen, turnItems } from "../missions";
import { deviceTile, noticeItem, withNotices } from "../noticeStandIn";
import type { Notice } from "../notices";
import { useShellStore } from "../store";

type Seeded = Pick<ReturnType<typeof useShellStore.getState>, "rest" | "desk" | "deskThreads">;

/** The items of the list the core would publish for the stores a scene seeded. */
export function galleryNotices(state: Seeded): Notice[] {
  const missions = (state.rest?.missions?.items ?? []).flatMap((mission) => {
    if (!turnItems(mission, () => null).some(awaitsOperator)) return [];
    return [noticeItem(missionOpen(mission) ? "mission_ask" : "finished_mission_ask", { kind: "mission", device: mission.device_id, id: mission.id }, "needs_you")];
  });
  const told = (state.rest?.navigator?.peer_work ?? []).flatMap((work) => [
    ...(work.lines ?? []).map((line) => noticeItem("peer_own_line", { kind: "peer_line", device: work.device_id, line: line.kind, id: line.id }, "needs_you")),
    ...(work.done_lines ?? []).map((line) => noticeItem("peer_done_line", { kind: "peer_line", device: work.device_id, line: line.kind, id: line.id }, "done")),
  ]);
  const section = state.deskThreads;
  if (!section || state.desk?.settings.enabled !== true) return [...missions, ...told];
  const device = state.rest?.navigator?.devices?.find((one) => one.kind === "local")?.id ?? "local";
  const rows = [...section.rows, ...section.live_rows];
  const botOf = (thread: number) => rows.find((row) => row.number === thread)?.bot;
  const place = (thread: number, bot?: string) => ({ kind: "bot" as const, device, bot: bot ?? botOf(thread), thread });
  return [
    ...missions,
    ...told,
    ...section.asks.map((ask) => noticeItem(ask.screen ? "bot_thread_screen_asks" : "bot_thread_asks", place(ask.thread, ask.bot), "needs_you")),
    ...(section.reads ?? []).map((thread) => noticeItem("bot_thread_unread_reply", place(thread), "done")),
    ...(section.resting ?? []).map((ask) => noticeItem("bot_thread_read_question", place(ask.thread, ask.bot), "seen")),
    ...rows.filter((row) => row.state === "thinking" || row.state === "working").map((row) => noticeItem("bot_thread_working", place(row.number, row.bot), "working")),
  ];
}

/** Lays the list on every snapshot a scene seeds, again whenever the scene changes its sections, until the returned stop. */
export function layGalleryNotices(): () => void {
  let laying = false;
  return useShellStore.subscribe((state, before) => {
    if (laying || !state.rest) return;
    if (state.rest === before.rest && state.desk === before.desk && state.deskThreads === before.deskThreads && state.rest.navigator?.notices) return;
    laying = true;
    try {
      // A scene of one part seeds no navigator; its list rides one with nothing else. A scene that seeds a device without
      // its scope's groups draws no count of it, so that device's tile counts none.
      const tile: typeof deviceTile = (navigator, device) => (device.peer_key || device.agent_scope?.groups ? deviceTile(navigator, device) : { device: device.id, needs_you: 0, done: 0 });
      useShellStore.setState({ rest: withNotices({ ...state.rest, navigator: state.rest.navigator ?? {} }, galleryNotices(state), tile) });
    } finally {
      laying = false;
    }
  });
}
