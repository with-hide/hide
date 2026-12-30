// The What's new scenes by the name a release's highlight gives as its
// `drawing`. A main feature's pull request adds its scene here
// (CONTRIBUTING.md, A main feature brings its scene, its measure and its place in the practice).

import { CONVERSATION_LOOP_MS, CONVERSATION_STILL_MS, ConversationScene } from "./conversation";
import { ANSWER_LOOP_MS, ANSWER_STILL_MS, AnswerScene } from "./answer";
import { ANSWER_SHEET_LOOP_MS, ANSWER_SHEET_STILL_MS, AnswerSheetScene } from "./answer-sheet";
import { ATTACHMENTS_LOOP_MS, ATTACHMENTS_STILL_MS, AttachmentsScene } from "./attachments";
import { AUTOMATION_LOOP_MS, AutomationScene } from "./automation";
import { BOT_AUTOMATION_LOOP_MS, BOT_AUTOMATION_STILL_MS, BotAutomationScene } from "./bot-automation";
import { BOT_CALL_LOOP_MS, BOT_CALL_STILL_MS, BotCallScene } from "./bot-call";
import { BOT_MISSION_LOOP_MS, BOT_MISSION_STILL_MS, BotMissionScene } from "./bot-mission";
import { BotsScene } from "./bots";
import { CONNECT_LOOP_MS, CONNECT_STILL_MS, ConnectScene } from "./connect";
import { CONNECTIONS_LOOP_MS, CONNECTIONS_STILL_MS, ConnectionsScene } from "./connections";
import { DEVICES_LOOP_MS, DEVICES_STILL_MS, DevicesScene } from "./devices";
import { GITLAB_LOOP_MS, GITLAB_STILL_MS, GitlabScene } from "./gitlab";
import { HIDE_BOTS_LOOP_MS, HIDE_BOTS_STILL_MS, HideBotsScene } from "./hide-bots";
import { HIDE_PEEK_LOOP_MS, HIDE_PEEK_STILL_MS, HidePeekScene } from "./hide-peek";
import { LIMIT_CONTINUE_LOOP_MS, LIMIT_CONTINUE_STILL_MS, LimitContinueScene } from "./limit-continue";
import { LOCAL_HIDE_LOOP_MS, LOCAL_HIDE_STILL_MS, LocalHideScene } from "./local-hide";
import { MISSION_REPOS_LOOP_MS, MISSION_REPOS_STILL_MS, MissionReposScene } from "./mission-repos";
import { PAIR_LOOP_MS, PairScene } from "./pair";
import { PHONE_LOOP_MS, PHONE_STILL_MS, PhoneScene } from "./phone";
import { SKILLS_LOOP_MS, SkillsScene } from "./skills";
import { VOICE_LOOP_MS, VOICE_STILL_MS, VoiceScene } from "./voice";
import type { Scene } from "./scene";

export const SCENES = {
  conversation: { Draw: ConversationScene, loopMs: CONVERSATION_LOOP_MS, stillAt: CONVERSATION_STILL_MS },
  answer: { Draw: AnswerScene, loopMs: ANSWER_LOOP_MS, stillAt: ANSWER_STILL_MS },
  "answer-sheet": { Draw: AnswerSheetScene, loopMs: ANSWER_SHEET_LOOP_MS, stillAt: ANSWER_SHEET_STILL_MS },
  attachments: { Draw: AttachmentsScene, loopMs: ATTACHMENTS_LOOP_MS, stillAt: ATTACHMENTS_STILL_MS },
  automation: { Draw: AutomationScene, loopMs: AUTOMATION_LOOP_MS, stillAt: 9_000 },
  "bot-automation": { Draw: BotAutomationScene, loopMs: BOT_AUTOMATION_LOOP_MS, stillAt: BOT_AUTOMATION_STILL_MS },
  "bot-call": { Draw: BotCallScene, loopMs: BOT_CALL_LOOP_MS, stillAt: BOT_CALL_STILL_MS },
  "bot-mission": { Draw: BotMissionScene, loopMs: BOT_MISSION_LOOP_MS, stillAt: BOT_MISSION_STILL_MS },
  bots: { Draw: BotsScene, loopMs: CONNECTIONS_LOOP_MS, stillAt: CONNECTIONS_STILL_MS },
  connect: { Draw: ConnectScene, loopMs: CONNECT_LOOP_MS, stillAt: CONNECT_STILL_MS },
  connections: { Draw: ConnectionsScene, loopMs: CONNECTIONS_LOOP_MS, stillAt: CONNECTIONS_STILL_MS },
  devices: { Draw: DevicesScene, loopMs: DEVICES_LOOP_MS, stillAt: DEVICES_STILL_MS },
  gitlab: { Draw: GitlabScene, loopMs: GITLAB_LOOP_MS, stillAt: GITLAB_STILL_MS },
  "hide-bots": { Draw: HideBotsScene, loopMs: HIDE_BOTS_LOOP_MS, stillAt: HIDE_BOTS_STILL_MS },
  "hide-peek": { Draw: HidePeekScene, loopMs: HIDE_PEEK_LOOP_MS, stillAt: HIDE_PEEK_STILL_MS },
  "limit-continue": { Draw: LimitContinueScene, loopMs: LIMIT_CONTINUE_LOOP_MS, stillAt: LIMIT_CONTINUE_STILL_MS },
  "local-hide": { Draw: LocalHideScene, loopMs: LOCAL_HIDE_LOOP_MS, stillAt: LOCAL_HIDE_STILL_MS },
  "mission-repos": { Draw: MissionReposScene, loopMs: MISSION_REPOS_LOOP_MS, stillAt: MISSION_REPOS_STILL_MS },
  pair: { Draw: PairScene, loopMs: PAIR_LOOP_MS, stillAt: 4_800 },
  phone: { Draw: PhoneScene, loopMs: PHONE_LOOP_MS, stillAt: PHONE_STILL_MS },
  skills: { Draw: SkillsScene, loopMs: SKILLS_LOOP_MS, stillAt: SKILLS_LOOP_MS - 1 },
  voice: { Draw: VoiceScene, loopMs: VOICE_LOOP_MS, stillAt: VOICE_STILL_MS },
} as const satisfies Record<string, Scene>;

export type SceneName = keyof typeof SCENES;
