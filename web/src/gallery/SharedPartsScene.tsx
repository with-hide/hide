// The parts the sidebar, the session record and Desk share (PRD
// session-docs-and-assistant D-72), each in the states it draws, over invented
// values: the task row, a plan's steps, the letter marks, the PR mark, the
// mission chip and the @ chip. The sidebar row and the record draw the same
// parts in the projects-sidebar and session-record scenes. Nothing leaves it.
import { pullLabel } from "../codeHost";
import { HouseIcon } from "lucide-react";
import { useLayoutEffect, useMemo, type ReactNode } from "react";
import { AgentMark, ProfileBadge } from "../AgentMark";
import { DeviceChip } from "../components/device-chip";
import { LetterTag, PaneLetterButton, RowLetterMark } from "../components/letter-mark";
import { LookChip } from "../components/linked-view";
import { MentionChip } from "../components/mention-chip";
import { MissionChip } from "../components/mission-chip";
import { MissionNodeMark } from "../components/mission-node-mark";
import { PlanChecklist } from "../components/plan-checklist";
import { PrMark } from "../components/pr-mark";
import { MilestoneMark, RowPlace, SessionRow, SessionRowBody } from "../components/session-row";
import { LookButton, StatusMark } from "../components/status-mark";
import { AutomationMark } from "../components/automation-mark";
import { HumanTurnDone, HumanTurnLine } from "../components/human-turn";
import { RowButton } from "../components/ui/row-button";
import { UpdateReadyCardBody } from "../components/update-ready";
import { TooltipProvider } from "../components/ui/tooltip";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import type { Mission, PrState, SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { missionFixture } from "./MissionScene";
import { planFixture } from "./PlanScene";
import { threadLines, type AcpSessionUpdate } from "../desk";
import { runCounts } from "../components/conversation/rows";
import { RunList, RunTrail } from "../components/conversation/run-list";
import { LiveToolLine } from "../components/conversation/tool-lines";
import { WorkingLine } from "../components/desk/working-line";
import { DeskChat } from "../components/desk/desk-chat";
import type { DeskItem, DeskTurnLine } from "../desk";

const AT = new Date(2026, 9, 22, 15, 30).getTime();
const MISSION_STATES = ["running", "decision", "stall", "delay", "done", "cancelled"] as const;
const PR_STATES: PrState[] = ["pending", "failed", "mergeable", "draft", "merged", "closed"];

/** One mission per chip state, each conducted by its own session, so one store draws them all. */
function missions(): Mission[] {
  return MISSION_STATES.map((state) => {
    const { mission } = missionFixture(state, AT);
    return { ...mission, id: `mission-${state}`, conductor: { ...mission.conductor, pane_id: `conductor-${state}`, session: { ...mission.conductor.session!, session_id: `conductor-${state}` } } };
  });
}

const conductor = (state: (typeof MISSION_STATES)[number]) => ({ session: { device_id: "local", session_id: `conductor-${state}` } });
/** A person's turn on this machine (PRD ask-human). */
const HUMAN_TURN = { id: "gallery.1", kind: "auth", place: "https://github.com/login/device?user_code=TEST-1234" } as const;
/** The gallery's Copy takes the place without touching the clipboard, so a press shows the check. */
const galleryCopy = async () => true;
const time = (text: string) => <span className="font-mono text-caption text-muted-foreground">{text}</span>;
const marks = (mark: Parameters<typeof StatusMark>[0]["mark"], kind = "claude") => <><StatusMark mark={mark} /><AgentMark kind={kind} /></>;

function Part({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-xs border-b border-border pb-md" data-shared-part={name}>
      <h2 className="text-caption font-semibold text-subtle-foreground">{name}</h2>
      {children}
    </section>
  );
}

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-shared-part-state={name}>
      <span className="text-micro text-muted-foreground">{name}</span>
      <div className="min-w-0">{children}</div>
    </div>
  );
}

const noop = () => undefined;
const workCall = (id: string, command: string, status: "completed" | "failed" | "in_progress" = "completed", printed?: string): AcpSessionUpdate[] => [
  { sessionUpdate: "tool_call", toolCallId: id, title: command, kind: "execute", status: "pending", rawInput: { command } },
  { sessionUpdate: "tool_call_update", toolCallId: id, status, ...(printed ? { content: [{ type: "content", content: { type: "text", text: printed } }] } : {}) },
];
const WORK_LINES = threadLines([
  { sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "계정마다 탭 수를 세 보면 된다" } },
  { sessionUpdate: "tool_call", toolCallId: "r", title: "Read desk-attachments/aside-앱-전체.png", kind: "read", status: "completed", locations: [{ path: "desk-attachments/aside-앱-전체.png" }] },
  ...workCall("c1", "which aside; aside repl --help"),
  ...workCall("c2", 'for a in u0 u1 u2; do\n  echo "== $a"\n  aside tabs --account $a | wc -l\ndone', "completed", "== u0\n73\n== u1\n0\n== u2\n0"),
  { sessionUpdate: "tool_call", toolCallId: "e", title: "Write notes.md", kind: "edit", status: "completed", locations: [{ path: "notes.md" }], content: [{ type: "diff", path: "notes.md", oldText: "탭 수\n모름", newText: "탭 수\n73개" }] },
]);
const WORK_RUN = { key: "work", lines: WORK_LINES, counts: runCounts(WORK_LINES), mark: "command" as const };
const WORK_FAILED = threadLines(workCall("f", "git branch --show-current", "failed", "fatal: not a git repository (or any of the parent directories): .git"));
const WORK_RUNNING = threadLines(workCall("live", 'for a in u0 u1 u2; do echo "== $a"; aside tabs --account $a | wc -l; done', "in_progress")).find((line) => line.kind === "tool") ?? null;

// One bot reply as the room draws it (Doop frame dqk_SRhC8M): its calls, an ask it got answered, and words that title
// the calls after them; finished with its answer, and the same turn still at work on its last command.
const trailCall = (id: string, command: string, status: "completed" | "in_progress" = "completed"): DeskTurnLine => ({ kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: id, title: command, kind: "execute", status, rawInput: { command } } });
const trailSaid = (text: string): DeskTurnLine => ({ kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text } } });
const TRAIL_LINES = (last: "completed" | "in_progress"): DeskTurnLine[] => [
  trailCall("a1", "which aside"), trailCall("a2", "aside tabs --account u0"), trailCall("a3", "aside repl --help"),
  { kind: "item", at: 0, id: 71 },
  trailCall("b1", "aside repl --account u0 'goto(\"inflearn.com/instructor\")'"), trailCall("b2", "aside repl --account u0 'snapshot(page)'"),
  trailSaid("인프런 강사 페이지에서 하네스 강의의 수강생 관리 페이지를 찾습니다."),
  trailCall("c1", "aside repl --account u0 'click(\"수강생 관리\")'"), trailCall("c2", "aside repl --account u0 'snapshot(page)'"),
  trailSaid("Page state doesn't persist between calls. 한 번에 이어서 실행할게요."),
  trailCall("d1", "aside repl --account u0 --title \"하네스 수강생\" 'await page.table()'", last),
];
const TRAIL_ASKED: DeskItem = { kind: "answered", id: 71, agent_id: null, pane_id: "w1:p2", name: "호봇", sent: "화면 잠깐 써도 될까요? Aside의 'table'을 직접 스크롤해서 읽을게요", at_ms: 0 };
const TRAIL_REPLY: DeskItem = { kind: "reply", id: 72, agent: "claude", text: "하네스 강의 수강생 **52명**을 정리했어요. 이름·수강 시작일·진도율로 표를 만들어 하네스-수강생.xlsx에 저장했습니다.", at_ms: 0, state: "done", thought_ms: 41_000, mentions: [], missions: [], lines: TRAIL_LINES("completed") };
const TRAIL_ACTIONS = { onOpen: noop, onAnswer: noop, onCancel: noop, onRequeue: noop, onRetry: noop, onMission: noop, onApproval: noop, onAsk: async () => true, onNoticeAction: noop, onCopy: async () => true, onMention: noop, onHanded: noop };

export function SharedPartsScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const plan = useMemo(() => planFixture("running", AT), []);
  const finished = useMemo(() => planFixture("finished", AT), []);
  useLayoutEffect(() => {
    useShellStore.setState({ rest: { missions: { items: missions() } } as unknown as SnapshotRest, agents: [], connection: "live" });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", params.get("scale") ?? "1");
  }, [theme, params]);
  const width = Number(params.get("width") ?? 560);
  const open = () => undefined;
  return (
    <TooltipProvider>
      <div style={{ width }} className="flex min-h-full min-w-0 flex-col gap-md bg-background p-lg text-body text-foreground" data-gallery-scene="shared-parts">
        <Part name="Sidebar row · SessionRowBody, three lines">
          {/* mission-132 ②: title and time; the question in 내 차례 or the result in 읽을 것, else nothing; the project (a bot thread's bot) and chips. */}
          <ul className="flex min-w-0 flex-col bg-sidebar p-xs">
            <li className="flex rounded-sm pr-xs pl-xs" data-shared-part-state="내 차례"><SessionRowBody mark={marks("turn")} head={<><span className="min-w-0 flex-1 truncate text-foreground">봇 스레드 정리·hook 적용 미션</span>{time("44분")}</>} detail={<span className="min-w-0 truncate text-warning">릴리스 페이지를 확인하고 릴리스를 시작하세요</span>} foot={<><RowPlace>hide</RowPlace><DeviceChip label="mini" className="max-w-2/5" /></>} /></li>
            <li className="flex rounded-sm pr-xs pl-xs" data-shared-part-state="읽을 것"><SessionRowBody mark={marks("done")} head={<><span className="min-w-0 flex-1 truncate text-foreground">release 노트 초안</span>{time("1시간")}</>} detail={<span className="min-w-0 truncate text-foreground">끝남 · PR #41 올림</span>} foot={<RowPlace>hide</RowPlace>} /></li>
            <li className="flex rounded-sm pr-xs pl-xs" data-shared-part-state="작업 중"><SessionRowBody mark={marks("going")} head={<><span className="min-w-0 flex-1 truncate text-subtle-foreground">mention 버튼 정리</span>{time("12분")}</>} foot={<RowPlace>hide</RowPlace>} /></li>
            <li className="flex rounded-sm pr-xs pl-lg" data-shared-part-state="트리 안"><SessionRowBody mark={marks("quiet")} head={<><span className="min-w-0 flex-1 truncate text-subtle-foreground">갤러리 캡처 비교</span>{time("3시간")}</>} /></li>
            <li className="flex rounded-sm pr-xs pl-xs" data-shared-part-state="봇 스레드"><SessionRowBody mark={<StatusMark mark="turn" />} head={<><span className="min-w-0 flex-1 truncate text-foreground">먼저 볼 이슈</span>{time("16시간")}</>} detail={<span className="min-w-0 truncate text-warning">CI 플레이크 이슈를 비공개 저장소로 옮길지 결정</span>} foot={<RowPlace>Hide</RowPlace>} /></li>
          </ul>
        </Part>
        <Part name="Task row · SessionRow">
          <div className="flex min-w-0 flex-col gap-xs">
            <State name="Working"><ol><SessionRow mark={marks("going")} title="mention 버튼 정리" chips={<PrMark state="pending" label={pullLabel({ number: 1903 })} />} right={time("12m")} line={{ text: "desk/mention-button · 테스트 돌리는 중 · 6/14" }} /></ol></State>
            <State name="Question"><ol><SessionRow mark={marks("turn")} title="갤러리 캡처 비교" right={time("3m")} line={{ text: "질문 · 다크 모드도 찍을까요? 라이트와 같은 크기로 찍어 둘지도 알려 주세요", className: "text-warning", wrap: true }} /></ol></State>
            <State name="Conductor"><ol><SessionRow mark={marks("going")} title="Desk 1차" chips={<MissionChip agent={conductor("running")} onOpen={open} />} right={time("22m")} line={{ text: "herdr-ide · Conductor · 1b 작업 중" }} /></ol></State>
            <State name="Done, pressable"><ol><SessionRow mark={marks("done", "codex")} title="release 노트 초안" titleClassName="text-subtle-foreground" chips={<PrMark state="merged" label={pullLabel({ number: 41 })} />} right={time("1h")} reveal={<span className="text-caption text-subtle-foreground">기록 보기</span>} line={{ text: "herdr-ide · 결과물 1" }} onPress={open} pressLabel="release 노트 초안" /></ol></State>
            <State name="Long title"><ol><SessionRow mark={marks("waiting")} title="세션 기록과 사이드바가 같은 부품을 쓰도록 공용 부품을 꺼내고 갤러리에 올리기" right={time("2h")} line={{ text: "desk/shared-parts · PR CI 기다리는 중" }} /></ol></State>
            <State name="Milestone"><ol><SessionRow mark={<MilestoneMark className="text-pr-merged" />} title="PR 1905 머지됨" right={time("15:02")} /></ol></State>
          </div>
        </Part>
        <Part name="Task row · record size">
          <State name="Live">
            <RowButton className="items-start gap-sm px-0 py-sm">
              <SessionRowBody size="record" mark={<StatusMark mark="going" className="shrink-0" />} head={<span className="block truncate text-caption font-medium">기록 화면 구현</span>}>
                <span className="mt-xs flex min-w-0 flex-wrap items-center gap-x-xs gap-y-xxs text-micro text-muted-foreground"><AgentMark kind="claude" />Claude Code · <span>작업 중</span><span>· PR 2</span></span>
              </SessionRowBody>
            </RowButton>
          </State>
        </Part>
        <Part name="Status marks · StatusMark, MissionNodeMark">
          <State name="An agent's: turn, read turn, working, waiting, done, unread, quiet, asleep, unknown"><span className="flex flex-wrap items-center gap-md text-caption">{([["turn", false], ["turn", true], ["going", false], ["waiting", false], ["done", false], ["unread", false], ["quiet", false], ["asleep", false], ["unknown", false]] as const).map(([mark, read]) => <span key={`${mark}${read ? "-read" : ""}`} className="flex items-center gap-xs"><StatusMark mark={mark} read={read} /><span className="text-muted-foreground">{read ? `${mark} · read` : mark}</span></span>)}</span></State>
          <State name="A mission node's, on its panel's head and the phone's step list (a map card has none): waiting, working, resting, stopped, done, failed, outside, cancelled, dropped"><span className="flex flex-wrap items-center gap-md text-caption">{([["waiting", null, false], ["working", "working", false], ["working", "waiting", false], ["working", "stopped", false], ["done", null, false], ["done", null, true], ["external", null, false], ["cancelled", null, false], ["dropped", null, false]] as const).map(([look, pace, failed]) => { const word = failed ? "failed" : pace && pace !== "working" ? `working · ${pace}` : look; return <span key={word} className="flex items-center gap-xs"><MissionNodeMark look={look} pace={pace} failed={failed} label={word} hint={false} /><span className="text-muted-foreground">{word}</span></span>; })}</span></State>
        </Part>
        <Part name="Profile badge · AgentMark profile, ProfileBadge">
          <State name="Default and profile tabs"><span className="flex items-center gap-md text-caption"><span className="flex items-center gap-xs"><StatusMark mark="going" /><AgentMark kind="claude" /><span>Claude</span></span><span className="flex items-center gap-xs"><StatusMark mark="going" /><AgentMark kind="claude" profile="work" /><span>Claude</span></span><span className="flex items-center gap-xs"><StatusMark mark="done" /><AgentMark kind="codex" profile="personal" /><span>Fix login redirect</span></span></span></State>
          <State name="Logos hidden"><ol><SessionRow mark={<><StatusMark mark="going" /><ProfileBadge profile="work" standalone /></>} title="Fix login redirect" right={time("2m")} /></ol></State>
          <State name="Hide AI keeps its owl"><span className="flex items-center gap-xs text-caption"><AgentMark kind="claude" hideAi="card" profile="work" /><span>Hide AI · Claude · work</span></span></State>
          <State name="A 전체 bot's agent wears its owl"><span className="flex items-center gap-md text-caption"><span className="flex items-center gap-xs" title="hermes-ctong(봇)이 띄움"><AgentMark kind="claude" bot="hermes-ctong" /><span>블로그 초안 정리</span></span><span className="flex items-center gap-xs" title="orca(봇)이 띄움"><AgentMark kind="codex" bot="orca" /><span>릴리스 노트</span></span></span></State>
          <State name="Needs You row a bot started"><ol><SessionRow mark={<><StatusMark mark="turn" human /><AgentMark kind="claude" bot="hermes-ctong" /></>} title="배포 스크립트 정리" right={time("4m")} /></ol></State>
          <State name="Korean name"><span className="flex items-center gap-xs text-caption"><AgentMark kind="claude" profile="회사" /><span>블로그 초안 개요</span></span></State>
        </Part>
        <Part name="An automation run · AgentMark automation, AutomationMark, LookChip">
          <State name="The turn beside the repeat arrow on the logo, read, a View to look at; a once automation's clock; logos hidden"><span className="flex items-center gap-md"><span className="flex items-center gap-xs"><StatusMark mark="turn" /><AgentMark kind="claude" automation="repeat" /></span><span className="flex items-center gap-xs"><StatusMark mark="turn" read /><AgentMark kind="claude" automation="repeat" /></span><span className="flex items-center gap-xs"><StatusMark mark="look" /><AgentMark kind="claude" automation="repeat" /></span><span className="flex items-center gap-xs"><StatusMark mark="turn" /><AgentMark kind="claude" automation="once" /></span><span className="flex items-center gap-xs"><StatusMark mark="turn" /><AutomationMark kind="repeat" /></span><span className="flex items-center gap-xs"><StatusMark mark="turn" /><AutomationMark kind="once" /></span></span></State>
          <State name="Needs You row"><ol><SessionRow mark={<><StatusMark mark="turn" /><AgentMark kind="claude" automation="repeat" /></>} title="Hide 사용 지표·주요 이슈 HTML 보고서" right={time("2s")} /></ol><div className="flex flex-col gap-xxs pl-(--size-agent-mark) text-micro"><span className="text-muted-foreground">↻ 자동화: Hide 지표 + 이슈 모니터링 <span className="text-warning">결정 필요: 주요 이슈 4건 방향 정하기</span></span><span className="flex min-w-0"><LookChip look={{ group: "needs_you", count: 2, view_id: "d1", label: "hide-daily-2026-11-21.html", workspace_id: null, checkout_id: null }} onOpen={open} /></span></div></State>
        </Part>
        <Part name="A View to look at · LookChip">
          <State name="View-only row: the agent's line, the chip under it"><ol><SessionRow mark={<><StatusMark mark="look" /><AgentMark kind="claude" automation="repeat" /></>} title="Hide 사용 지표·주요 이슈 HTML 보고서" right={time("3s")} /></ol><div className="flex flex-col gap-xxs pl-(--size-agent-mark) text-micro"><span className="text-muted-foreground"><span className="text-success">끝남</span> · 오늘 지표와 이슈 4건 정리</span><span className="flex min-w-0"><LookChip look={{ group: "done", count: 1, view_id: "d2", label: "hide-daily-2026-11-22.html", workspace_id: null, checkout_id: null }} onOpen={open} /></span></div></State>
        </Part>
        <Part name="To look at · LookButton">
          <State name="Pane header"><span className="flex min-w-0 items-center gap-sm text-caption"><LookButton label="볼 것 · boundary-final.html" onLook={open} /><AgentMark kind="claude" /><span className="truncate">미션 상태 단순화 경계 목업</span></span></State>
        </Part>
        <Part name="A person's turn · StatusMark human, HumanTurnLine, HumanTurnCopy, HumanTurnDone">
          <State name="Marks: a person's turn, read, a plain turn: one shape, the words tell them apart"><span className="flex items-center gap-sm"><StatusMark mark="turn" human label="사람 차례 · 인증 · github.com/login" /><StatusMark mark="turn" human read /><StatusMark mark="turn" /></span></State>
          <State name="Needs You row"><ol><SessionRow mark={<><StatusMark mark="turn" human /><AgentMark kind="claude" /></>} title="배포 스크립트 정리" right={time("4m")} /></ol><div className="flex flex-col gap-xxs pl-(--size-agent-mark)"><HumanTurnLine turn={HUMAN_TURN} copy={galleryCopy} /><HumanTurnDone turn={HUMAN_TURN} actions={{ finishHumanTurn: open, openStoreAsk: open }} /></div></State>
          <State name="Long place, permission"><div className="flex flex-col gap-xxs"><HumanTurnLine turn={{ ...HUMAN_TURN, id: "long", kind: "permission", place: "System Settings > Privacy & Security > Screen & System Audio Recording > Terminal" }} copy={galleryCopy} /><HumanTurnDone turn={{ ...HUMAN_TURN, id: "long" }} actions={{ finishHumanTurn: open, openStoreAsk: open }} /></div></State>
          <State name="Device not connected"><HumanTurnDone turn={{ ...HUMAN_TURN, id: "away", device_id: "mini" }} actions={{ finishHumanTurn: open, openStoreAsk: open }} /></State>
        </Part>
        <Part name="Ready update · UpdateReadyCardBody">
          <State name="Card beside the ↑ button"><div className="w-(--size-usage-popover) rounded-lg border border-border bg-popover p-md text-popover-foreground"><UpdateReadyCardBody version="9.9.9" onRestart={open} onLater={open} onReleaseNotes={open} /></div></State>
          <State name="Required update: no close or Later, the work keeps running"><div className="w-(--size-usage-popover) rounded-lg border border-border bg-popover p-md text-popover-foreground"><UpdateReadyCardBody version="9.9.9" required onRestart={open} onLater={open} onReleaseNotes={open} /></div></State>
        </Part>
        <Part name="Plan steps · PlanChecklist">
          <State name="Running"><div className="text-caption"><PlanChecklist plan={plan} /></div></State>
          <State name="Finished, folded"><div className="w-(--size-pr-popover) rounded-md border border-border bg-popover px-xs py-sm text-caption"><PlanChecklist plan={finished} popover /></div></State>
        </Part>
        <Part name="Letter · letter-mark">
          <State name="From a session"><span className="flex min-w-0 items-baseline gap-xs text-muted-foreground"><LetterTag who="기록 화면 조사" label="Letter from 기록 화면 조사" direction="received" /><span className="truncate">조사 결과를 정리해 보냈어요</span></span></State>
          <State name="To a mention"><span className="flex min-w-0 items-baseline gap-xs text-muted-foreground"><LetterTag who={<MentionChip kind="session" name="1a-desk-room" />} label="Letter to 1a-desk-room" direction="sent" /><span className="truncate">리뷰 지적 2개 반영해서 다시 올려줘</span></span></State>
          <State name="Sidebar row"><span className="flex items-center gap-xs text-caption text-muted-foreground"><RowLetterMark />{time("4m")}</span></State>
          <State name="Pane header"><span className="flex items-center gap-xs"><PaneLetterButton paneId="w1:p1" letters={1} onDeliver={open} /><PaneLetterButton paneId="w1:p2" letters={3} onDeliver={open} /></span></State>
          <State name="Pane header, Hide's notices"><span className="flex items-center gap-xs"><PaneLetterButton paneId="w1:p4" letters={0} notices={1} onDeliver={open} /><PaneLetterButton paneId="w1:p5" letters={2} notices={1} onDeliver={open} /></span></State>
          <State name="Pane header, input unreadable"><span className="flex items-center gap-xs"><PaneLetterButton paneId="w1:p3" letters={2} unreadable onDeliver={open} /></span></State>
        </Part>
        <Part name="PR mark · PrMark">
          <State name="States"><span className="flex flex-wrap items-center gap-sm">{PR_STATES.map((state, index) => <PrMark key={state} state={state} label={`#${1900 + index}`} />)}</span></State>
          <State name="Compact, stale"><span className="flex flex-wrap items-center gap-sm">{PR_STATES.map((state) => <PrMark key={state} state={state} compact />)}<PrMark state="pending" label={pullLabel({ number: 1903 })} stale /></span></State>
        </Part>
        <Part name="Mission chip · MissionChip">
          <State name="States"><span className="flex flex-wrap items-center gap-sm">{MISSION_STATES.map((state) => <MissionChip key={state} agent={conductor(state)} onOpen={open} />)}</span></State>
        </Part>
        <Part name="@ chip · MentionChip">
          <State name="Session, project"><span className="flex flex-wrap items-baseline gap-xs"><MentionChip kind="session" name="record-now" /><MentionChip kind="project" name="creator" /></span></State>
          <State name="Project with ⌂ (D-85)"><MentionChip kind="project" name="creator" lead={<HouseIcon aria-hidden="true" className="size-(--size-icon-sm)" />} /></State>
          <State name="In a sentence"><p className="min-w-0"><MentionChip kind="session" name="record-now" onPress={open} label="record-now 스레드 열기" /> 갤러리 숫자 줄인 거 다크에서도 확인해줘</p></State>
          <State name="Long, narrow"><div className="w-(--size-tab-title-min) min-w-0"><MentionChip kind="project" name="herdr-ide-desk-shared-parts" /></div></State>
        </Part>
        <Part name="Work trail · WorkingLine, LiveToolLine, RunTrail, RunList (Doop frame fXcC-a1HGH, candidate A)">
          <State name="Working: the ring, the word and the time at the right, the command inset under it">
            <div className="flex min-w-0 flex-col gap-xs"><WorkingLine phase="other" since={Date.now() - 42_000} />{WORK_RUNNING ? <LiveToolLine line={WORK_RUNNING} /> : null}</div>
          </State>
          <State name="Finished: one quiet line over the answer"><RunTrail run={WORK_RUN} open={false} onToggle={noop} thoughtMs={18_000} /></State>
          <State name="Opened: one bordered list"><RunTrail run={WORK_RUN} open onToggle={noop} thoughtMs={18_000} /></State>
          <State name="A pressed command, open under itself"><RunList lines={WORK_RUN.lines} thoughtMs={18_000} onCopy={noop} initial={3} /></State>
          <State name="A pressed change"><RunList lines={WORK_RUN.lines} onCopy={noop} initial={4} /></State>
          <State name="A failed call opened"><RunList lines={WORK_FAILED} onCopy={noop} initial={0} /></State>
          <State name="Phone size: rows a finger's height"><RunList lines={WORK_RUN.lines} thoughtMs={18_000} size="phone" initial={3} /></State>
        </Part>
        <Part name="Work trail on one rail · a bot's reply (Doop frame dqk_SRhC8M, ② working and ③ finished)">
          <State name="② Working, one step: no rail, its line alone, the working line under it">
            <DeskChat items={[]} jobs={{}} agents={[]} live={{ text: "", lines: [trailCall("o1", "which aside"), trailCall("o2", "aside tabs --account u0 | wc -l", "in_progress")], cut: 0, mentions: [], missions: [] }} working={{ phase: "other", since: Date.now() - 4_000 }} {...TRAIL_ACTIONS} />
          </State>
          <State name="② Working: words title the calls after them, the newest step blue, the working line under the rail">
            <DeskChat items={[TRAIL_ASKED]} jobs={{}} agents={[]} live={{ text: "", lines: TRAIL_LINES("in_progress"), cut: 0, mentions: [], missions: [] }} working={{ phase: "other", since: Date.now() - 12_000 }} {...TRAIL_ACTIONS} />
          </State>
          <State name="③ Finished: one grey line over the answer"><div data-trail-state="folded"><DeskChat items={[TRAIL_ASKED, TRAIL_REPLY]} jobs={{}} agents={[]} {...TRAIL_ACTIONS} /></div></State>
          <State name="③ Finished, opened: the rail as it stood, all grey"><div data-trail-state="open"><DeskChat items={[TRAIL_ASKED, TRAIL_REPLY]} jobs={{}} agents={[]} {...TRAIL_ACTIONS} /></div></State>
        </Part>
      </div>
    </TooltipProvider>
  );
}
