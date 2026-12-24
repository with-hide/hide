// The lines with no agent row on this computer's agent list, by kind: each is drawn in the group the core's notice list stands it
// in (operator decision 2026-12-03, mission-135), with the words its own frame carries (`ownRowsOf`).
import { AutomationAskRows, AutomationLookRows } from "./AutomationRows";
import { askThread } from "../botTalk";
import { BotAskRow, BotReadRow } from "./BotsScreen";
import { MissionAskRows } from "./MissionsScreen";
import type { KindRows } from "./gather";
import { openMission, openThread } from "./store";
import { openFoldedSession } from "./connection";

/** This computer's own lines of one kind in one group; `computer` is the gathered view's name of this computer, drawn under each. */
/** A bot's line that a thread's mission asks opens the mission's page, where the phone answers it (with-hide/hide issue 3802); one its
 * mission's session asks opens that session, where the phone answers it (mission-147). */
export function OwnRows({ own, computer }: { own: KindRows; computer?: string }) {
  if (own.rows.length === 0) return null;
  switch (own.kind) {
    case "desk_asks":
    case "desk_rests":
      return (
        <ul data-phone-bot-asks={own.kind === "desk_asks" ? own.rows.length : undefined} data-phone-bot-rests={own.kind === "desk_rests" ? own.rows.length : undefined}>
          {own.rows.map(({ ask, bot, room, missions }) => <BotAskRow key={ask.id} ask={ask} bot={bot} missions={missions} rest={own.kind === "desk_rests"} computer={computer} onOpen={() => (ask.ask.kind === "mission" ? openMission(ask.ask.mission) : openFoldedSession(ask.pane_id, ask.device_id, ask.ask.kind === "session" ? ask.ask.name : "") || openThread(room, askThread(ask)))} />)}
        </ul>
      );
    case "desk_reads":
    case "desk_works":
      return (
        <ul {...{ [own.kind === "desk_works" ? "data-phone-bot-works" : "data-phone-bot-reads"]: own.rows.length }}>
          {own.rows.map(({ row, bot }) => <BotReadRow key={row.number} row={row} bot={bot} work={own.kind === "desk_works"} computer={computer} onOpen={() => openThread(bot.id, row.number)} />)}
        </ul>
      );
    case "automation_asks":
      return <AutomationAskRows ids={own.rows.map((ask) => ask.id)} computer={computer} />;
    case "automation_looks":
      return <AutomationLookRows ids={own.rows.map((look) => look.id)} group={own.group} computer={computer} />;
    case "mission_asks":
      return <MissionAskRows ids={own.rows.map((mission) => mission.id)} computer={computer} />;
  }
}
