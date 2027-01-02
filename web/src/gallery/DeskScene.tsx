// Desk 1차 (PRD session-docs-and-assistant) for the operator's review before
// any of it is wired: every scene of the final design (proposal-v2: 1, 2,
// 2-1, 3-7) drawn from the real Desk parts in `components/desk` over
// invented values (`deskSceneData.ts`), plus the states it leaves out (the
// agent and @ menus, Hide's parts in a thread, the pane's way back, a
// mission, every chat notice, a thread that cannot be read, Settings ›
// Desk). The sidebar column is a stand-in built from the shared row parts;
// the real sidebar is not changed. Nothing leaves the page.
import { DiamondIcon, FolderOpenIcon, PlayIcon } from "lucide-react";
import { useLayoutEffect, useMemo, useState, type ComponentProps, type ReactNode } from "react";
import { createActions } from "../actions";
import { SignInCommand } from "../settings/SignInCommand";
import { AgentMark } from "../AgentMark";
import { DeskAgentBar, DeskComposer, SessionAgentBar } from "../components/desk/desk-composer";
import { QueueGroup } from "../components/desk/queue-group";
import { sampleShot } from "../components/sample-shot";
import { DeskApprovalCard, DeskChat, DeskEmpty, TalkSpeakingTurn, type DeskChatActions, type DeskLiveAnswer } from "../components/desk/desk-chat";
import { DeskBotAskCard, type DeskBotAsk } from "../components/desk/bot-ask-card";
import { PaneThreadChipView } from "../PaneThreadChip";
import { HideBotFace } from "../components/bot-mark";
import { JobMark, OutputMark } from "../components/desk/desk-job-card";
import { DeskChatColumn, DeskChatHead, DeskRoom, DeskRoomHead } from "../components/desk/desk-room";
import { RoomPanel } from "../components/desk/room-panel";
import { SessionAskCard, SessionHead, SessionRecordFoot } from "../components/desk/desk-session";
import { GlanceCrumb, GlancePanel } from "../components/desk/glance-panel";
import { NextAutomationPart, type AutomationPresses } from "../components/desk/glance-automations";
import { AskBox, AskCard, AskHead, AskHistory, AskPrevious, AttachButton } from "../ask/AskApp";
import { standInDesktop, TALKING, useTalkScene, useVoiceScene, VOICE_SCENES, type VoiceSceneState } from "./voiceScene";
import { useVoiceStore } from "../voice/dictation";
import { ASK_WINDOW, CARD_SHADOW, type AskBundle, type AskImage, type AskPicked } from "../hostAsk";
import { BotWeekLine } from "../components/desk/bot-week";
import { LineButton } from "../LinkSessions";
import { SessionPrMark, SessionViews } from "../components/desk/output-shelf";
import { ThreadFilesButton, ThreadHead, ThreadMoreMenu, ThreadPanelToggle } from "../components/desk/desk-thread-panel";
import { ListFoldButton, ListHead } from "../components/desk/list-head";
import { ThreadList, threadViews, type ThreadListActions } from "../components/desk/thread-list";
import { ThreadListRail } from "../components/desk/thread-list-rail";
import { DeskListColumn } from "../components/desk/list-column";
import { ThreadViews } from "../components/desk/thread-views";
import { pickKey, threadList, type ListSession } from "../threadList";
import { MissionChipOf } from "../components/mission-chip";
import { AgentPrMark } from "../components/pr-mark";
import { FileDropZone } from "../components/desk/file-drop";
import { FilePathChip } from "../components/desk/file-path-chip";
import { PreviewTileView, type TileFile } from "../components/desk/preview-tile";
import type { Preview } from "../filePreview";
import { MarkdownText } from "../MarkdownText";
import { SidebarTopLine } from "../components/sidebar-header";
import { SidebarBots } from "../components/sidebar-bots";
import { SCENE_TILES } from "./botFixtures";
import { noticeConversation, railDeskThread } from "./railConversationData";
import { DeskMentionMenu } from "../components/desk/desk-mention-menu";
import { DeskCommandMenu, type DeskCommandPanel } from "../components/desk/desk-command-menu";
import { DeskOutputs } from "../components/desk/desk-outputs";
import { DeskSettingsTab } from "../components/desk/desk-settings";
import { SessionCard, SessionChip, SessionChipProvider } from "../components/desk/session-chip";
import { ThreadView } from "../components/desk/thread-view";
import { NO_BOTS, type SessionBots } from "../components/conversation/writers";
import { HIDE_FACE } from "../deskBots";
import { SessionRow } from "../components/session-row";
import { StatusMark } from "../components/status-mark";
import { TooltipProvider } from "../components/ui/tooltip";
import { outputKindOf, recordCard, threadLines, type DeskAgent, type DeskItem, type DeskJob, type DeskMention, type DeskQueuedMessage, type DeskOutput, type DeskSelection, type DeskSessionRef, type DeskTurnLine, type ThreadReadFailure, type WorkingPhase } from "../desk";
import { commandRows, keepSent, mentionTree, type ComposerTray, type TrayFile } from "../deskComposer";
import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { DESK_SCREEN } from "../deskDesk";
import { useBrowserStore } from "../browserViews";
import { DeskViewAreas } from "../ViewAreas";
import { cn } from "../lib/utils";
import { useShellStore } from "../store";
import type { Automation, DeskCommand, DeskRecord, DeskThreadRow, SessionPull, SessionThreadSection, SnapshotRest, ThreadChoice, ViewDisplaySnapshot, ViewLayoutSnapshot } from "../snapshot";
import { agentAdapter } from "../agentAdapters";
import type { ModelCatalog } from "../agentPicker";
import { sessionBarSlots, switchCommand } from "../sessionInput";
import { missionFixture } from "./MissionScene";
import {
  AGENTS, AGENTS_PREPARING, AGENTS_PROFILED, AGENTS_LONG_MODEL, cardSceneItems, LONG_CARD, PLAN_EXIT_OPTIONS, WAITING_CARD, CHIP_PROJECT, CHIP_SESSION, CHIP_TEXT, chipItems, chipsScene, endedScene, conductorThread, deskJob, enteredSessions, everyStateJobs, GALLERY_DONE_THREAD, galleryThread, handoffItems, turnLineItems, turnLineLive, MENU_PROJECTS, menuSessions,
  mentionItems, missionItems, missionLayoutScene, OUTPUTS, PICTURES, RECORD_THREAD, SESSION_VIEWS, SESSIONS, stateItems, statusItems, storyJobs, switchedItems, WORKER_THREAD,
} from "./deskSceneData";

/** Each scene, with the proposal-v2 scene it pairs with or the PRD behaviors it adds. */
export const DESK_SCENES = [
  { state: "s1", label: "1 빈 Desk (B1-B4)" },
  { state: "s2", label: "2 대화: 맡기기 (B7, B16, B24)" },
  { state: "s2b", label: "2-1 현황 묻기 (B7, D-24)" },
  { state: "s3", label: "3 카드 상태 모음 (B16-B24, B36-B39)" },
  { state: "s4", label: "4 Desk 옆에 연 세션 (B2, B6, B8, B9)" },
  { state: "glance", label: "개요 탭: 방 머리줄의 ⚙(봇 설정), 다음 자동화 카드, 최근 7일 한 줄" },
  { state: "glance-empty", label: "개요 탭: 자동화가 없는 봇은 다음 자동화 자리에 한 줄과 ＋ 새 자동화, 흐린 최근 7일" },
  { state: "glance-crumb", label: "개요: 세션 위 길 표시 ‹ 개요 ›" },
  { state: "s5", label: "5 세션이 물을 때: 에이전트 자신의 선택 카드 (B14, B34)" },
  { state: "s7", label: "7 결과물이 세션 옆 탭 패널에 (B16-B21)" },
  { state: "rail-same", label: "폰과 같은 대화 (mission-131 phone-rail): 레일, 새 세션, 편지 오고 감, 끝" },
  { state: "notices", label: "Hide 알림 (mission-135): 한 통은 기록 줄, 연달아 온 세 통은 접힌 한 줄" },
  { state: "s8", label: "8 Desk 대화도 세션과 같은 줄 (글 ●, 회색 도구 줄, 새 세션, 편지 띠)" },
  { state: "s8-working", label: "8 일하는 중: 부엉이 밑 지금 도는 도구" },
  { state: "s8-focus", label: "8 일하는 중, 입력창에 focus: 한 단계 밝은 테두리와 ■ 옆 esc" },
  { state: "s8-preparing", label: "8 쓰기 시작: 뒤에서 에이전트를 불러오는 동안 입력창의 준비 중 (mission-132)" },
  { state: "s8-loading", label: "8 다 불러오기 전에 보냄: 글은 바로 대화에, 보낸 때부터 불러오는 중 (mission-132)" },
  { state: "s8-waiting", label: "8 자리가 다 참: 대기 n번째 (mission-132)" },
  { state: "agent", label: "에이전트 고르기 · 바꿈 (B4, B8, B9, B44)" },
  { state: "agent-preparing", label: "Desk를 켠 직후 · 어댑터 받는 중 (B44, D-80)" },
  { state: "agent-bar-long", label: "긴 모델 이름과 프로필: 바가 좁으면 에이전트·모델이 …로 줄고 권한은 그대로 (mission-132)" },
  { state: "agent-profiles", label: "에이전트 · 프로필 한 줄씩, 봇에서 못 쓰는 프로필은 이유와 함께 (mission-132)" },
  { state: "mention", label: "@ 메뉴: 부모만, 물어보는 자식은 펼침 (B18, B48)" },
  { state: "mention-open", label: "@ 메뉴: ▾ 하위 펼침 (B48)" },
  { state: "mention-search", label: "@리뷰: 부모 먼저, 그다음 하위 세션 (B48)" },
  { state: "mention-project", label: "@ 프로젝트에서 ⇥ (B18)" },
  { state: "mention-empty", label: "@ 맞는 것이 없을 때" },
  { state: "command", label: "/ 메뉴: 에이전트 명령과 내 스킬, 입력 힌트" },
  { state: "command-search", label: "/co: 앞이 맞는 것 먼저, 친 글자는 진하게" },
  { state: "command-codex", label: "/ 메뉴: Codex, 스킬은 $ 그대로" },
  { state: "command-none", label: "/ 메뉴: 맞는 명령 없음 (↵ 는 그대로 보내요)" },
  { state: "command-waiting", label: "/ 메뉴: 세션이 열리는 중, 목록을 받는 중" },
  { state: "command-unread", label: "/ 메뉴: 로그인이 필요해 목록을 못 읽음" },
  { state: "command-not-installed", label: "/ 메뉴: 이 컴퓨터에 설치되지 않음" },
  { state: "command-answers", label: "명령 답: 말 없이 끝난 명령 한 줄, Desk가 보내지 않는 명령" },
  { state: "new-topic", label: "새 주제로 시작: 구분선, 그 뒤의 다음 메시지, 기본 대화에서 보내지 않은 재시작 명령" },
  { state: "composer-chips", label: "입력창 칩 · 보낸 말 칩 (B49)" },
  { state: "attachments", label: "첨부: 입력칸 타일, 20MB 넘는 파일, 올리는 중, 보낸 말 (desk-2-ui B41, B42)" },
  { state: "ask-window", label: "단축키 작은 창의 여덟 상태 · Mac (mission-156, Doop 리디자인 ②)" },
  { state: "ask-window-windows", label: "단축키 작은 창의 여덟 상태 · Windows (mission-156, Doop 리디자인 ②)" },
  { state: "parts", label: "스레드 속 Hide 부품 (B26)" },
  { state: "pane", label: "터미널로 ⌘J, 나도 참여 중 (B35, B36)" },
  { state: "mission", label: "미션: 지도 + 워커 스레드 (B34)" },
  { state: "outputs", label: "결과물 기준 (B30)" },
  { state: "chat-states", label: "채팅 상태: 승인 답 (항상 허용, 한 줄과 거절), 알림 줄, 생각 중 · 중단 (B5-B8, B11, B13-B15, B47)" },
  { state: "thread-states", label: "스레드 읽기 실패 · 읽는 중 · 빈 · 연결 안 됨 (B23, B27)" },
  { state: "session-bar", label: "세션 입력칸의 모델 메뉴: 목록 · 읽는 중 · 로그인 필요 · 못 읽음" },
  { state: "session-bar-default", label: "세션 막대의 기본 모델: 답한 뒤 · 첫 답 전 · 답 못 함 · Hide에서 고름 · 좁은 패널" },
  { state: "bot-bar-default", label: "봇 스레드 입력칸 막대의 기본 모델: 답한 뒤 · 첫 답 전 · 고름 · 목록에 없는 긴 이름 · 좁은 칸 · 메뉴" },
  { state: "mission-layout", label: "답 속 미션: 표 칸·목록 항목은 그 자리의 한 줄 칩, 칩 행 없음 (피드백 1, Q 가)" },
  { state: "chips", label: "답 속 칩 전부 · 흐린 칩 · 칩 상세 카드 (B50, D-86)" },
  { state: "ended", label: "끝난 세션: 기록 칩 · 상세 카드 · 기록 읽기 · 이어서 하기 (frame J, K)" },
  { state: "drop", label: "파일을 Desk 대화 칸 한가운데로 끌어온 순간: 입력칸 테두리만 (피드백 2, L 가)" },
  { state: "drop-session", label: "파일을 옆 세션 패널로 끌어온 순간: 그 입력칸 테두리만 (피드백 2, L 나)" },
  { state: "thread-left", label: "스레드 머리 한 줄 · 패널 토글(닫힘·열림, 주황·초록 점) · 목록 칸 · 볼 것 전체 그림 카드 (2026-12-09 #66)" },
  { state: "tiles", label: "종류별 미리보기 타일 · 못 만들 때의 타일 (피드백 2, M [1], 라)" },
  { state: "file-chips", label: "답 속 파일 칩: 프로젝트 안 · 밖 · 없는 경로 · 코드 (피드백 2, M [2], 가)" },
  { state: "settings", label: "Settings › 봇 (B4, B19, B21)" },
  { state: "settings-off", label: "Settings › 봇 꺼짐, 기본값 (D-76, B41)" },
  ...VOICE_SCENES,
] as const;

type SceneState = (typeof DESK_SCENES)[number]["state"];

const noop = () => undefined;
/** A copy the gallery takes as done, so `복사함 ✓` shows. */
const copied = () => Promise.resolve(true);

const CHAT_ACTIONS: DeskChatActions = {
  onOpen: noop, onAnswer: noop, onCancel: noop, onRequeue: noop, onRetry: noop, onMission: noop,
  onApproval: noop, onAsk: () => Promise.resolve(true), onNoticeAction: noop, onCopy: copied, onMention: noop, onHanded: noop,
};

const PART_ACTIONS = { onMission: noop, outputOf: (output: DeskOutput) => output, onOutput: noop, onSession: noop, onCopy: copied };

/** A session the scene names, as its chip draws it. */
const sceneSession = (name: string): DeskSessionRef => Object.values(SESSIONS).find((session) => session.name === name) ?? { name, mark: null, agent_kind: null };

/** The stand-in sidebar: the ◆ Desk row, then each project's ◆ Desk group as the shared task rows (B3, B20). */
function SceneSidebar({ jobs, selected }: { jobs: readonly DeskJob[]; selected: string | null }) {
  const { t } = useInterfaceTranslation();
  const projects = [...new Set(jobs.map((job) => job.project.label))];
  return (
    <aside className="flex w-(--size-sidebar-ideal) shrink-0 flex-col gap-xs border-r border-sidebar-border bg-sidebar px-xs py-sm text-sidebar-foreground" data-desk-scene-sidebar="true">
      <SidebarTopLine searchChord={null} onSearch={noop} />
      <SidebarBots tiles={SCENE_TILES} selected={selected === null ? "hide" : null} folded={false} onOpen={noop} onFold={noop} onAdd={noop} onAction={noop} />
      {projects.map((project) => {
        const rows = jobs.filter((job) => job.project.label === project && job.state !== "moved_out");
        return (
          <section key={project} className="flex min-w-0 flex-col">
            <h3 className="px-xs pb-xxs pt-sm text-caption text-muted-foreground">{project}</h3>
            <p className="flex items-center gap-xs px-xs py-xxs text-caption text-subtle-foreground"><DiamondIcon aria-hidden="true" className="size-(--size-icon-sm) fill-current" /><span className="flex-1">{t("desk.name")}</span>{rows.length}</p>
            <ol className="flex min-w-0 flex-col pl-(--size-tree-indent)">
              {rows.map((job) => <SessionRow key={job.id} mark={<JobMark job={job} />} title={job.title} className={cn(selected === job.id && "bg-sidebar-accent")} />)}
            </ol>
          </section>
        );
      })}
    </aside>
  );
}

/** The chat column's head, as a scene sets it; a bot room's carries its `⚙`. */
function ChatHead({ bot = false, talking = false }: { bot?: boolean; talking?: boolean }) {
  return <DeskChatHead settings={bot ? { open: false, onToggle: noop } : null} talking={talking} />;
}

/** Desk's composer with its bar in the box's foot, as a scene sets them. */
function ChatComposer({ agents = AGENTS, selection, menuOpen = null, value = "", mentions = [], answering = false, preparing = false, focused = false, mention = null, files = [], queued = [], voice = null, talks = false, busy = false }: { agents?: DeskAgent[]; selection: DeskSelection; menuOpen?: "agent" | null; value?: string; mentions?: DeskMention[]; answering?: boolean; /** The agent opens ahead of the words being written (mission-132). */ preparing?: boolean; /** The keyboard is in the box. */ focused?: boolean; mention?: ReactNode; files?: TrayFile[]; queued?: DeskQueuedMessage[]; /** The box's dictation key (`voiceScene.ts`). */ voice?: string | null; /** It offers talk mode, as the room's and a thread's box do. */ talks?: boolean; /** The conversation answers (talk's 답하는 중). */ busy?: boolean }) {
  const { t } = useInterfaceTranslation();
  const [text, setText] = useState(value);
  return (
    <div className="flex min-w-0 flex-col gap-xs">
    <QueueGroup state="waiting" lines={queued.map((one) => ({ id: one.id, text: one.text, files: [] }))} sendable={!answering} onAction={noop} />
    <DeskComposer value={text} draft={{ text, mentions }} label={t("desk.composer.label")} placeholder={t("desk.composer.placeholder")} tray={sceneTray(files)} answering={answering} preparing={preparing} focused={focused || mention !== null} menu={mention} menuOpen={mention !== null} voice={voice} talkSend={talks ? sceneTalkSend : undefined} busy={busy} onChange={setText} onSend={noop} onStop={noop}>
      <DeskAgentBar agents={agents} selection={selection} open={menuOpen === "agent" ? "agent" : null} onAgent={noop} onModel={noop} onEffort={noop} />
    </DeskComposer>
    </div>
  );
}

const CLAUDE: DeskSelection = { agent: "claude", model: "opus", effort: "high" };
/** A talk turn the gallery takes and sends nowhere. */
const sceneTalkSend = async () => "taken" as const;

/** What Claude Code lists over ACP, its built-ins and the operator's own skills (mission-101 slash-research probe), shortened. */
const SCENE_COMMANDS: DeskCommand[] = [
  { name: "/compact", description: "Clear conversation history but keep a summary in context.", hint: "<optional custom summarization instructions>" },
  { name: "/context", description: "Show current context usage" },
  { name: "/code-review", description: "현재 diff를 리뷰해요. 정확성 버그와 규칙 위반을 찾아요.", hint: "[low|medium|high] [target]" },
  { name: "/hide-mission", description: "Conduct a mission of agents in Hide." },
  { name: "/init", description: "Initialize a new CLAUDE.md file with codebase documentation" },
  { name: "/model", description: "Set the AI model for Claude Code", hint: "[model]" },
  { name: "/usage", description: "Show plan usage limits" },
  { name: "/explain", description: "AI가 한 일이나 찾은 것을 한 장짜리 그림 페이지로 설명해요. 아주 긴 설명은 한 줄로 잘려 보여요." },
];
const CODEX: DeskSelection = { agent: "codex", model: "gpt", effort: "medium" };
const CODEX_COMMANDS: DeskCommand[] = [
  { name: "/review", description: "Review my current changes and find issues" },
  { name: "$hide-mission", description: "Conduct a mission of agents in Hide." },
  { name: "$explain", description: "AI가 한 일이나 찾은 것을 한 장짜리 그림 페이지로 설명해요." },
  { name: "/status", description: "Show current session configuration and token usage" },
];

/** A tray that holds `files` as a scene sets them. */
function sceneTray(files: readonly TrayFile[]): ComposerTray {
  return { files, add: noop, remove: noop, outgoing: () => null, clear: noop };
}

/** A sent picture, so its bubble draws it as this window's own send would. */
function samplePicture(): Blob {
  const data = sampleShot();
  return new Blob([decodeURIComponent(data.slice(data.indexOf(",") + 1))], { type: "image/svg+xml" });
}

/** A card's pull requests as the session's PR list draws them on the shelf. */
function scenePulls(job: DeskJob): SessionPull[] {
  return job.pull_requests.map((pull) => ({ url: `https://github.com/with-hide/hide/pull/${pull.number}`, number: pull.number, title: `${job.title} #${pull.number}`, state: pull.state, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null }));
}

/** A session open beside Desk: its head and outputs shelf, its conversation, and the question Hide found above the box when it asks. */
function ThreadColumn({ job, updates, parts, reading = false, failure = null, focused = false, draft = "", files = [], bots = SCENE_BOTS }: {
  job: DeskJob;
  bots?: SessionBots;
  updates: Parameters<typeof threadLines>[0];
  parts?: Parameters<typeof threadLines>[1];
  reading?: boolean;
  failure?: ThreadReadFailure | null;
  focused?: boolean;
  draft?: string;
  files?: TrayFile[];
}) {
  const [text, setText] = useState(draft);
  const actions = useMemo(() => createActions(() => true), []);
  const lines = useMemo(() => threadLines(updates, parts, sceneSession), [updates, parts]);
  // A question is one Hide found in the conversation (the line above the box); an approval is the agent's own screen asking (its choice card).
  const asks = useMemo(() => (job.activity === "asking" && job.ask === "question" && job.question ? [
    { id: `${job.id}:earlier`, text: "라이트 캡처는 6장 모두 찍을까요?", at_unix_ms: Date.now() - 12 * 60_000 },
    { id: `${job.id}:ask`, text: job.question, at_unix_ms: Date.now() - 3 * 60_000 },
  ] : []), [job]);
  const choice = job.activity === "asking" && job.ask === "approval" && job.question
    ? <SessionAskCard ask={{ kind: "permission", turn: `${job.id}:turn`, since_ms: 2 * 60_000, command: job.question, choices: [{ id: "1", label: "Yes" }, { id: "2", label: "Yes, and don't ask again for this command" }, { id: "3", label: "No, and tell Codex what to do differently" }], answerable: true }} disabled={false} waited="2분" picked={null} answer={null} error={null} onPick={noop} onAnswer={noop} onTerminal={noop} onWrite={noop} />
    : null;
  return <>
    <SessionHead
      paneId={job.pane_id ?? job.id} title={job.title} job={job} row={null} pane={null} machine={job.machine} disconnected={job.disconnected} sleeping={job.activity === "sleeping"} explorerOpen={false} filesChord="⇧⌘E" terminalChord="⌘J" deskActions={actions} onFiles={noop} onTerminal={noop} onOwnTab={noop}
      views={<SessionViews outputs={job.outputs} onOpen={noop} />}
      pr={<SessionPrMark outputs={job.outputs} pulls={scenePulls(job)} onOpen={noop} onPull={noop} />}
    />
    <ThreadView
      job={job} running={job.activity === "working"} views={null} lines={lines} reading={reading} failure={failure} bots={bots}
      composer={{ value: text, tray: sceneTray(files), focused, voice: `session:${job.id}`, onChange: setText, onSend: noop, bar: (
        // The session's bar (mission-106): the agent fixed, its model and effort menus.
        <SessionAgentBar
          agent={{ kind: job.agent_kind ?? "claude", label: "Claude" }}
          model={{ value: "opus", label: "Opus 5.5", byDefault: null, choices: [{ id: "opus", label: "Opus 5.5" }, { id: "sonnet", label: "Sonnet 5.5" }], missing: null, fixed: null }}
          effort={{ value: "high", label: "high", byDefault: null, choices: ["low", "medium", "high", "xhigh", "max"].map((id) => ({ id, label: id })), missing: null, fixed: null }}
          switchHint={{ model: "/model", effort: "/effort" }}
          onModel={noop}
          onEffort={noop}
        />
      ) }}
      ask={choice}
      asks={asks}
      onAsk={noop}
      onTerminal={noop} {...PART_ACTIONS}
    />
  </>;
}

/** agy's own list as `agy models` names it, the menu's names. */
const AGY_MODELS = [
  ["gemini-4-neon-high", "Gemini 4 Neon (High)"],
  ["gemini-4-neon-xhigh", "Gemini 4 Neon (XHigh)"],
  ["gemini-4-carbon-high", "Gemini 4 Carbon (High)"],
  ["gemini-4-hydrogen-high", "Gemini 4 Hydrogen (High)"],
  ["gemini-4-hydrogen-xhigh", "Gemini 4 Hydrogen (XHigh)"],
  ["gemini-pro-orchestrator-neon", "Orchestrator (Neon)"],
  ["claude-opus-5-5-high", "Claude Opus 5.5 (High)"],
  ["claude-sonnet-5-5-medium", "Claude Sonnet 5.5 (Medium)"],
].map(([id, label]) => ({ id: id!, label: label! }));

/**
 * A session's bar with its model menu open, in each state its list can be in:
 * listed, still being read, kept from being read by a sign-out, and not read
 * for another reason.
 */
function SessionBarStates() {
  const actions = useMemo(() => createActions(() => true), []);
  const states = [
    ["listed", null, "gemini-4-hydrogen-high"],
    ["loading", "loading", null],
    ["signed-out", "signed_out", null],
    ["unavailable", "unavailable", null],
  ] as const;
  return (
    <div className="grid min-w-0 flex-1 grid-cols-4 items-end gap-xl p-xl" data-desk-scene-session-bar="true">
      {states.map(([key, missing, model]) => (
        <div key={key} className="flex min-w-0 flex-col rounded-xl border border-border px-md py-sm" data-desk-scene-session-bar-state={key}>
          <SessionAgentBar
            agent={{ kind: "agy", label: "Antigravity" }}
            model={{ value: model, label: AGY_MODELS.find((one) => one.id === model)?.label ?? null, byDefault: null, choices: missing ? [] : AGY_MODELS, missing, fixed: null }}
            effort={{ value: null, label: null, byDefault: null, choices: ["low", "medium", "high", "xhigh", "max"].map((id) => ({ id, label: id })), missing: null, fixed: null }}
            switchHint={{ model: "/model", effort: "/effort" }}
            signIn={<SignInCommand agent="antigravity" machine={null} actions={actions} />}
            open="model"
            onModel={noop}
            onEffort={noop}
          />
        </div>
      ))}
    </div>
  );
}

/** Claude Code's list as it read on 2026-12-09: each alias, its name, and the model a session started with it records. */
const CLAUDE_LIST: ModelCatalog = {
  state: "ready",
  models: ["opus", "fable", "sonnet", "haiku"],
  labels: { opus: "Opus 5.5", fable: "Fable 5.2", sonnet: "Sonnet 5.5", haiku: "Haiku 5.5" },
  runs: { opus: "claude-opus-5-5", fable: "claude-fable-5-2", sonnet: "claude-sonnet-5-5", haiku: "claude-haiku-5-5" },
  runsDefault: "opus",
  efforts: { opus: { default: "xhigh" }, fable: { default: "xhigh" }, sonnet: { default: "high" }, haiku: { default: "medium" } },
};

/**
 * A session's bar for each source of its choice, through the bar's own rule
 * (`sessionBarSlots`): the model and effort a reply ran with beside the default, before any reply, a reply that
 * failed (only recorded), a model picked in Hide, a long name in a narrow panel, and the menu the default's
 * model is marked in, while it runs and after another is picked.
 */
function SessionBarDefaults() {
  const { t } = useInterfaceTranslation();
  const replied = (value: string) => ({ value, from: "replied" as const });
  const cases: readonly { key: string; kind: string; choice: SessionThreadSection["choice"]; catalog: ModelCatalog; narrow?: true; open?: "model" }[] = [
    { key: "replied", kind: "claude", choice: { model: replied("claude-opus-5-5"), effort: replied("xhigh") }, catalog: CLAUDE_LIST },
    { key: "before-reply", kind: "claude", choice: {}, catalog: CLAUDE_LIST },
    { key: "recorded", kind: "pi", choice: { model: { value: "anthropic/claude-haiku-5-5", from: "recorded" }, effort: { value: "medium", from: "recorded" } }, catalog: { state: "ready", models: ["anthropic/claude-haiku-5-5"] } },
    { key: "picked", kind: "claude", choice: { model: { value: "sonnet", from: "picked" }, effort: replied("xhigh") }, catalog: CLAUDE_LIST },
    { key: "narrow", kind: "omp", choice: { model: replied("openrouter/anthropic/claude-haiku-4.5"), effort: replied("high") }, catalog: { state: "ready", models: ["openrouter/anthropic/claude-haiku-4.5"] }, narrow: true },
    { key: "menu", kind: "claude", choice: { model: replied("claude-opus-5-5"), effort: replied("xhigh") }, catalog: CLAUDE_LIST, open: "model" },
    { key: "menu-picked", kind: "claude", choice: { model: { value: "sonnet", from: "picked" }, effort: replied("xhigh") }, catalog: CLAUDE_LIST, open: "model" },
  ];
  return (
    <div className="flex min-w-0 flex-1 flex-col items-end gap-md p-xl" data-desk-scene-session-bar-default="true">
      {cases.map(({ key, kind, choice, catalog, narrow, open }) => {
        const slots = sessionBarSlots(kind, choice, catalog, false, t);
        const adapter = agentAdapter(kind);
        return (
          <div key={key} className={cn("flex min-w-0 flex-col rounded-xl border border-border px-md py-sm", narrow ? "w-(--size-picker-popover)" : "w-full", open ? "mt-(--size-picker-popover)" : null)} data-desk-scene-session-bar-default-case={key}>
            <SessionAgentBar
              agent={{ kind, label: adapter?.picker_label ?? kind }}
              model={slots.model}
              effort={slots.effort}
              switchHint={{ model: switchCommand(adapter?.switch?.model), effort: switchCommand(adapter?.switch?.effort) }}
              open={open ?? null}
              onModel={noop}
              onEffort={noop}
            />
          </div>
        );
      })}
    </div>
  );
}

/** Claude Code's models as its bot session offers them, each with the model it runs as from this machine's list. */
const CLAUDE_BOT: DeskAgent = {
  id: "claude",
  label: "Claude Code",
  state: "ready",
  detail: null,
  signed_in: true,
  login_command: "claude /login",
  models: [
    { id: "default", label: "Default (recommended)" },
    { id: "opus", label: "Opus 5.5", runs: "claude-opus-5-5", cli_default: true, default_effort: "xhigh" },
    { id: "fable", label: "Fable 5.2", runs: "claude-fable-5-2" },
    { id: "sonnet", label: "Sonnet 5.5", runs: "claude-sonnet-5-5" },
  ],
  efforts: [{ id: "high", label: "High" }, { id: "xhigh", label: "Xhigh" }, { id: "max", label: "Max" }],
};

/**
 * A Hide Bot thread's box bar for each source of its choice, by the session bar's rule (`shownValue`): what a reply ran
 * with beside the default, before any reply, a pick, a long name no entry runs as in a narrow box, and the menu the
 * default's model is marked in.
 */
function BotBarDefaults() {
  const replied = (value: string) => ({ value, from: "replied" as const });
  const selection = { agent: "claude" as const, model: null, effort: null };
  const cases: readonly { key: string; choice: ThreadChoice; picked?: string; narrow?: true; open?: "model" }[] = [
    { key: "replied", choice: { model: replied("claude-opus-5-5"), effort: replied("xhigh") } },
    { key: "before-reply", choice: { model: { value: "claude-opus-5-5", from: "recorded" } } },
    { key: "picked", choice: { model: { value: "sonnet", from: "picked" }, effort: replied("xhigh") }, picked: "sonnet" },
    { key: "narrow", choice: { model: replied("claude-opus-5-5-20261201-long-context-preview"), effort: replied("max") }, narrow: true },
    { key: "menu", choice: { model: replied("claude-opus-5-5"), effort: replied("xhigh") }, open: "model" },
  ];
  return (
    <div className="flex min-w-0 flex-1 flex-col items-end gap-md p-xl" data-desk-scene-bot-bar-default="true">
      {(["idle", "loading", "failed", "empty"] as const).map((model_list) => (
        <DeskAgentBar key={model_list} agents={[{ ...CLAUDE_BOT, models: [], efforts: [], model_list }]} selection={selection} onLoadModels={noop} onAgent={noop} onModel={noop} onEffort={noop} />
      ))}
      {cases.map(({ key, choice, picked, narrow, open }) => (
        <div key={key} className={cn("flex min-w-0 flex-col rounded-xl border border-border px-md py-sm", narrow ? "w-(--size-picker-popover)" : "w-full", open ? "mt-(--size-picker-popover)" : null)} data-desk-scene-bot-bar-default-case={key}>
          <DeskAgentBar fixed agents={[CLAUDE_BOT]} selection={{ ...selection, model: picked ?? null }} choice={choice} open={open ?? null} onAgent={noop} onModel={noop} onEffort={noop} />
        </div>
      ))}
    </div>
  );
}

/** Hide handed every scene session its task, and the letters from a bot thread are Hide's. */
const SCENE_BOTS: SessionBots = { handed: HIDE_FACE, ofThread: () => HIDE_FACE };

/** A session whose pane is gone, read from the record Hide keeps (frame K): no composer, no terminal, 이어서 하기 at its foot. */
function EndedColumn({ record }: { record: DeskRecord }) {
  const actions = useMemo(() => createActions(() => true), []);
  const job = useMemo(() => recordCard(record), [record]);
  const lines = useMemo(() => threadLines(RECORD_THREAD, {}, sceneSession), []);
  const resume = <LineButton icon={<PlayIcon aria-hidden="true" />} label="이어서 하기" blocked={null} busy={false} onClick={noop} data="resume" id={record.session.session_id} />;
  return <>
    <SessionHead paneId={record.pane_id} title={record.title} job={job} row={null} pane={null} machine={null} disconnected={false} sleeping={false} ended={{ pulls: record.pull_requests }} explorerOpen={false} filesChord={null} terminalChord={null} deskActions={actions} onFiles={noop} onTerminal={noop} onOwnTab={noop} />
    <ThreadView job={job} lines={lines} views={null} bots={SCENE_BOTS} composer={{ value: "", tray: sceneTray([]), onChange: noop, onSend: noop }} foot={<SessionRecordFoot endedAt={record.ended_at_unix_ms} resume={resume} blocked={null} />} {...PART_ACTIONS} />
  </>;
}

/** A display of Desk's own desk as a scene sets it. */
const display = (id: string, fields: Partial<ViewDisplaySnapshot> & Pick<ViewDisplaySnapshot, "kind" | "label">): ViewDisplaySnapshot => ({ id, tab_id: null, path: "", committed: null, preview: false, state: "open", reason: null, ...fields });

/** Desk's own desk (PRD desk-own-desk): the View areas drawn on Desk's displays, one area with `active` in front. */
function SceneDesk({ displays, active, actions }: { displays: ViewDisplaySnapshot[]; active: string; actions: ReturnType<typeof createActions> }) {
  const view = useMemo(() => ({ device_id: "local", path: "hide:desk", thread: null, opened: 0, in_front_since: 0, layout: { root: { area: { id: "a1", active, displays } }, active_area: "a1", display_count: displays.length, limits: { areas: 6, depth: 3, displays: 32 } } satisfies ViewLayoutSnapshot }), [displays, active]);
  return (
    <div className="flex min-h-0 min-w-0 flex-1" data-workspace-screen={DESK_SCREEN}>
      <DeskViewAreas view={view} ends={{ onClose: noop, expanded: false, onExpand: noop, panel: false }} actions={actions} />
    </div>
  );
}

const WIDTHS = { view_width: null, session_width: null };

const S7_DESK = [
  display("notes", { kind: "file", label: "notes.md", path: "/work/hide/notes.md", state: "waiting", reason: "notes.md", origin: { device_id: "local", path: "/work/hide" } }),
  display("page", { kind: "browser", label: "compare-dark", url: "http://127.0.0.1:4399/compare?theme=dark" }),
];

const MISSION_DESK = [display("map", { kind: "card", label: "Desk 1차", card: { kind: "mission", mission: "mission-1" } })];

/** Desk's room as a scene sets it: its head across it, and what stands at the right in its panel, 개요 (`glance`) or 스레드. */
function Room({ chat, session = null, glance = false, panel = null, bot = false, talking = false }: { chat: ReactNode; session?: ReactNode; glance?: boolean; panel?: ReactNode; /** The head carries the bot's `⚙`. */ bot?: boolean; /** The room's box talks: `· 대화 중` in the head. */ talking?: boolean }) {
  const side = session === null ? null : <RoomPanel tab={glance ? "overview" : "threads"} threads={12} wide={false} narrow={false} onTab={noop} onWide={noop} onFold={noop}>{session}</RoomPanel>;
  return <DeskRoom head={<DeskRoomHead><ChatHead bot={bot} talking={talking} /></DeskRoomHead>} chat={chat} side={side} panel={panel} widths={WIDTHS} onDim={noop} onWidth={noop} />;
}

const NO_AUTOMATION_PRESSES: AutomationPresses = { onAction: noop, onChange: noop, onEditTask: noop, onCompose: noop };

/**
 * The bot's automations as 개요 draws them (operator 2026-12-06, Doop `tpdLtpGW1w`): one that repeats, a once automation
 * booked for later, and one whose time was taken, behind `› 끝남 1`.
 */
function sceneAutomations(): Automation[] {
  const now = Date.now();
  const base = { task: "", agent: { kind: "claude" }, folder: { path: "/w", default: true, worktree: false }, running: false, done: false, unseen: 0, records: [], bot: { id: "hide" } };
  const once = (date: string) => ({ kind: "once", date, time: "15:00" }) as const;
  return [
    { ...base, id: "daily", name: "아침 PR 정리", schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: now + 9 * 3_600_000 },
    { ...base, id: "booked", name: "배포 전 체크리스트 돌리기", schedule: once("2099-12-08"), reads_as: once("2099-12-08"), next_run_at_unix_ms: now + 48 * 3_600_000 },
    { ...base, id: "ended", name: "릴리스 노트 초안", schedule: once("2026-12-05"), reads_as: once("2026-12-05"), next_run_at_unix_ms: null, done: true, records: [{ kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: now - 26 * 3_600_000, ended_at_unix_ms: now - 26 * 3_600_000 + 240_000, state: "succeeded", attempt: 1, opened: false, resumable: false, thread: { number: 57, state: "done" } }] },
  ] as unknown as Automation[];
}

/** 개요 over the story's jobs: the mission a thread started and the files the bot opened, past the newest three (drawing ⑬; mission-134). */
/** A bot connection the 개요 scene lists while it has work to show, used three minutes ago. */
/** A region pick's bundle as the host reads it (mission-156): three lines of a chat and no picture. */
const SCENE_BUNDLE: AskBundle = {
  v: 2, kind: "region", unit: "point", capturedAt: 0, readAt: 0, app: { name: "카카오톡", pid: 1 }, window: { id: "w1", title: "민지", bounds: [0, 0, 400, 600], frame: "visible", url: null }, focus: null,
  pieces: ["다음 주 화요일 7시에 강남에서 저녁 어때?", "역 근처 그 파스타집!", "좋아"].map((text) => ({ role: "text", text, depth: 0, bounds: null, visible: true })),
  elements: [], region: { screen: [0, 0, 300, 120], window: [0, 0, 300, 120] }, image: null,
  completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "failed" },
};

const SCENE_WORDS = "이 약속 캘린더에 넣어줘";
const SCENE_ANSWER = "캘린더에 넣었어요. 12월 22일 화요일 오후 7시, 역 근처 식당이에요.";
const SCENE_PICKED = "/state/attachments/6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4c-0-메신저.png";

/** A messenger's window and a part of it as the press would have taken them, and its app's icon, drawn in the theme's own colours. */
function sceneShots() {
  const style = getComputedStyle(document.documentElement), color = (name: string) => style.getPropertyValue(name);
  const draw = (width: number, height: number, type: string, paint: (on: CanvasRenderingContext2D) => void) => {
    const canvas = document.createElement("canvas");
    Object.assign(canvas, { width, height });
    paint(canvas.getContext("2d")!);
    return canvas.toDataURL(type);
  };
  const block = (on: CanvasRenderingContext2D, fill: string, x: number, y: number, width: number, height: number, round: number) => {
    on.fillStyle = color(fill);
    on.beginPath();
    on.roundRect(x, y, width, height, round);
    on.fill();
  };
  const talk = (on: CanvasRenderingContext2D, top: number, rows: number) => {
    for (let at = 0; at < rows; at += 1) block(on, at % 3 === 1 ? "--selected" : "--raised", at % 3 === 1 ? 560 : 40, top + at * 84, at % 2 ? 300 : 420, 60, 24);
  };
  const base64 = (url: string) => url.slice(url.indexOf(",") + 1);
  return {
    window: base64(draw(900, 620, "image/jpeg", (on) => { block(on, "--card", 0, 0, 900, 620, 0); block(on, "--border", 0, 0, 900, 56, 0); talk(on, 90, 6); })),
    region: base64(draw(900, 300, "image/jpeg", (on) => { block(on, "--card", 0, 0, 900, 300, 0); talk(on, 24, 3); })),
    icon: draw(32, 32, "image/png", (on) => { block(on, "--primary", 0, 0, 32, 32, 8); block(on, "--primary-foreground", 8, 9, 16, 11, 5); }),
  };
}

/** The room's box in one dictation state (`voiceScene.ts`), with words written before it where the state fills. */
function VoiceComposer({ state, now }: { state: VoiceSceneState; now: number }) {
  // Before the box draws, so a refusal's words are the desktop app's of that system.
  useState(() => standInDesktop(state));
  useVoiceScene(state, "room", now);
  return <ChatComposer selection={CLAUDE} voice="room" talks focused={state !== "voice-idle"} value={state === "voice-filled" ? "어제 머지된 PR 중에" : ""} />;
}

/** The mockup's section 3 conversation: a message spoken in talk mode and the bot's answer to it. */
function talkItems(now: number): DeskItem[] {
  return [
    { kind: "user", id: 1, text: "오늘 미션 어디까지 왔어?", at_ms: now - 40_000, mentions: [], spoken: true },
    { kind: "reply", id: 2, agent: "claude", text: "mission-166은 7단계 중 7단계 끝났고 설치까지 됐어요. mission-163은 PR 4135의 CI 결과를 기다리는 중이에요.", at_ms: now - 30_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
  ];
}

/** The room in talk mode (mockup section 3): the conversation, the turn being spoken at its foot, and the talk bar in the box's place. */
function TalkRoom({ state, now }: { state: VoiceSceneState; now: number }) {
  useTalkScene(state, "room", now);
  return (
    <DeskChatColumn composer={<ChatComposer selection={CLAUDE} voice="room" talks busy={state === "talk-answering"} />}>
      <DeskChat items={talkItems(now)} jobs={{}} agents={AGENTS} live={null} working={null} {...CHAT_ACTIONS} />
      <TalkSpeakingTurn box="room" />
    </DeskChatColumn>
  );
}

/** Hide & Peek in talk mode (mockup section 3, its right): the answer read, `읽는 중 · 말하면 멈춰요` under it, and the short talk bar. */
function AskTalkBoard({ now }: { now: number }) {
  useTalkScene("talk-ask", "ask-talk", now);
  const shots = useMemo(sceneShots, []);
  const update: AskPicked = { session: "scene", pick: 1, picking: true, folded: false, state: "ready", target: { kind: "region", app: "Figma", title: "" }, icon: shots.icon, preview: null, maxHeight: ASK_WINDOW.maxHeight, tail: null, height: null, bundle: SCENE_BUNDLE, failure: null };
  const items: DeskItem[] = [
    { kind: "user", id: 1, text: "이 버튼 여백 맞아?", at_ms: now - 20_000, mentions: [], spoken: true },
    { kind: "reply", id: 2, agent: "claude", text: "이 버튼은 여백이 위아래 달라요. 위가 아래보다 조금 넓어요.", at_ms: now - 10_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
  ];
  return (
    <div className="bg-card p-xl" style={{ width: ASK_WINDOW.width + CARD_SHADOW.side * 2 }} data-scene-state="talk-ask">
      <AskCard platform="darwin">
        <AskHead platform="darwin" title="여백 확인" canOpen onMove={noop} onHistory={noop} onNew={noop} onOpen={noop} onFold={noop} />
        <div className="px-xs pt-sm pb-xs">
          <DeskChat size="window" items={items} jobs={{}} agents={AGENTS} live={null} working={null} {...CHAT_ACTIONS} />
        </div>
        <AskBox update={update} draft="" voice="ask-talk" talkSend={sceneTalkSend} onChange={noop} onSend={noop} onRemove={noop} />
      </AskCard>
    </div>
  );
}

/** Hide & Peek's one box (mockup section 2): 🎤 at rest, listening, and the words it filled. */
function AskVoiceBoard({ now }: { now: number }) {
  useLayoutEffect(() => {
    useVoiceStore.setState({
      model: { state: "ready", percent: null, reason: null, size_bytes: 574_041_195 },
      session: { id: "scene", box: "ask-listening", mode: "dictate", phase: "listening", phrases: ["이 에러 메시지"], startedAt: now - 3_000 },
      levels: TALKING,
      // The third box takes these words at its caret, lit once, as a finished dictation leaves them.
      filled: { box: "ask-filled", text: "이 에러 메시지 무슨 뜻이야", id: 1 },
    });
  }, [now]);
  const bar = <DeskAgentBar agents={[CLAUDE_BOT]} selection={{ agent: CLAUDE_BOT.id, model: null, effort: null, profile: null }} onAgent={noop} onModel={noop} onEffort={noop} />;
  const shots = useMemo(sceneShots, []);
  const update: AskPicked = { session: "scene", pick: 1, picking: true, folded: false, state: "ready", target: { kind: "window", app: "Safari", title: "" }, icon: shots.icon, preview: null, maxHeight: ASK_WINDOW.maxHeight, tail: null, height: null, bundle: SCENE_BUNDLE, failure: null };
  const boxes: { name: string; voice: string; draft: string }[] = [
    { name: "1 열렸을 때", voice: "ask-idle", draft: "" },
    { name: "2 듣는 중", voice: "ask-listening", draft: "" },
    { name: "3 채워짐", voice: "ask-filled", draft: "" },
  ];
  return (
    <div className="grid grid-cols-3 items-start bg-card">
      {boxes.map(({ name, voice, draft }) => (
        <div key={name} data-scene-state={name} style={{ width: ASK_WINDOW.width + CARD_SHADOW.side * 2 }}>
          <p className="px-xl pt-lg text-subhead font-semibold text-foreground">{name}</p>
          <AskCard platform="darwin">
            <AskHead platform="darwin" title="새 대화" canOpen={draft !== ""} onMove={noop} onHistory={noop} onNew={noop} onOpen={noop} onFold={noop} />
            <SceneAskBox update={update} draft={draft} voice={voice} bar={bar} />
          </AskCard>
        </div>
      ))}
    </div>
  );
}

/** The small window's box keeping its own words, so a dictation's words land in it. */
function SceneAskBox({ draft, ...box }: { update: AskPicked; draft: string; voice: string; bar: ReactNode }) {
  const [words, setWords] = useState(draft);
  return <AskBox {...box} draft={words} onChange={setWords} onSend={noop} onRemove={noop} />;
}

/** The small ask window in its states, those of Doop `Hide & Peek 최종 UI` (12-17), 02 ①-③, first. */
function AskWindowBoard({ platform }: { platform: "darwin" | "win32" }) {
  keepSent("6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4c-0", "메신저.png", samplePicture());
  const shots = useMemo(sceneShots, []);
  const at = new Date().setHours(14, 14, 0, 0);
  const pick = (over: Partial<AskPicked>): AskPicked => ({ session: "scene", pick: 1, picking: true, folded: false, state: "ready", target: { kind: "window", app: "메신저", title: "" }, icon: shots.icon, preview: null, maxHeight: ASK_WINDOW.maxHeight, tail: null, height: null, bundle: null, failure: null, ...over });
  const picture = (data: string): AskImage => ({ mime: "image/jpeg", data, width: 1, height: 1, area: [0, 0, 1, 1], scale: 1, source: "window", takenAt: 0, complete: true });
  const read = (lines: number, data: string | null): AskBundle => ({ ...SCENE_BUNDLE, pieces: Array.from({ length: lines }, () => SCENE_BUNDLE.pieces[0]!), image: data === null ? null : picture(data) });
  const mine: DeskItem = { kind: "user", id: 1, text: SCENE_WORDS, at_ms: at, mentions: [], attachments: [{ name: "메신저 · 고른 영역.jpg", bytes: 1, path: SCENE_PICKED }] };
  const answer: DeskItem = { kind: "reply", id: 2, agent: "claude", text: SCENE_ANSWER, at_ms: at, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
  const live = (text: string, lines: DeskTurnLine[] = []) => ({ text, lines, cut: 0, mentions: [], missions: [] });
  // The steps an answer takes, drawn as the room draws them.
  const call = (id: string, title: string, status: "completed" | "in_progress" = "completed"): DeskTurnLine => ({ kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: id, title, kind: "execute", status, rawInput: { command: title } } });
  const steps: DeskTurnLine[] = [call("read", "hide app read"), { kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "대화에서 날짜와 장소를 찾았어요." } } }, call("calendar", "gws calendar list")];
  const region: Partial<AskPicked> = { target: { kind: "region", app: "메신저", title: "" }, bundle: read(3, shots.region) };
  // A bot's Hide & Peek conversations, the one that moved last first, each about the picture it was sent with.
  const now = Date.now();
  const peek = (number: number, title: string, about: string, minutes: number): DeskThreadRow => ({
    number, opener: { kind: "operator" }, at_unix_ms: now - minutes * 60_000, last_at_unix_ms: now - minutes * 60_000, agent: "claude", title, text: title, text_cut: false, files: 1,
    attachments: [{ name: `${about}.jpg`, bytes: 1, path: "p" }], preview: null, summary: null, replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1, source: "hotkey", bot: "hide", projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: now - minutes * 60_000,
  });
  const past = [peek(9, "메일 정리", "메일 · 고른 영역", 4), peek(7, "캘린더에 저녁 약속", "메신저 · 앱 전체", 52), peek(5, "표를 엑셀로", "Safari · 고른 영역", 60 * 26)];
  const states: { name: string; picking?: boolean; box: Partial<ComponentProps<typeof AskBox>>; selection?: DeskSelection; talk?: Pick<ComponentProps<typeof DeskChat>, "items" | "live" | "working" | "named">; /** The head's title and what stands in the card in place of a conversation (Hide & Peek's history, 2026-12-17). */ title?: string; listing?: boolean; body?: ReactNode }[] = [
    { name: "① 누른 직후", picking: true, box: { talking: true }, talk: { items: [mine, answer] } },
    { name: "② 앱을 붙이고 쓰는 중", picking: true, box: { talking: true, update: pick({ bundle: read(24, shots.window) }), draft: SCENE_WORDS }, talk: { items: [mine, answer] } },
    { name: "③ 하는 중", box: { talking: true }, talk: { items: [mine], live: live("", steps), working: { phase: "files", since: null } } },
    { name: "1 비어 있음", box: { update: pick({ bundle: read(24, shots.window) }) } },
    { name: "2 쓰는 중", box: { update: pick(region), draft: SCENE_WORDS } },
    { name: "3 창 읽는 중", box: { update: pick({ state: "reading", preview: picture(shots.window) }), draft: SCENE_WORDS, waiting: true, hint: "다 읽으면 보내요" } },
    { name: "4 답 기다림", box: { talking: true }, talk: { items: [mine], live: live(""), working: { phase: "thinking", since: null } } },
    { name: "5 답 쓰는 중", box: { talking: true, answering: true, onStop: noop }, talk: { items: [mine], live: live("다음 주 화요일 저녁 7시, 역 근처 식당으로 캘린더에", steps), working: { phase: "answering", since: null } } },
    { name: "과정 보이기", box: { talking: true }, talk: { items: [mine], live: live("", [...steps, call("add", "gws calendar insert", "in_progress")]), working: { phase: "files", since: null } } },
    { name: "6 답 끝", box: { talking: true }, talk: { items: [mine, answer] } },
    { name: "7 읽지 못함", box: { update: pick({ state: "failed", failure: platform === "win32" ? "read" : "permission" }), draft: SCENE_WORDS } },
    { name: "그림을 못 찍음", box: { update: pick({ bundle: read(24, null) }) } },
    { name: "그림 없이 보냄", box: { talking: true }, talk: { items: [{ ...mine, attachments: [] }, answer], named: new Map([[1, "메신저 · 고른 영역"]]) } },
    { name: "8 칩 지움", box: { talking: true, draft: "같은 날 오후 6시에 알림도 걸어줘" }, talk: { items: [answer] } },
    // Operator, 2026-12-18: a model and an effort chosen, the bar's names were cut beside `앱 붙이기`'s words.
    { name: "파일 붙임", box: { talking: true, draft: "이 메모도 같이 봐 줘", tray: sceneTray([{ id: "f1", name: "회의 메모.txt", size: 2_048, preview: null, state: "ready", read: 2_048 }]) }, selection: { agent: CLAUDE_BOT.id, model: "sonnet", effort: "high", profile: null }, talk: { items: [mine, answer] } },
    { name: "모델과 노력 고름", box: { talking: true }, selection: { agent: CLAUDE_BOT.id, model: "sonnet", effort: "high", profile: null }, talk: { items: [mine, answer] } },
    { name: "로그인이 풀려 기다림", box: { talking: true, held: { words: "Claude Code 로그인이 풀렸어요 · 써 둔 말은 풀리면 가요", onOpen: noop } }, talk: { items: [mine] } },
    { name: "지난 대화 목록", title: "메일 정리", listing: true, box: {}, body: <AskHistory rows={past} shown={9} more={2} onPick={noop} /> },
    { name: "새 대화 · 방금 대화로", box: {}, body: <AskPrevious row={past[0]!} just onContinue={noop} /> },
  ];
  return (
    <div className="grid grid-cols-4 items-start bg-card">
      {states.map(({ name, picking = false, box, selection = { agent: CLAUDE_BOT.id, model: null, effort: null, profile: null }, talk, title, listing = false, body }) => (
        <div key={name} data-scene-state={name} style={{ width: ASK_WINDOW.width + CARD_SHADOW.side * 2 }}>
          <p className="px-xl pt-lg text-subhead font-semibold text-foreground">{name}</p>
          <AskCard platform={platform} picking={picking}>
            <AskHead platform={platform} title={title ?? (talk ? "메일 정리" : "새 대화")} listing={listing} canOpen={talk !== undefined || Boolean(box.draft)} onMove={noop} onHistory={noop} onNew={noop} onOpen={noop} onFold={noop} />
            {body ?? (talk ? <div className="px-xs pt-sm pb-xs"><DeskChat size="window" jobs={{}} agents={[]} {...talk} {...CHAT_ACTIONS} /></div> : null)}
            <AskBox update={null} draft="" onChange={noop} onSend={noop} onRemove={noop} lead={<AttachButton picking={picking} onPress={noop} />} bar={<DeskAgentBar agents={[CLAUDE_BOT]} selection={selection} onAgent={noop} onModel={noop} onEffort={noop} />} {...box} />
          </AskCard>
        </div>
      ))}
    </div>
  );
}

/** 개요 as a scene sets it: the next automation's card, or none to run, and the week's row. */
function SceneGlance({ empty = false }: { empty?: boolean }) {
  return (
    <GlancePanel
      week={<BotWeekLine read={{ state: "ready", week: null, failed: false }} onOpen={noop} />}
      automation={<NextAutomationPart automations={empty ? [] : sceneAutomations()} zone={undefined} presses={NO_AUTOMATION_PRESSES} onAll={noop} newForm={null} />}
    />
  );
}

/** A thread's projects for the list head's `파일`: none, one, several. */
const LIST_HEAD_FOLDERS = [[], [{ id: "w1", label: "hide", path: "/repo" }], [{ id: "w1", label: "hide", path: "/repo" }, { id: "w2", label: "hide-private", path: "/repo-private" }]] as const satisfies readonly (readonly { id: string; label: string; path: string }[])[];

export function DeskScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const state = (params.get("state") ?? "s1") as SceneState;
  if (!DESK_SCENES.some((scene) => scene.state === state)) throw new Error(`Unknown Desk scene ${state}`);
  const now = useMemo(() => Date.now(), []);
  const jobs = useMemo(() => storyJobs(now), [now]);
  const actions = useMemo(() => createActions(() => true), []);
  const mission = useMemo(() => missionFixture("running", now), [now]);
  const layout = useMemo(() => missionLayoutScene(mission.mission, now), [mission, now]);
  useLayoutEffect(() => {
    // The mission scene's map is Hide's own mission map, drawn from the store as the mission scene draws it; frame Q's answer names missions of its own.
    const missions = state === "mission-layout" ? layout.missions : (mission.rest as { missions: { items: { title: string }[] } }).missions.items.map((one) => ({ ...one, title: "Desk 1차" }));
    useShellStore.setState({ rest: { ...mission.rest, missions: { items: missions } } as unknown as SnapshotRest, agents: [], connection: "live" });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", params.get("scale") ?? "1");
    useBrowserStore.setState({ stills: { page: PICTURES.dark } });
  }, [mission, layout, state, theme, params]);

  const pick = (...ids: string[]) => ids.map((id) => jobs[id]!);
  const chat = (items: DeskItem[], composer: ReactNode, options: { jobs?: Record<string, DeskJob>; live?: DeskLiveAnswer | null; working?: WorkingPhase; place?: number; queued?: DeskQueuedMessage[] } = {}) => (
    <DeskChatColumn composer={composer}>
      <DeskChat items={items} jobs={options.jobs ?? jobs} agents={AGENTS} live={options.live ?? null} working={options.working ? { phase: options.working, since: now - 3_000, place: options.place } : null} queued={options.queued ?? []} {...CHAT_ACTIONS} />
    </DeskChatColumn>
  );
  let sidebar: ReactNode = <SceneSidebar jobs={pick("mention", "gallery", "release")} selected={null} />;
  let body: ReactNode;
  switch (state) {
    case "s1": {
      // A new conversation while threads from before still run: the sidebar shows them, and the empty Desk counts nothing.
      const running = pick("mention", "gallery", "release");
      sidebar = <SceneSidebar jobs={running} selected={null} />;
      body = <Room chat={<DeskChatColumn composer={<ChatComposer selection={CLAUDE} />}><DeskEmpty bot={null} project={params.get("examples") !== "start"} onExample={noop} /></DeskChatColumn>} />;
      break;
    }
    case "s2":
      body = <Room chat={chat(handoffItems(now), <ChatComposer selection={CLAUDE} />, { working: "sessions" })} />;
      break;
    case "s8":
      body = <Room chat={chat(turnLineItems(now), <ChatComposer selection={CLAUDE} />)} />;
      break;
    case "s8-working":
    case "s8-focus":
      body = <Room chat={chat(turnLineItems(now).slice(0, 3).concat({ kind: "user", id: 90, text: "파리크라상 교육 자료를 어떻게 구성할지 계획을 세워 줘.", at_ms: now - 90_000, mentions: [] }), <ChatComposer selection={CLAUDE} answering focused={state === "s8-focus"} />, { live: turnLineLive(now), working: "other" })} />;
      break;
    case "s8-preparing":
      body = <Room chat={chat(turnLineItems(now).slice(0, 3), <ChatComposer selection={CLAUDE} value="다음 주 일정만 다시 알려줘" preparing focused />)} />;
      break;
    case "s8-loading":
    case "s8-waiting":
      body = <Room chat={chat(turnLineItems(now).slice(0, 3).concat({ kind: "user", id: 90, text: "다음 주 일정만 다시 알려줘", at_ms: now - 3_000, mentions: [] }), <ChatComposer selection={CLAUDE} answering={state === "s8-loading"} />, state === "s8-loading" ? { working: "loading" } : { working: "waiting", place: 2 })} />;
      break;
    case "s2b":
      body = <Room chat={chat(statusItems(now), <ChatComposer selection={CLAUDE} />)} />;
      break;
    case "s3":
      sidebar = null;
      body = <CardStates />;
      break;
    case "s4": {
      const gallery = deskJob(jobs.gallery!, { activity: "working", ask: null, question: null, now: "다크 모드 찍는 중", plan: { done: 3, total: 5 } });
      const thread = galleryThread();
      const items: DeskItem[] = [
        { kind: "user", id: 1, text: "갤러리 캡처 라이트·다크로 비교해줘", at_ms: now, mentions: [] },
        { kind: "reply", mentions: [], missions: [], agent: "claude", id: 2, text: "갤러리 비교를 새 스레드로 띄웠어요.", at_ms: now, state: "done", thought_ms: null, steps: {} },
        { kind: "job", id: 3, job_id: "gallery" },
        // A post that starts with a long quote: its head is cut at the message's width, never wider than the conversation.
        { kind: "user", id: 4, text: "> [갤러리 비교를 새 스레드로 띄웠어요. 라이트와 다크 캡처를 나란히 놓고 글자 대비와 테두리, 그림자까지 비교해 볼게요](#item-2)\n> 갤러리 비교를 새 스레드로 띄웠어요.\n\n테두리만 먼저 봐 줘", at_ms: now, mentions: [] },
      ];
      body = <Room chat={chat(items, <ChatComposer selection={CLAUDE} />, { jobs: { gallery } })}
        session={<ThreadColumn job={gallery} updates={thread.updates} parts={thread.parts} />} />;
      break;
    }
    case "glance":
      body = <Room chat={chat(statusItems(now), <ChatComposer selection={CLAUDE} />)} bot glance session={<SceneGlance />} />;
      break;
    case "glance-empty":
      body = <Room chat={chat(statusItems(now), <ChatComposer selection={CLAUDE} />)} bot glance session={<SceneGlance empty />} />;
      break;
    case "glance-crumb": {
      const thread = galleryThread();
      const gallery = jobs.gallery!;
      body = <Room chat={chat(statusItems(now), <ChatComposer selection={CLAUDE} />)}
        session={<><GlanceCrumb title={gallery.title} lead={<AgentMark kind={gallery.agent_kind} />} onBack={noop} /><ThreadColumn job={gallery} updates={thread.updates} parts={thread.parts} /></>} />;
      break;
    }
    case "s5": {
      const items: DeskItem[] = [{ kind: "job", id: 1, job_id: "record" }, { kind: "job", id: 2, job_id: "gallery" }];
      body = <Room chat={chat(items, <ChatComposer selection={CLAUDE} />, {})}
        session={<ThreadColumn job={jobs.record!} updates={RECORD_THREAD} focused draft="응 지우고 다시 빌드해" />} />;
      break;
    }
    case "s7": {
      const done = deskJob(jobs.gallery!, { activity: "done", ask: null, question: null, summary: "차이 3곳", plan: { done: 5, total: 5 }, outputs: [OUTPUTS.compareLight, OUTPUTS.compareDark, OUTPUTS.notes] });
      const items: DeskItem[] = [{ kind: "job", id: 1, job_id: "gallery" }];
      // The session's page opened on Desk's desk as a page of Desk's own (B34), drawn from its still.
      body = <Room chat={chat(items, <ChatComposer selection={CLAUDE} />, { jobs: { gallery: done } })}
        panel={<SceneDesk displays={S7_DESK} active="page" actions={actions} />}
        session={<ThreadColumn job={done} updates={GALLERY_DONE_THREAD.updates} parts={GALLERY_DONE_THREAD.parts} />} />;
      break;
    }
    case "agent":
      body = <Room chat={chat(switchedItems(now), <ChatComposer selection={CODEX} menuOpen="agent" />)} />;
      break;
    case "agent-bar-long":
      body = <Room chat={chat(switchedItems(now), <ChatComposer agents={AGENTS_LONG_MODEL} selection={{ agent: "claude", model: "default", effort: null, profile: "p-work" }} />)} />;
      break;
    case "agent-profiles":
      body = <Room chat={chat(switchedItems(now), <ChatComposer agents={AGENTS_PROFILED} selection={{ ...CLAUDE, profile: "p-work" }} menuOpen="agent" />)} />;
      break;
    case "agent-preparing":
      body = <Room chat={chat([], <ChatComposer agents={AGENTS_PREPARING} selection={CLAUDE} menuOpen="agent" />)} />;
      break;
    case "mention":
    case "mention-open":
    case "mention-search":
    case "mention-empty":
    case "mention-project": {
      const query = state === "mention-search" ? "리뷰" : state === "mention-empty" ? "zzzz" : "";
      const section = state === "mention-empty" ? { sessions: [], projects: [], threads: [] } : { sessions: menuSessions(now), projects: MENU_PROJECTS, threads: [] };
      const tree = mentionTree(section, query, state === "mention-open" ? { "agent-holder": true } : {});
      const entered = state === "mention-project" ? { project: MENU_PROJECTS[0]!, sessions: enteredSessions(now) } : null;
      const active = state === "mention-project" ? "session:agent-record-now" : state === "mention-empty" ? "" : `session:${(state === "mention-open" ? tree.rows[2] : tree.rows[0] ?? tree.found[0])!.session.id}`;
      const menu = <DeskMentionMenu tree={tree} searching={query !== ""} entered={entered} active={active} onActive={noop} onSession={noop} onProject={noop} onFold={noop} onBack={noop} />;
      body = <Room chat={chat(mentionItems(now), <ChatComposer selection={CLAUDE} value={state === "mention-project" ? "@herdr-ide " : `@${query}`} mention={menu} />)} />;
      break;
    }
    case "command":
    case "command-search":
    case "command-codex":
    case "command-none":
    case "command-waiting":
    case "command-unread":
    case "command-not-installed": {
      // Feedback 1 frame P 가: the panel as wide as the box, eight pixels over it.
      const codex = state === "command-codex";
      const query = state === "command-search" ? "co" : state === "command-none" ? "xyz" : "";
      const rows = commandRows(codex ? CODEX_COMMANDS : SCENE_COMMANDS, query);
      const panel: DeskCommandPanel = state === "command-waiting" ? { kind: "waiting" } : state === "command-unread" ? { kind: "unread", why: "sign_in" } : state === "command-not-installed" ? { kind: "unread", why: "not_installed" } : rows.length ? { kind: "rows", commands: rows } : { kind: "none" };
      const menu = <DeskCommandMenu agent={codex ? "Codex" : "Claude Code"} panel={panel} query={query} active={(codex ? rows[1] : rows[0])?.name ?? ""} onActive={noop} onPick={noop} />;
      body = <Room chat={chat(mentionItems(now), <ChatComposer selection={codex ? CODEX : CLAUDE} value={`/${query}`} mention={menu} />)} />;
      break;
    }
    case "command-answers": {
      const items: DeskItem[] = [
        { kind: "user", id: 93, text: "/compact", at_ms: now - 60_000, mentions: [] },
        { kind: "reply", id: 94, agent: "claude", text: "", at_ms: now - 50_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
        { kind: "user", id: 95, text: "/logout", at_ms: now - 10_000, mentions: [] },
        { kind: "notice", id: 96, notice: "command_left_out", agent: "codex", detail: null },
      ];
      body = <Room chat={chat(items, <ChatComposer selection={CLAUDE} />)} />;
      break;
    }
    case "new-topic": {
      const items: DeskItem[] = [
        { kind: "user", id: 90, text: "결제는 카드로 하고 청구서는 보내지 마", at_ms: now - 120_000, mentions: [] },
        { kind: "reply", id: 91, agent: "claude", text: "카드 결제로 정리했어요. 청구서는 보내지 않을게요.", at_ms: now - 110_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
        { kind: "topic", id: 92, at_ms: now - 100_000 },
        { kind: "user", id: 93, text: "다음 주 부산 여행 일정 짜 줘", at_ms: now - 60_000, mentions: [] },
        { kind: "reply", id: 94, agent: "claude", text: "부산 2박 3일 일정을 짜 볼게요.", at_ms: now - 50_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
        { kind: "user", id: 95, text: "/clear", at_ms: now - 10_000, mentions: [] },
        { kind: "notice", id: 96, notice: "restart_in_room", agent: "claude", detail: null },
      ];
      body = <Room chat={chat(items, <ChatComposer selection={CLAUDE} />)} />;
      break;
    }
    case "composer-chips":
      body = <Room chat={chat(chipItems(now), <ChatComposer selection={CLAUDE} value={CHIP_TEXT} mentions={[CHIP_SESSION, CHIP_PROJECT]} />)} />;
      break;
    case "attachments": {
      // B41, B42 (Doop ⑦-b, ⑦-c): a sent message with its picture and file over the bubble; Desk's box with a picture and a file past
      // the cap, which holds send; the session's box with a file still being read in.
      const stage = "6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b-0";
      keepSent(stage, "끊김.png", samplePicture());
      const sent: DeskItem[] = [{ kind: "user", id: 61, text: "이 화면이랑 로그 보고 왜 끊기는지 봐 줘", at_ms: now - 60_000, mentions: [], attachments: [
        { name: "끊김.png", bytes: 182_000, path: `/state/attachments/${stage}-끊김.png` },
        { name: "설치-로그.txt", bytes: 84_000, path: "/state/attachments/6f1d2c3b-4a5e-4f60-8a7b-9c0d1e2f3a4b-1-설치-로그.txt" },
      ] }];
      const shot: TrayFile = { id: "shot", name: "화면.png", size: 182_000, preview: sampleShot(), state: "ready", read: 182_000 };
      const zip: TrayFile = { id: "zip", name: "전체-로그.zip", size: 31 * 1024 * 1024, preview: null, state: "too_large", read: 0 };
      const log: TrayFile = { id: "log", name: "설치-로그.txt", size: 84_000, preview: null, state: "reading", read: 34_000 };
      const thread = conductorThread(jobs);
      body = <Room chat={chat(sent, <ChatComposer selection={CLAUDE} value="이 화면이랑 로그 보고 왜 끊기는지 봐 줘" files={[shot, zip]} />)}
        session={<ThreadColumn job={jobs.conductor!} updates={thread.updates} parts={thread.parts} draft="이 로그도 같이 봐 줘" files={[log]} />} />;
      break;
    }
    case "voice-idle":
    case "voice-listening":
    case "voice-live":
    case "voice-live-denied":
    case "voice-finishing":
    case "voice-filled":
    case "voice-model":
    case "voice-downloading":
    case "voice-failed":
    case "voice-loading":
    case "voice-disk":
    case "voice-denied":
    case "voice-denied-mac":
    case "voice-denied-windows":
    case "voice-denied-linux":
    case "voice-missing":
    case "voice-stalled":
    case "voice-unfinished":
    case "voice-cpu":
    case "voice-capped":
    case "voice-busy":
      body = <Room chat={chat(turnLineItems(now), <VoiceComposer state={state} now={now} />)} />;
      break;
    case "voice-ask":
      sidebar = null;
      body = <AskVoiceBoard now={now} />;
      break;
    case "talk-listening":
    case "talk-live":
    case "talk-converting":
    case "talk-answering":
    case "talk-reading":
    case "talk-no-voice":
      body = <Room talking chat={<TalkRoom state={state} now={now} />} />;
      break;
    case "talk-ask":
      sidebar = null;
      body = <AskTalkBoard now={now} />;
      break;
    case "ask-window":
    case "ask-window-windows":
      sidebar = null;
      body = <AskWindowBoard platform={state === "ask-window" ? "darwin" : "win32"} />;
      break;
    case "rail-same": {
      const thread = railDeskThread(now);
      sidebar = null;
      body = <div className="flex min-h-0 min-w-0 flex-1 flex-col"><ThreadColumn job={jobs.conductor!} updates={thread.updates} parts={thread.parts} bots={NO_BOTS} /></div>;
      break;
    }
    case "notices": {
      const updates = noticeConversation(now).updates.map(({ update }) => update);
      sidebar = null;
      body = <div className="flex min-h-0 min-w-0 flex-1 flex-col"><ThreadColumn job={jobs.conductor!} updates={updates} bots={NO_BOTS} /></div>;
      break;
    }
    case "parts": {
      const thread = conductorThread(jobs);
      body = <Room chat={chat(missionItems(now), <ChatComposer selection={CLAUDE} />, {})}
        session={<ThreadColumn job={jobs.conductor!} updates={thread.updates} parts={thread.parts} />} />;
      break;
    }
    case "pane":
      sidebar = <SceneSidebar jobs={pick("mention", "gallery", "release")} selected="mention" />;
      body = (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-desk-scene-pane="true">
          <div className="flex h-(--size-pane-header) shrink-0 items-center gap-xs border-b border-border bg-muted px-sm text-caption">
            <StatusMark mark="going" />
            <AgentMark kind="claude" />
            <span className="min-w-0 flex-1 truncate text-foreground">mention 버튼 정리</span>
          </div>
          {/* final.html ⑤: the turn row under the head starts with `#n`, back to the thread that started the session. */}
          <div className="flex h-(--size-pane-header) shrink-0 items-center gap-xs border-b border-border bg-card px-sm text-caption text-muted-foreground" data-desk-scene-pane-turn="true">
            <PaneThreadChipView thread={17} name="#17 mention 버튼 정리" face={<HideBotFace className="size-(--size-hide-badge)" />} onOpen={noop} />
            <span className="min-w-0 truncate">@ 버튼을 hover에서만 보이게 바꾸는 중</span>
          </div>
          {/* PRD bot-thread-analysis D-09, D-14: the same chip where a record line names the thread it came from, the bot's
              name before `#n`, and dimmed once that thread was deleted. */}
          <div className="flex h-(--size-pane-header) shrink-0 items-center gap-xs border-b border-border bg-card px-sm text-caption text-muted-foreground" data-desk-scene-thread-source="true">
            <span className="min-w-0 truncate">앱 tray 동작을 실제 앱에서 확인</span>
            <PaneThreadChipView thread={75} name="지킬 #75 봇 스레드 대화분석" bot="지킬" face={<HideBotFace className="size-(--size-hide-badge)" />} label="지킬 #75 해당 대목 열기" onOpen={noop} />
            <PaneThreadChipView thread={72} name="지킬 #72 계속 노란 점 원인" bot="지킬" face={<HideBotFace className="size-(--size-hide-badge)" />} label="지운 스레드 · 지킬 #72" gone onOpen={noop} />
          </div>
          <pre className="min-h-0 flex-1 overflow-hidden bg-background p-md font-mono text-caption text-subtle-foreground">{"⏺ PaneHeader의 @ 버튼을 hover에서만 보이게 바꿀게요.\n  Edit web/src/PaneHeader.tsx\n  Ran bash scripts/verify-web.sh --filter PaneHeader\n\n❯ 아이콘 크기도 14로 줄여 주세요\n\n⏺ 14로 줄일게요…"}</pre>
        </div>
      );
      break;
    case "mission":
      body = <Room chat={chat(missionItems(now), <ChatComposer selection={CLAUDE} />, {})}
        panel={<SceneDesk displays={MISSION_DESK} active="map" actions={actions} />}
        session={<ThreadColumn job={jobs["1b"]!} updates={WORKER_THREAD} />} />;
      break;
    case "outputs":
      body = <OutputsCriteria />;
      break;
    case "chat-states":
      body = <Room chat={chat(stateItems(now), <ChatComposer agents={AGENTS_PREPARING} selection={CODEX} answering queued={[{ id: 900, text: "끝나면 release 노트도 정리해줘", at_ms: now, mentions: [] }]} />, { live: { lines: [], cut: 0, text: "지금 돌고 있는 일은 세 개예요. @session(w1:record-now record-now)는 테스트를 돌리는 중이고 @session(w1:gallery 갤러리", mentions: [{ pane_id: "w1:record-now", name: "record-now", agent_kind: null, mark: null }], missions: [] } })} />;
      break;
    case "thread-states": {
      const fresh = deskJob(jobs.mention!, { id: "fresh", title: "로그 정리", state: "starting", now: null, plan: null, pull_requests: [], outputs: [] });
      const off: DeskJob = jobs.reel!;
      const column = (key: string, thread: ReactNode) => (
        <div key={key} className="flex min-h-0 min-w-0 flex-1 flex-col border-r border-border" data-desk-scene-thread-state={key}>{thread}</div>
      );
      body = (
        <div className="flex min-h-0 min-w-0 flex-1">
          {column("failed", <ThreadColumn job={jobs.release!} updates={[]} failure="no_record" />)}
          {column("reading", <ThreadColumn job={jobs.release!} updates={[]} reading />)}
          {column("empty", <ThreadColumn job={fresh} updates={[]} />)}
          {column("disconnected", <ThreadColumn job={off} updates={RECORD_THREAD} />)}
        </div>
      );
      break;
    }
    case "session-bar":
      sidebar = null;
      body = <SessionBarStates />;
      break;
    case "session-bar-default":
      sidebar = null;
      body = <SessionBarDefaults />;
      break;
    case "bot-bar-default":
      sidebar = null;
      body = <BotBarDefaults />;
      break;
    case "drop": {
      const items: DeskItem[] = [{ kind: "user", id: 1, text: "Windows 설치가 중간에 멈춰. 로그 붙일게", at_ms: now, mentions: [] }, { kind: "reply", mentions: [], missions: [], agent: "claude", id: 2, text: "로그를 주시면 어느 단계에서 멈췄는지 볼게요.", at_ms: now, state: "done", thought_ms: 8_000, steps: {} }];
      body = <Room chat={<DeskChatColumn composer={<ChatComposer selection={CLAUDE} />} tray={sceneTray([])} dragging>{<DeskChat items={items} jobs={jobs} agents={AGENTS} live={null} working={null} queued={[]} {...CHAT_ACTIONS} />}</DeskChatColumn>} />;
      break;
    }
    case "drop-session": {
      const thread = galleryThread();
      body = <Room chat={chat([{ kind: "job", id: 1, job_id: "gallery" }], <ChatComposer selection={CLAUDE} />, {})}
        session={<FileDropZone tray={sceneTray([])} dragging className="flex min-h-0 min-w-0 flex-1 flex-col"><ThreadColumn job={jobs.gallery!} updates={thread.updates} parts={thread.parts} /></FileDropZone>} />;
      break;
    }
    case "thread-left":
      body = <ThreadLeftStates />;
      break;
    case "tiles":
      body = <TileStates />;
      break;
    case "file-chips":
      body = <FileChipStates />;
      break;
    case "mission-layout":
      body = <Room chat={chat(layout.items, <ChatComposer selection={CLAUDE} />)} />;
      break;
    case "chips": {
      // Every session the answer names is a chip, the 17th on too; m349 is no longer listed, so it is dimmed with no status.
      const scene = chipsScene(now);
      const open = scene.facts.get(scene.open)!;
      const source = { facts: (session: DeskSessionRef) => (session.pane_id ? scene.facts.get(session.pane_id) ?? null : null), onOpen: noop };
      body = (
        <SessionChipProvider source={source}>
          <Room chat={chat(scene.items, <ChatComposer selection={CLAUDE} />)} />
          <aside className="flex shrink-0 flex-col gap-xs border-l border-border p-lg" data-desk-scene-chip-card="open">
            <h3 className="text-micro text-muted-foreground">칩에 마우스를 올리면</h3>
            <span><SessionChip session={{ name: open.card!.title, mark: open.mark, agent_kind: open.agent_kind, pane_id: scene.open }} onPress={noop} className="underline" /></span>
            <div className="w-(--size-pr-popover) max-w-full rounded-sm bg-popover text-popover-foreground shadow-overlay">
              <SessionCard job={open.card!} run={{ model: "Sol", effort: "high" }} since={open.since} parent={open.parent} onOpen={noop} onParent={noop} />
            </div>
          </aside>
        </SessionChipProvider>
      );
      break;
    }
    case "ended": {
      // The ended chip opens its record beside Desk with the ring; the dimmed one has no record and no press.
      const scene = endedScene(now);
      const ended = scene.facts.get(scene.record.pane_id)!;
      const source = { facts: (session: DeskSessionRef) => (session.pane_id ? scene.facts.get(session.pane_id) ?? null : null), onOpen: noop, open: scene.record.pane_id };
      body = (
        <SessionChipProvider source={source}>
          <Room chat={chat(scene.items, <ChatComposer selection={CLAUDE} />)} session={<EndedColumn record={scene.record} />} />
          <aside className="flex shrink-0 flex-col gap-xs border-l border-border p-lg" data-desk-scene-chip-card="ended">
            <h3 className="text-micro text-muted-foreground">칩에 마우스를 올리면</h3>
            <div className="w-(--size-pr-popover) max-w-full rounded-sm bg-popover text-popover-foreground shadow-overlay">
              <SessionCard job={ended.card!} since={ended.since} parent={null} onOpen={noop} onParent={noop} />
            </div>
          </aside>
        </SessionChipProvider>
      );
      break;
    }
    case "settings":
    case "settings-off":
      sidebar = null;
      // On, one row set to 묻기 so both answers show; off is every default, 바로 on each row.
      body = <div className="w-(--size-settings-sheet-w) max-w-full p-xl"><DeskSettingsTab settings={{ enabled: state === "settings", location: "desk", threads_cap: null }} onChange={noop} /></div>;
      break;
  }
  return (
    <TooltipProvider>
      <div className="flex h-screen min-w-0 bg-background text-body text-foreground" data-gallery-scene="desk" data-desk-scene={state}>
        {sidebar}
        {body}
      </div>
    </TooltipProvider>
  );
}

/** A Hide Bot thread's own work: a letter its session sent it, what it typed in that session's prompt, and Hide's line for a session that ended without a word. */
const BOT_PARENT_ITEMS: DeskItem[] = [
  { kind: "letter", id: 81, agent_id: "agent-3", pane_id: "w1:record-now", name: SESSIONS.recordNow.name, letter_kind: "request", line: "다크 모드 캡처도 같이 올릴까요?", body: "다크 모드 캡처도 같이 올릴까요?\n라이트만 올리면 리뷰에서 다시 물어볼 것 같아요.", letter_id: "letter-81", at_ms: 0, agent_kind: "codex", mark: SESSIONS.recordNow.mark },
  { kind: "answered", id: 82, agent_id: "agent-3", pane_id: "w1:record-now", name: SESSIONS.recordNow.name, sent: "[enter]", answer: "chose", at_ms: 0 },
  { kind: "session_end", id: 83, agent_id: "agent-3", pane_id: "w1:record-now", name: SESSIONS.recordNow.name, end: "done", turn: 0, at_ms: 0 },
];

/** The bot's question about one of its sessions, waiting. */
/** Hide's own question before a step in another app that is hard to undo: a message, a form and a delete. */
const CONFIRM_ASKS: DeskBotAsk[] = [
  ["카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?\n\n내일 10시 회의 자료 올려 뒀어요.\n확인하고 의견 주세요!", "보내기"],
  ["Chrome ‘시험 문의 양식’에서 ‘등록’ 버튼으로 이 내용을 제출할까요?\n\n이름: 김하나\n제목: 배송 날짜 문의\n내용: 금요일에 받을 수 있을까요?", "제출"],
  ["Finder ‘여행 사진’에서 이 항목을 삭제할까요?\n\n해변 3.jpg · 2.4MB · 12월 3일", "삭제"],
].map(([question, yes], at) => ({ kind: "ask", id: 101 + at, question: question!, choices: [yes!, "직접 할게요"], session: null, at_ms: 0, answer: null, screen: `s-1-${at}` }));

const BOT_ASK: DeskBotAsk = {
  kind: "ask", id: 91, question: "record-now가 결제 화면 문구를 바꾸는 PR을 열었어요. 지금 머지할까요?", choices: ["머지", "리뷰 후 머지", "닫기"],
  session: { agent_id: "agent-3", pane_id: "w1:record-now", name: SESSIONS.recordNow.name }, at_ms: 0, answer: null,
};

/**
 * Scene 3: every card state at the chat's width, each under the name of the
 * state it shows, then the lines that change no state and Desk's own
 * approval card, asked and answered.
 */
function CardStates() {
  const now = useMemo(() => Date.now(), []);
  return (
    <div className="flex min-h-0 flex-1 justify-center overflow-y-auto p-lg" data-desk-scene-cards="true">
      <div className="flex w-full max-w-(--size-editor-measure) min-w-0 flex-col gap-xs">
        {everyStateJobs(now).map(({ label, job }) => (
          <section key={job.id} className="flex min-w-0 flex-col gap-xxs">
            <h3 className="pt-xs text-micro text-muted-foreground">{label}</h3>
            <DeskChat items={[{ kind: "job", id: 1, job_id: job.id }]} jobs={{ [job.id]: job }} agents={AGENTS} {...CHAT_ACTIONS} />
          </section>
        ))}
        <h3 className="pt-sm text-micro text-muted-foreground">기존 세션에 보낸 편지 (띠, 누르면 전체)</h3>
        <DeskChat items={[{ kind: "handed", id: 1, agent_id: "agent-3", pane_id: "w1:record-now", name: SESSIONS.recordNow.name, project: "hide", letter_kind: "request", line: "갤러리 숫자 줄인 거 다크에서도 확인해줘", body: "갤러리 숫자 줄인 거 다크에서도 확인해줘\n라이트와 같은 간격인지도 같이 봐 주세요.", letter_id: null, read: true, agent_kind: "codex", mark: SESSIONS.recordNow.mark }]} jobs={{}} agents={AGENTS} {...CHAT_ACTIONS} />
        <h3 className="pt-sm text-micro text-muted-foreground">봇이 띄운 세션이 봇에게 보낸 편지 · 봇이 세션 창에 답한 줄 (PRD Hide Bot 2 B16, B17)</h3>
        <DeskChat items={BOT_PARENT_ITEMS} jobs={{}} agents={AGENTS} {...CHAT_ACTIONS} />
        <h3 className="pt-sm text-micro text-muted-foreground">봇의 확인 카드: 선택지, 그 아래 세션으로 가기 · 직접 답하기 (B18, B46)</h3>
        <DeskBotAskCard item={BOT_ASK} onAnswer={() => Promise.resolve(true)} onSession={noop} />
        <h3 className="pt-sm text-micro text-muted-foreground">직접 답하기를 누르면 · 선택지 없이 물으면 처음부터 한 줄</h3>
        <DeskBotAskCard item={{ ...BOT_ASK, id: 92 }} onAnswer={() => Promise.resolve(true)} onSession={noop} defaultOwn="월요일 오전에 머지해 줘" />
        <DeskBotAskCard item={{ ...BOT_ASK, id: 93, choices: [], session: null, question: "배포 전에 확인할 사람이 있을까요?" }} onAnswer={() => Promise.resolve(true)} onSession={noop} />
        <h3 className="pt-sm text-micro text-muted-foreground">다른 앱에서 되돌리기 힘든 일: 무엇을 어디에, 함께 가는 글 전체, 그 일의 말과 직접 할게요</h3>
        {CONFIRM_ASKS.map((item) => <div key={item.id} data-gallery-confirm={item.id}><DeskBotAskCard item={item} onAnswer={() => Promise.resolve(true)} /></div>)}
        <h3 className="pt-sm text-micro text-muted-foreground">답한 카드 · 봇이 다시 물어 바뀐 카드는 한 줄로 접힘</h3>
        <DeskBotAskCard item={{ ...BOT_ASK, id: 94, answer: { choice: 0, text: "머지", at_ms: 0, message: 95 } }} onAnswer={() => Promise.resolve(true)} onSession={noop} />
        <DeskBotAskCard item={{ ...BOT_ASK, id: 96, replaced: true, question: "이 폴더를 믿을지 세션 창에서 골라 주시겠어요?" }} onAnswer={() => Promise.resolve(true)} onSession={noop} />
        <h3 className="pt-sm text-micro text-muted-foreground">에이전트 바꿈 · Desk 자신의 승인 (로고 없는 유일한 ! 카드) · 답한 승인</h3>
        <DeskChat items={cardSceneItems()} jobs={{}} agents={AGENTS} {...CHAT_ACTIONS} />
        <h3 className="pt-sm text-micro text-muted-foreground">거절… 을 누르면 (한 줄은 Desk에게, 비우면 그냥 거절)</h3>
        <DeskApprovalCard item={{ ...WAITING_CARD, id: 56 }} onAnswer={noop} defaultRefusal="빌드 말고 타입 검사만 돌려줘" />
        <h3 className="pt-sm text-micro text-muted-foreground">긴 명령은 두 줄로 접힘</h3>
        <DeskApprovalCard item={LONG_CARD} onAnswer={noop} />
        <h3 className="pt-sm text-micro text-muted-foreground">같은 종류의 답이 여럿이면 에이전트가 붙인 이름 그대로 (Claude의 플랜 모드 나가기)</h3>
        <DeskApprovalCard item={{ ...WAITING_CARD, id: 58, card: "other", command: "ExitPlanMode", folder: null, options: PLAN_EXIT_OPTIONS }} onAnswer={noop} />
        <h3 className="pt-sm text-micro text-muted-foreground">매번 물어보기에서 실행 명령이 든 계획을 확인 · 명령 전문, 미션 폴더에서 실행 (D3, mission-151)</h3>
        <DeskApprovalCard item={{ ...WAITING_CARD, id: 59, command: "hide mission plan --file plan.json", folder: "~/projects/hide-app", plan_runs: ["pnpm --dir web exec vitest run src/missionLine.test.ts && test -f build/release/done", "curl -sf http://localhost:8080/health"] }} onAnswer={noop} />
        <h3 className="pt-sm text-micro text-muted-foreground">hide wait run 한 줄도 물음 (D2)</h3>
        <DeskApprovalCard item={{ ...WAITING_CARD, id: 60, command: "hide wait run \"test -f ../feat-parser/test-results/done\" --every 30s", folder: "~/projects/hide-app", runs: ["test -f ../feat-parser/test-results/done"] }} onAnswer={noop} />
      </div>
    </div>
  );
}

/** 결과물 기준 (D-65, B30): a session's View list as it is, and the outputs Desk keeps of it. */
function OutputsCriteria() {
  const { t } = useInterfaceTranslation();
  const kept: DeskOutput[] = [OUTPUTS.compareLight, OUTPUTS.galleryPage, OUTPUTS.notes, { ...OUTPUTS.pr, label: "PR 1902", pr_state: "merged" }];
  return (
    <div className="grid min-h-0 flex-1 grid-cols-2 content-start gap-xl p-xl" data-desk-scene-outputs="true">
      <section className="flex min-w-0 flex-col gap-xs">
        <h3 className="text-caption font-medium text-muted-foreground">View</h3>
        <ul className="flex min-w-0 flex-col gap-xxs">
          {SESSION_VIEWS.map((view) => {
            const kind = outputKindOf(view.kind);
            return (
              <li key={view.label} className={cn("flex min-w-0 items-center gap-xs text-caption", kind ? "text-subtle-foreground" : "text-muted-foreground line-through opacity-(--opacity-dimmed)")} data-desk-view-kept={kind ? "true" : "false"}>
                <OutputMark output={{ id: view.label, kind: kind ?? "doc", label: view.label, thumb: null, seen: true, pr_state: kind === "pr" ? "merged" : null, device_id: null, checkout: null, path: null, url: null }} />
                <span className="truncate">{view.label}</span>
                <span className="ml-auto font-mono text-micro text-muted-foreground">{view.kind}</span>
              </li>
            );
          })}
        </ul>
      </section>
      <section className="flex min-w-0 flex-col gap-xs">
        <h3 className="text-caption font-medium text-muted-foreground">{t("desk.outputs.title")}</h3>
        <DeskOutputs outputs={kept} onOpen={noop} />
      </section>
    </div>
  );
}

const LIST_ACTIONS: ThreadListActions = { onView: noop, onViewClose: noop, onViewsAll: noop, onMission: noop, onSession: noop, onClear: noop, onWorkspace: noop, onEnd: noop, onPull: noop, onTab: noop };

/**
 * A Hide Bot thread's head and left (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page rDxwRPDU0I): the
 * one-row head with the panel toggle closed with the orange dot and open with the green one and the mission and PR
 * chips, the list column with every group, PR, 브라우저 and 파일 open (operator, thread #94, 2026-12-11), a mission's line
 * with its Conductor asleep under it (thread #80) and picked while its map stands in front (thread #94), each 작업 row
 * state, the same column folded to its rail with a 작업 row picked in the sidebar's selection fill (thread #77), and 볼 것
 * all as picture cards.
 */
function ThreadLeftStates() {
  const conducted = missionFixture("repos", Date.now()).mission;
  const mission = { ...conducted, conductor: { ...conducted.conductor, pane_id: "w1:cond" } };
  const sessions: ListSession[] = [
    { pane: "w1:cond", name: "hide 공개 이슈 6건 정리", mark: "asleep", read: false, words: "잠듦", ended: false, agent: "claude", rank: 3 },
    { pane: "w1:a", name: "Windows 검사 실패", mark: "turn", read: false, words: "내 차례", ended: false, agent: "codex", rank: 0 },
    { pane: "w1:b", name: "멈춘 탭", mark: "going", read: false, words: "작업 중", ended: false, agent: "claude", rank: 2 },
    { pane: "w1:c", name: "원격 파일 보기", mark: "quiet", read: false, words: "쉬는 중", ended: false, agent: "claude", rank: 5 },
    { pane: "w1:d", name: "입력창 화살표", mark: null, read: false, words: "끝남", ended: true, agent: "codex", rank: null },
  ];
  const outputs = [OUTPUTS.compareLight, OUTPUTS.compareDark, OUTPUTS.notes, OUTPUTS.light1, OUTPUTS.light2, OUTPUTS.galleryPage];
  const pulls: SessionPull[] = mission.nodes.flatMap((node) => node.prs.map((pr) => ({
    url: pr.url!, number: pr.number, title: pr.number === 12 ? "로그인" : node.title, state: pr.state!, own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null,
  })));
  pulls.push({ ...pulls[0]!, url: "https://github.com/o/r/pull/1", number: 1, title: "PR 1" });
  // The desk's tabs: two pages, and two files the operator opened, one of them in two areas.
  const tabs = [
    display("page-1", { kind: "browser", label: "localhost:5173", url: "http://localhost:5173/gallery", title: "Hide gallery" }),
    display("plan", { kind: "file", label: "PLAN.md", path: "/repo/PLAN.md", origin: { device_id: "local", path: "/repo" } }),
    display("page-2", { kind: "browser", label: "github.com", url: "https://github.com/with-hide/hide/pull/3781", title: "PR 1" }),
    display("list", { kind: "file", label: "thread-list.tsx", path: "/repo/web/src/components/desk/thread-list.tsx", origin: { device_id: "local", path: "/repo" } }),
    display("plan-beside", { kind: "file", label: "PLAN.md", path: "/repo/PLAN.md", origin: { device_id: "local", path: "/repo" } }),
  ];
  const model = threadList({ outputs, more: false, stamps: new Map(), missions: [mission], started: sessions.map((one) => one.pane), opened: [], lines: new Map(sessions.map((one) => [one.pane, one])), cleared: new Set(), pulls, desk: { device_id: "local", path: "hide:desk/thread/62", displays: tabs } });
  const chips = <><MissionChipOf mission={mission} listed={false} lines={1} onOpen={noop} /><AgentPrMark agent={null} pulls={pulls} side="bottom" onOpen={noop} /></>;
  const head = (open: boolean, asks: boolean) => (
    <ThreadHead thread={62} title="이슈 레이징 여기다 좀 할 예정" row={null} panel={<ThreadPanelToggle open={open} count={model.count} asks={asks} unseen chord="⌘E" onToggle={noop} />} more={<ThreadMoreMenu row={null} folders={[{ id: "w1", label: "hide", path: "/repo" }]} chord="⇧⌘E" picking={false} onPicking={noop} onFiles={noop} onPick={noop} onMenu={noop} />} chips={open ? chips : null} workspace={{ lines: [], onOpen: noop, onSession: noop }} onBack={noop} />
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-lg overflow-y-auto p-xl" data-desk-scene-thread-left="true">
      <div className="flex w-(--size-settings-sheet-w) max-w-full flex-col gap-sm">{head(false, true)}{head(true, false)}</div>
      {/* The list column's head, its `파일` (mission-152) and its fold (operator, 2026-12-19): no project (dimmed), one, several with the pick open, and the tree's head. */}
      <div className="flex w-(--size-settings-sheet-w) max-w-full gap-sm" data-desk-scene-list-heads="true">
        {LIST_HEAD_FOLDERS.map((folders, at) => (
          <div key={at} className="w-(--size-list-min) shrink-0 border border-border bg-sidebar">
            <ListHead name="이 스레드" label="이 스레드" files={<ThreadFilesButton folders={folders} shown={null} chord="⇧⌘E" picking={folders.length > 1} onPicking={noop} onPress={() => false} onPick={noop} />} fold={<ListFoldButton folded={false} onClick={noop} />} />
          </div>
        ))}
        <div className="w-(--size-list-min) shrink-0 border border-border bg-sidebar">
          <ListHead mark={<FolderOpenIcon aria-hidden="true" className="size-(--size-icon) text-muted-foreground" />} name="hide" label="hide · /repo" files={<ThreadFilesButton folders={LIST_HEAD_FOLDERS[1]!} shown="w1" chord="⇧⌘E" picking={false} onPicking={noop} onPress={() => false} onPick={noop} />} fold={<ListFoldButton folded={false} onClick={noop} />} />
        </div>
      </div>
      <div className="flex h-(--size-desk-shelf-list) min-h-0 gap-0 border border-border">
        <DeskListColumn tool="list" lane={{ view_width: null, session_width: null }} rail={null} onChange={noop}><ThreadList model={model} views={threadViews(model, LIST_ACTIONS)} picked={{ session: null, views: false, line: pickKey.mission(mission.id) }} actions={LIST_ACTIONS} /></DeskListColumn>
        <ThreadViews outputs={outputs} more={false} origin={() => ({ who: "멈춘 탭", at: Date.now() - 180_000 })} onOpen={noop} />
      </div>
      {/* Folded to its rail (operator decision 2026-12-10, thread80 mockup ③): the unfold in the head's place, the folder under it, then the marks alone, the turn's dot among them. */}
      <div className="flex h-(--size-desk-shelf-list) min-h-0 gap-0 border border-border" data-desk-scene-thread-rail="true">
        <DeskListColumn tool="list" lane={{ view_width: null, session_width: null, list_folded: true }} rail={<><ListHead compact name="이 스레드" label="이 스레드" files={<ThreadFilesButton folders={LIST_HEAD_FOLDERS[1]!} shown={null} chord="⇧⌘E" picking={false} onPicking={noop} onPress={() => false} onPick={noop} />} fold={<ListFoldButton folded onClick={noop} />} /><ThreadListRail model={model} views={threadViews(model, LIST_ACTIONS)} picked={{ session: "w1:b", views: false, line: null }} actions={LIST_ACTIONS} onUnfold={noop} /></>} onChange={noop}>{null}</DeskListColumn>
        <ThreadViews outputs={outputs} more={false} origin={() => ({ who: "멈춘 탭", at: Date.now() - 180_000 })} onOpen={noop} />
      </div>
    </div>
  );
}

/** Every tile a file or page shows (feedback 2 frame M [1], 라), each from the preview it would make. */
function TileStates() {
  const shot = sampleShot();
  const file = (label: string): TileFile => ({ id: label, label, path: `/repo/${label}`, url: null, device: null, root: "/repo" });
  const picture = (pages: number | null, seconds: number | null): Preview => ({ state: "picture", picture: shot, pages, seconds });
  const made: [TileFile, Preview][] = [
    [file("settings-devices.png"), picture(null, null)],
    [file("rc9-검증-보고서.pdf"), picture(12, null)],
    [{ ...file("withhide.dev/download"), path: null, url: "https://withhide.dev/download" }, picture(null, null)],
    [file("release-notes.md"), { state: "text", title: "1.3.0 릴리스 노트", lines: ["기기 연결이 끊긴 뒤 다시 붙을 때 로그인이 풀리던 문제를 고쳤어요.", "Windows 설치 중 멈추던 단계를 다시 시도해요.", "Desk에 파일을 어디에나 놓을 수 있어요."] }],
    [file("pairing-demo.mp4"), picture(null, 42)],
  ];
  const missing: [TileFile, Preview][] = [
    [file("mini-login.log"), { state: "reading" }],
    [file("rc9-검증-보고서.pdf"), { state: "failed" }],
    [file("full-run.mov"), { state: "too_large", bytes: 1_288_490_189 }],
    [{ ...file("settings-devices.png"), device: "deepbox" }, { state: "offline" }],
    [file("build.ts"), { state: "none" }],
  ];
  const row = (tiles: [TileFile, Preview][], key: string) => (
    <ul className="flex flex-wrap gap-sm" data-desk-scene-tiles={key}>
      {tiles.map(([one, preview], index) => <li key={index}><PreviewTileView file={one} preview={preview} onRetry={noop} onOpen={noop} unseen={index === 1 && key === "made"} /></li>)}
    </ul>
  );
  return (
    <div className="flex flex-col gap-lg p-lg">
      <h3 className="text-caption text-muted-foreground">종류별</h3>
      {row(made, "made")}
      <h3 className="text-caption text-muted-foreground">미리보기를 못 만들 때</h3>
      {row(missing, "missing")}
      <h3 className="text-caption text-muted-foreground">선반 펼친 목록 (3칸)</h3>
      <ul className="grid w-(--size-pr-popover) grid-cols-3 gap-sm" data-desk-scene-tiles="shelf">
        {[...made.slice(0, 4), missing[0]!].map(([one, preview], index) => <li key={index} className="min-w-0"><PreviewTileView file={one} preview={preview} onRetry={noop} onOpen={noop} fill /></li>)}
      </ul>
    </div>
  );
}

/** A Desk answer naming files (feedback 2 frame M [2], 가): a project's file as a chip, an outside one with ↗, a missing path and code as words. */
function FileChipStates() {
  const text = "검증은 다 통과했어요. 보고서는 agents/runs/rc9/rc9-검증-보고서.pdf, 바뀐 점은 release-notes.md 에 정리했고, 문제였던 화면은 `settings-devices.png` 예요. 내려받은 ~/Downloads/crash.log 는 이번 일과 관계없어요. 옛 메모 agents/runs/old/notes.md 는 지웠어요.\n```sh\nopen agents/runs/rc9/rc9-검증-보고서.pdf\n```";
  const project = (written: string, path: string) => ({ token: written, at: [text.indexOf(written)], node: <TooltipProvider><FilePathChip file={{ kind: "project", path, device: "local", root: "/repo" }} onOpen={noop} /></TooltipProvider> });
  const chips = [
    project("agents/runs/rc9/rc9-검증-보고서.pdf", "/repo/agents/runs/rc9/rc9-검증-보고서.pdf"),
    project("release-notes.md", "/repo/release-notes.md"),
    project("`settings-devices.png`", "/repo/settings-devices.png"),
    { token: "~/Downloads/crash.log", at: [text.indexOf("~/Downloads/crash.log")], node: <TooltipProvider><FilePathChip file={{ kind: "outside", path: "/Users/me/Downloads/crash.log", folder: false }} onOpen={noop} /></TooltipProvider> },
  ];
  return (
    <div className="flex max-w-(--size-editor-measure) flex-col gap-lg p-lg">
      <MarkdownText text={text} size="chat" chips={chips} />
    </div>
  );
}

