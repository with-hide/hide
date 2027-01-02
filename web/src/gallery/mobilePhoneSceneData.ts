// Invented phone list for the gallery (PRD mobile-companion-ui B1-B9): the
// doop final board's F1 list and F2 device sheet, drawn from production parts.
// Names, places and counts are fixtures, never operator data.

import { ADD_HINTS_KEY } from "../mobile/addHint";
import { noticeItem } from "../noticeStandIn";
import { HOSTS_KEY } from "../mobile/hosts";
import type { LookContent } from "../mobile/lookContent";
import { messageUpdates, type AgentGroup, type AgentKey, type Conversation, type ConversationMessage, type GroupRow, type LookFile, type LookRow, type PhoneAgent, type PhoneDevice, type PhoneSleepingSession, type PhoneThreadUpdate, type PhoneUsage } from "../mobile/protocol";
import type { LimitCell, WindowKind } from "../generated/hided-ws";
import type { Presence } from "../mobile/presence";
import { noticeConversation, railConversation } from "./railConversationData";
import { keepSent } from "../deskComposer";
import { sentBox, type SentMessage } from "../mobile/sentWords";
import { freshCopy, type Detail, type LookCopy, type PhoneState } from "../mobile/store";
import { listOrder } from "../mobile/lookPages";
import { CHANGES } from "../mobile/demoData";
import { sampleQuote } from "../mobile/samplePdf";
import { patchLines } from "../editor/patch";

export const PHONE_ROOM = "a".repeat(43);
export const PHONE_MAC = "호연의 MacBook Pro";

const MINUTE = 60_000;

function agent(pane: string, title: string, ago: number, over: Partial<PhoneAgent> = {}): PhoneAgent {
  return {
    device_id: "local", pane_id: pane, root_pane_id: pane, group: "working", mark: "going", wait: null, descendants_working: 0,
    agent_kind: "claude", title, place: null, device_label: null, changed_at_unix_ms: Date.now() - ago * MINUTE,
    line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false,
    // A row of 내 차례 waits since its ask, which a line with no agent row stands among the rows by (`groupLines`).
    ...(over.group === "needs_you" ? { request_since_unix_ms: Date.now() - ago * MINUTE } : {}),
    ...over,
  };
}

const mini = { device_id: "mini", device_label: "Mac mini" } as const;

/** Subagents an agent runs inside its own session, oldest first, as its hook names them: invented kinds and tasks, started `ago` minutes back. */
function subagents(...named: [kind: string | undefined, task: string, ago: number][]): Pick<PhoneAgent, "subagents" | "subagent_rows"> {
  return { subagents: named.length, subagent_rows: named.map(([kind, task, ago], at) => ({ id: `sub-${at}`, kind, task, started_unix_ms: Date.now() - ago * MINUTE })) };
}
const asking = (text: string): PhoneAgent["line"] => ({ text, mode: "request", tone: "warning" });
const row = (value: PhoneAgent): GroupRow => ({ kind: "agent", ...value });

function sleeping(index: number): PhoneSleepingSession {
  return {
    sleep_id: `sleep-gallery-${index}`, device_id: "local", agent_kind: "claude", title: `지난주 정리 ${index}`, group: "seen",
    phase: "sleeping", since_unix_ms: Date.now() - (400 + index) * MINUTE, wake_available: true, checking: false, attention: false,
  };
}

const FOLDED_TITLES = ["강의 영상 자막 점검", "주간 회고 정리", "카톡 수집기 로그 확인", "뉴스레터 초안", "테스트 서버 정리", "릴리스 체크리스트"];

/** The groups the board shows, with the 태스크 list's folds: 내 차례 3 and 작업 중 6 listed whole, 쉬는 중 24 folded (9 asleep among them). */
export function phoneGroups(): AgentGroup[] {
  const parent = agent("a1", "리뷰 코멘트 반영하기", 3, {
    group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, holds_notification: true, place: "herdr-ide · prd/review",
    line: asking("리뷰 코멘트 3건을 모두 반영할까요?"),
    descendants: { asking: 1, working: 1, done: 1 }, children_open: true,
    children: [
      agent("a1c1", "Windows 경로 테스트 고치기", 1, { group: "working", mark: "turn", status_code: "idle", demand: "question", emphasized: true, line: asking("main에서 새로 시작할까요?") }),
      agent("a1c2", "verify-web 돌리기", 6, { line: { text: "테스트 412 / 980 통과", mode: "quiet", tone: "subtle" } }),
      agent("a1c3", "리뷰 답글 문서 정리", 9, { group: "done", mark: "done", status_code: "idle", line: { text: "완료 · 바뀐 파일 2개", mode: "news", tone: "news" } }),
    ],
  });
  const holder = agent("w2", "홀더 메모리 측정", 4, {
    mark: "waiting", wait: "children", wait_count: 2, wait_subagents: 2, descendants_working: 2, descendants: { working: 2, asking: 0, done: 0 },
    line: { text: "", mode: "waiting", tone: "subtle" },
    children: [agent("w2c1", "RSS 기록 모으기", 4), agent("w2c2", "footprint 비교 표", 5)],
    // Waiting on its children and on two subagents of its own session (operator decision 2026-11-15).
    ...subagents(["Explore", "홀더 시작 코드 찾기", 6], ["general-purpose", "측정 로그 모으기", 3]),
  });
  const needsYou: GroupRow[] = [
    row(parent),
    // A person's turn, its place with Copy beside it and Done under it (PRD ask-human B19).
    row(agent("a2", "모닥불 입문반 강의 정산", 5, { ...mini, group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, holds_notification: true, line: asking("환불 2건도 포함할까요?"), human_turn: { id: "a2.1", kind: "auth", place: "https://github.com/login/device?user_code=TEST-1234", pane_id: "a2", title: "모닥불 입문반 강의 정산", device_id: "mini", since_unix_ms: null, own: true } })),
    row(agent("a3", "설치 가이드 다듬기", 11, { group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, holds_notification: true, place: "herdr-ide · main", line: asking("INSTALL.md의 순서를 바꿔도 될까요?") })),
  ];
  const working: GroupRow[] = [
    // Working with three subagents its session runs: Codex names each by the path it gave it, without a kind.
    row(agent("w1", "Slack 스레드 시행착오 점검", 2, { ...mini, place: "modakbul · main", agent_kind: "codex", ...subagents([undefined, "find thread replies", 2], [undefined, "check retry logs", 2], [undefined, "summarize failures", 1]) })),
    row(holder),
    // Resting while two subagents its session started still run (operator decision 2026-11-14).
    row(agent("w3", "Day2 강의자료 준비", 18, { place: "creator · master", mark: "waiting", wait: "subagents", wait_count: 2, line: { text: "", mode: "waiting", tone: "subtle" }, ...subagents(["Explore", "지난 강의 슬라이드 찾기", 9], ["Plan", "실습 순서 정리", 7]) })),
    row(agent("w4", "릴리스 노트 초안 검토", 22, { place: "herdr-ide · main" })),
    row(agent("w5", "사이트 배포 점검", 31, { place: "withhide · main" })),
  ];
  const seenRow = (pane: string, title: string, ago: number, over: Partial<PhoneAgent> = {}) =>
    row(agent(pane, title, ago, { group: "seen", mark: "quiet", status_code: "idle", ...over }));
  const seen: GroupRow[] = [
    seenRow("s1", "hide 배치 PR 처리와 보고서", 60, { ...mini, place: "herdr-ide · main" }),
    seenRow("s2", "리눅스 서버 카톡 수집기 이전", 120, { place: "atorni · main" }),
    seenRow("s3", "분기 결산 메모", 180, { place: "notes" }),
  ];
  const seenMore: GroupRow[] = [
    ...Array.from({ length: 12 }, (_, at) => seenRow(`s${at + 4}`, FOLDED_TITLES[at % FOLDED_TITLES.length]!, 240 + at * 20, { place: "notes" })),
    ...Array.from({ length: 9 }, (_, at): GroupRow => ({ kind: "sleeping", ...sleeping(at + 1) })),
  ];
  return [
    { group: "needs_you", count: 3, rows: needsYou },
    { group: "working", count: 6, rows: [...working, row(agent("w6", "벤치마크 결과 정리", 40, { place: "herdr-ide · perf" }))] },
    { group: "seen", count: 24, rows: [], more: [...seen, ...seenMore], more_asleep: 9 },
  ];
}

/** Each device's counts of top rows, counted from the list as the core counts them (B9), so the sheet cannot disagree with the rows. */
export function phoneDevices(groups: readonly AgentGroup[]): PhoneDevice[] {
  const tally = (group: string, device: string) =>
    groups
      .filter((candidate) => candidate.group === group)
      .flatMap((candidate) => [...candidate.rows, ...(candidate.more ?? [])])
      .filter((top) => top.kind === "agent" && top.device_id === device).length;
  return [
    { device_id: "local", label: null, local: true, connected: true, needs_you: tally("needs_you", "local"), working: tally("working", "local") },
    { device_id: "mini", label: "Mac mini", connected: true, needs_you: tally("needs_you", "mini"), working: tally("working", "mini"), link: "ssh" },
    { device_id: "old", label: "Linux 서버", connected: false, needs_you: 0, working: 0, link: "ssh" },
  ];
}

const HOUR = 60 * MINUTE;

/** An account's reading as a computer sends it: its windows by the percent used and the time left, read `ago` ago. */
function limitsRead(ago: number, windows: { kind: WindowKind; used: number; left: number; model?: string }[], freshness: "fresh" | "stale" = "fresh"): LimitCell {
  const now = Date.now();
  return { state: "reading", freshness, observed_at_ms: now - ago, value: { windows: windows.map(({ kind, used, left, model }) => ({
    kind, scope: model ? { kind: "model", label: model } : { kind: "all" }, outcome: { state: "open", used_percent: used, resets_at_s: Math.floor((now + left) / 1000) },
  })) } };
}

/** This computer's usage: three agents pinned on the desktop, one with a second account whose last read failed. */
export function phoneUsage(): PhoneUsage {
  return {
    preferences: { hidden: [], pinned: [{ agent: "claude", window: "five_hour" }, { agent: "codex", window: "weekly" }, { agent: "agy", window: "five_hour" }] },
    agents: [
      { agent: "claude", limits: limitsRead(2 * MINUTE, [{ kind: "five_hour", used: 38, left: 3 * HOUR }, { kind: "weekly", used: 52, left: 76 * HOUR }, { kind: "weekly", used: 64, left: 76 * HOUR, model: "Fable" }]),
        profiles: [{ label: "회사", limits: limitsRead(95 * MINUTE, [{ kind: "five_hour", used: 93, left: 40 * MINUTE }, { kind: "weekly", used: 71, left: 7.5 * 24 * HOUR }], "stale") }] },
      { agent: "codex", limits: limitsRead(MINUTE, [{ kind: "weekly", used: 81, left: 30 * HOUR }]) },
      { agent: "agy", limits: limitsRead(MINUTE, [{ kind: "five_hour", used: 12, left: 2 * HOUR }]) },
    ],
  };
}

/** Another computer's usage, whose one agent is nearly spent. */
const imacUsage = (): PhoneUsage => ({
  preferences: { hidden: [], pinned: [{ agent: "codex", window: "weekly" }] },
  agents: [{ agent: "codex", limits: limitsRead(4 * MINUTE, [{ kind: "weekly", used: 94, left: 50 * HOUR }]) }],
});

/** The other computers the gathered view's phone is paired with (PRD device-connect-iroh B55, B62), invented: one answers, an agent of it waiting for a sign-in, one is still connecting, one is out of reach and one speaks another phone protocol. */
export const GATHERED_COMPUTERS = [
  { room: "c".repeat(43), name: "회사 iMac" },
  { room: "d".repeat(43), name: "Windows PC" },
  { room: "e".repeat(43), name: "build-box" },
  { room: "f".repeat(43), name: "집 Mac" },
] as const;

/** The one paired Mac the hosted phone's picker lists, written before the sheet reads it; `gathered` adds the other computers. */
/** The machine the Mac opens that runs work of its own and that the phone keeps no pairing with (`phone-add-hint`, PRD device-connect-iroh B56). */
export const ADD_HINT_MACHINES = [{ machine: "gallery-mini", name: "맥미니" }];

export function seedPairedMac(gathered = false): void {
  const hosts = [{ room: PHONE_ROOM, name: PHONE_MAC }, ...(gathered ? GATHERED_COMPUTERS : [])];
  try {
    localStorage.setItem(HOSTS_KEY, JSON.stringify(hosts.map((host) => ({ ...host, noiseKey: "b".repeat(43), credential: "gallery", protocol: 2, lastSeen: null }))));
    // Each visit draws the add hint again (`phone-add-hint`), however the last one ended it.
    localStorage.removeItem(ADD_HINTS_KEY);
  } catch {
    // The picker then says storage is unavailable, which is the state it draws.
  }
}

/** What each other computer of the gathered view says, in place of a socket: Windows PC never answers, so it stays connecting; the iMac also has an automation waiting on a person and a cut list. */
export function gatheredWatch(host: { room: string }, changed: (presence: Presence) => void): () => void {
  const [imac, , box, home] = GATHERED_COMPUTERS;
  if (host.room === imac.room) {
    changed({ online: true, lastSeen: Date.now(), needs: 3, working: 2, finishTurn: async () => false, gathered: [
      { group: "needs_you", count: 2, rows: [row(agent("i1", "야간 미션 · 리뷰 기다림", 7, { device_id: "imac", group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, holds_notification: true, place: "bot · main", line: asking("리뷰어가 고친 점 두 가지를 반영할까요?") })), row(agent("i3", "스토어 심사 올리기", 9, { device_id: "imac", group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, holds_notification: true, project: "mobile", human_turn: { id: "i3.1", kind: "auth", place: "https://accounts.example.com/signin/continue?client=store-connect", pane_id: "i3", title: "스토어 심사 올리기", since_unix_ms: Date.now() - 9 * MINUTE, own: true } }))] },
      { group: "done", count: 1, rows: [row(agent("i2", "테스트 고치기", 12, { device_id: "imac", group: "done", mark: "done", status_code: "idle", emphasized: true, place: "shop-api · fix/tests", line: { text: "완료 · 바뀐 파일 4개", mode: "news", tone: "news" } }))] },
    ],
    // An automation of that computer stopped for a person, and its list left agents out to fit one relay message.
    frames: { missions: null, bots: null, automations: [
      { id: "morning-report", name: "아침 리포트", schedule: { kind: "daily", time: "08:00" }, next_run_at_unix_ms: null, unseen: 0, running: false, records: [], paused: { reason: "login_expired", at_unix_ms: Date.now() - 120 * MINUTE } },
    ] },
    notices: { omitted: 0, needs_you: 3, items: [
      noticeItem("automation_paused", { kind: "automation", device: "imac", id: "morning-report" }, "needs_you"),
    ] },
    // Its own Hide bot and one more, which the 에이전트 tab's bot section lists after this computer's (mission-131).
    bots: [
      { id: "hide", name: "Hide", default: true, look: null, unread: false, turn: false },
      { id: "research", name: "리서치", default: false, look: { animal: "otter", color: "teal" }, unread: false, turn: true },
    ],
    usage: imacUsage(),
    omitted: 3 });
  }
  if (host.room === box.room) changed({ online: false, lastSeen: Date.now() - 90 * MINUTE });
  if (host.room === home.room) changed({ online: false, lastSeen: null, protocolMismatch: 6 });
  return () => {};
}

/** The scenes of the 볼 것 tab and its viewers (PRD mobile-companion-ui B10-B19, B23, B26, B27), in the order the board draws them. */
export type PhoneLookScene = "phone-looks" | "phone-look-changes" | "phone-look-doc" | "phone-look-image" | "phone-look-shot" | "phone-look-shot-refreshing" | "phone-look-page" | "phone-look-other" | "phone-look-large" | "phone-look-html-large" | "phone-look-failed" | "phone-look-closed" | "phone-look-refused" | "phone-look-ended" | "phone-look-device" | "phone-look-loading" | "phone-look-code" | "phone-look-opened" | "phone-look-pdf" | "phone-look-web" | "phone-look-outside" | "phone-look-kept" | "phone-look-budget" | "phone-look-turn";

export const PHONE_LOOK_SCENES: readonly PhoneLookScene[] = ["phone-looks", "phone-look-changes", "phone-look-doc", "phone-look-image", "phone-look-shot", "phone-look-shot-refreshing", "phone-look-page", "phone-look-other", "phone-look-large", "phone-look-html-large", "phone-look-failed", "phone-look-closed", "phone-look-refused", "phone-look-ended", "phone-look-device", "phone-look-loading", "phone-look-code", "phone-look-opened", "phone-look-pdf", "phone-look-web", "phone-look-outside", "phone-look-kept", "phone-look-budget", "phone-look-turn"];

const LOOK_AGENT = "l1";

/** The one agent the scenes open: its row carries the 볼 것 mark (B11), in 읽을 것 (operator decision 2026-12-03). */
const ASKS = [
  { id: "q-1", text: "Hide 고칠 점 4개를 이어서 고칠까요?", ago: 1 },
  { id: "q-2", text: "미션이 저절로 닫히는 문제부터 고치고, 나머지 세 개는 다음 버전으로 넘겨도 될까요?", ago: 2 },
  { id: "q-3", text: "로그인 만료 시간을 지금처럼 한 시간으로 두어도 괜찮을까요?", ago: 48 },
];

/** `asks`: how many of its questions wait over the reply bar. */
export function phoneLookGroups(asks = 0): AgentGroup[] {
  const parent = agent(LOOK_AGENT, "PR 2090 리뷰 반영", 3, {
    group: "done", mark: "look", status_code: "idle", emphasized: true, place: "hide · fix/review-2090",
    line: { text: "경로 구분자 수정", mode: "news", tone: "news" },
    ...(asks > 0 ? { open_asks: ASKS.slice(0, asks).map(({ ago, ...ask }) => ({ ...ask, at_unix_ms: Date.now() - ago * MINUTE })) } : {}),
  });
  return [{ group: "done", count: 1, rows: [row(parent)] }];
}

/**
 * An agent with something of every kind over its box and in its title's sheet: a question, two Views, a child and a subagent at work,
 * the mission it conducts and its pull request (`phone-room`; `several`: three questions, `none`: nothing asked).
 */
export function phoneRoomGroups(asks: number): AgentGroup[] {
  const child = agent("w2c1", "RSS 기록 모으기", 4, { line: { text: "테스트 412 / 980 통과", mode: "quiet", tone: "subtle" } });
  return [{ group: "needs_you", count: 1, rows: [row(agent("w2", "결제 재시도 로직이 두 군데로 갈라진 것 고치기", 14, {
    group: "needs_you", mark: "turn", status_code: "idle", demand: "question", emphasized: true, project: "shop-api", place: "shop-api · fix/retry",
    line: asking("릴리스 노트에 새 단축키도 넣을까요?"), children: [child], children_working: 1, descendants: { asking: 0, working: 1, done: 0 }, ...subagents(["Explore", "예전 방식을 쓰는 화면 찾기", 6]),
    ...(asks > 0 ? { open_asks: [{ id: "q-room", text: "릴리스 노트에 새 단축키도 넣을까요? 넣는다면 지금 쓰는 단축키 표를 그대로 옮기고, 바뀐 두 개만 굵게 적을게요.", ago: 14 }, ...ASKS].slice(0, asks).map(({ ago, ...ask }) => ({ ...ask, at_unix_ms: Date.now() - ago * MINUTE })) } : {}),
  }))] }];
}

/** The conversation of that agent, read at its end, and the Views it opened, two not looked at yet. */
export function phoneRoomDetail(): Detail {
  const at = Date.now() - 30 * MINUTE;
  const messages: ConversationMessage[] = [
    ["you", "결제 재시도가 두 군데에 있는 것 같은데 확인해 줘"],
    ["agent", "맞아요. 주문 화면과 구독 화면이 저마다 다시 시도해요. 주문 쪽은 세 번, 구독 쪽은 다섯 번까지예요."],
    ["you", "왜 달라?"],
    ["agent", "구독 쪽이 나중에 만들어졌고, 그때 정한 다섯 번이 주문 쪽에는 옮겨지지 않았어요. 사이 시간도 달라서 같은 카드가 1분에 여덟 번까지 눌릴 수 있어요."],
    ["you", "두 군데를 하나로 합쳐 줘"],
    ["agent", "합쳤어요. 예전 방식을 쓰던 화면이 세 곳 있어서 같이 고쳤고, 테스트도 통과했어요. 릴리스 노트에 한 줄 적어 두는 게 좋겠어요.\n\n릴리스 노트에 새 단축키도 넣을까요?"],
  ].map(([who, text], index) => ({ id: index + 1, who: who as "you" | "agent", text: text!, truncated: false, at_ms: at + index * 3 * MINUTE }));
  return {
    ...phoneLookDetail("phone-looks"), key: { device_id: "local", pane_id: "w2" }, tab: "conversation", looks: { rows: [{ id: "r1", kind: "doc", name: "release-notes.md", unseen: true, at }, { id: "r2", kind: "changes", name: "retry.ts", unseen: true, at }], omitted: 0 },
    conversation: { messages, updates: messageUpdates(messages), parts: {}, sessions: {}, before: null },
  };
}

const KEY: AgentKey = { device_id: "local", pane_id: LOOK_AGENT };

const INSTALL_GUIDE = `# Linux에 설치하기

Hide는 Ubuntu 24.04 이상과 Fedora 40 이상에서 돌아가요.

## 1. 받기

\`\`\`sh
curl -fsSL https://withhide.dev/install.sh | sh
\`\`\`

## 2. 폰 연결

설정 › 기기 › **기기 추가** › **폰**을 고르고 QR을 폰 카메라로 찍으세요. 로그인이나 계정은 필요 없어요.

## 3. 지우기

1. \`hide uninstall\`을 실행해요.
2. 남은 상태 폴더 \`~/.hide\`를 지워요.

| 시스템 | 지원 | 메모 |
| --- | :---: | --- |
| Ubuntu 24.04 | 예 | 셸 설정은 \`~/.config/hide/shell-integration.zsh\`에 들어가요 |
| Fedora 40 | 예 | SELinux가 켜져 있으면 홀더 소켓 폴더에 쓸 수 있어야 해요 |
| Windows 11 |  | WSL로 연결해요 |
`;

/** A chart drawn as an image, so the viewer has pixels to show without a file. */
const CHART = `data:image/svg+xml;utf8,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="2400" height="1400" viewBox="0 0 240 140"><rect width="240" height="140" fill="white"/><text x="10" y="14" font-size="8" font-family="sans-serif" fill="black">홀더 메모리 (MB) · 탭 50개 열고 닫기 10회</text><g stroke="lightgray" stroke-width=".5"><path d="M10 40H230M10 70H230M10 100H230"/></g><path d="M10 100C60 70 120 66 230 36" fill="none" stroke="orangered" stroke-width="1.5"/><path d="M10 104C80 90 150 92 230 90" fill="none" stroke="royalblue" stroke-width="1.5"/></svg>',
)}`;

/** A landing page as the desktop app showed it, drawn as an image so the viewer has pixels without a browser. */
const PAGE_SHOT = `data:image/svg+xml;utf8,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="1500" viewBox="0 0 400 500"><rect width="400" height="500" fill="ivory"/><text x="20" y="34" font-size="16" font-weight="700" font-family="sans-serif" fill="black">hide</text><text x="380" y="34" font-size="11" text-anchor="end" font-family="sans-serif" fill="black">문서 · 다운로드</text><text x="20" y="110" font-size="26" font-weight="700" font-family="sans-serif" fill="black">에이전트 여럿을</text><text x="20" y="144" font-size="26" font-weight="700" font-family="sans-serif" fill="black">한 화면에서</text><text x="20" y="180" font-size="12" font-family="sans-serif" fill="dimgray">Claude Code, Codex, Antigravity를 나란히 돌리고,</text><text x="20" y="198" font-size="12" font-family="sans-serif" fill="dimgray">누가 나를 기다리는지 한눈에 봐요.</text><rect x="20" y="220" width="104" height="36" rx="18" fill="black"/><text x="72" y="243" font-size="12" text-anchor="middle" font-family="sans-serif" fill="white">Mac용 받기</text><rect x="20" y="290" width="360" height="170" rx="10" fill="black"/><g fill="darkslategray"><rect x="32" y="304" width="190" height="10" rx="3"/><rect x="32" y="324" width="270" height="10" rx="3"/><rect x="32" y="364" width="220" height="10" rx="3"/><rect x="32" y="384" width="170" height="10" rx="3"/></g><rect x="32" y="344" width="126" height="10" rx="3" fill="orange"/></svg>',
)}`;

export function phoneLooks(): LookRow[] {
  return [
    { id: "v1", kind: "changes", name: "path.rs", unseen: true, at: Date.now() - 3 * MINUTE },
    { id: "v2", kind: "image", name: "memory-holder.png", unseen: true, at: Date.now() - 5 * MINUTE },
    { id: "v3", kind: "page", name: "랜딩 미리보기", unseen: true, at: Date.now() - 8 * MINUTE, url: "https://withhide.dev/preview" },
    { id: "v7", kind: "html", name: "설정 화면 목업.html", unseen: true, at: Date.now() - 9 * MINUTE },
    { id: "v4", kind: "doc", name: "INSTALL.md", unseen: false, at: Date.now() - 60 * MINUTE },
  ];
}

const FILES: LookFile[] = [
  { path: "hide-platform/src/path.rs", status: "modified", added: 6, removed: 2, binary: false },
  { path: "hided/src/mobile/wire.rs", status: "modified", added: 71, removed: 8, binary: false },
  { path: "hide-platform/tests/it/path.rs", status: "untracked", added: null, removed: null, binary: false },
  { path: "docs/diagram.pdf", status: "untracked", added: null, removed: null, binary: true },
];

const MENU_PICTURES: LookFile[] = Array.from({ length: 14 }, (_, at) => ({ path: `assets/menu/menu-${at + 1}.png`, status: "modified", added: null, removed: null, binary: true }));

const PAGE_ADDRESS = "https://withhide.dev/preview";
const VIEWED: Record<Exclude<PhoneLookScene, "phone-looks" | "phone-look-turn">, { id: string; content: LookContent; refreshing?: boolean; copy?: LookCopy }> = {
  "phone-look-changes": { id: "v1", content: { state: "changes", list: "r-1", files: FILES, opened: 0, count: 4, added: 77, removed: 10, code: {} } },
  "phone-look-doc": { id: "v4", content: { state: "text", markdown: true, text: INSTALL_GUIDE, truncated: false } },
  "phone-look-image": { id: "v2", content: { state: "image", url: CHART, size: 319_488 } },
  "phone-look-shot": { id: "v3", content: { state: "shot", url: PAGE_SHOT, size: 412_160, address: PAGE_ADDRESS, takenAt: Date.now() - 20_000, takenBy: "local" } },
  "phone-look-shot-refreshing": { id: "v3", refreshing: true, content: { state: "shot", url: PAGE_SHOT, size: 412_160, address: PAGE_ADDRESS, takenAt: Date.now() - 95_000, takenBy: "local" } },
  "phone-look-page": { id: "v3", content: { state: "page", url: PAGE_ADDRESS, reason: null } },
  "phone-look-other": { id: "v5", content: { state: "other" } },
  "phone-look-large": { id: "v6", content: { state: "too_large" } },
  "phone-look-html-large": { id: "v7", content: { state: "too_large" } },
  "phone-look-failed": { id: "v1", content: { state: "failed" } },
  "phone-look-closed": { id: "v1", content: { state: "closed" } },
  // An older computer turned the read away: why, and what to do about it, with no retry.
  "phone-look-refused": { id: "v1", content: { state: "refused", update: true } },
  // The agent ended and left the list while its View stays open: the View reads, under the quiet line that it ended.
  "phone-look-ended": { id: "v4", content: { state: "text", markdown: true, text: INSTALL_GUIDE, truncated: false } },
  "phone-look-device": { id: "v1", content: { state: "device_unreachable" } },
  "phone-look-loading": { id: "v2", content: { state: "loading" } },
  // The results of one turn (mission-177, frames ② to ⑦), beside its own list (`TURN_ROWS`).
  "phone-look-code": { id: "t1", content: { state: "changes", list: "r-2", files: CHANGES.map((change) => change.file), opened: 0, count: 2, added: 9, removed: 2, code: Object.fromEntries(CHANGES.map((change, at) => [at, { state: "code", lines: patchLines(change.hunks), cut: false }])) } },
  // The file the agent opened stands last of a list longer than the screen, whose first is a picture.
  "phone-look-opened": { id: "t1", content: { state: "changes", list: "r-3", files: [...MENU_PICTURES, ...CHANGES.map((change) => change.file).reverse()], opened: MENU_PICTURES.length + CHANGES.length - 1, count: MENU_PICTURES.length + CHANGES.length, added: 9, removed: 2, code: { [MENU_PICTURES.length + CHANGES.length - 1]: { state: "code", lines: patchLines(CHANGES[0]!.hunks), cut: false } } } },
  "phone-look-pdf": { id: "t2", content: { state: "pdf", bytes: new TextEncoder().encode(sampleQuote()), size: 0 } },
  "phone-look-web": { id: "t3", content: { state: "web", url: "https://docs.example.com/payments/start", viewId: "t3" } },
  "phone-look-outside": { id: "t4", content: { state: "html", document: "<!doctype html><meta name=viewport content='width=device-width'><h2>주문 확인</h2><p>린넨 셔츠 2개 78,000원</p>", size: 0 } },
  "phone-look-kept": { id: "t5", content: { state: "text", markdown: true, text: "# 장바구니 합계 수정 보고\n\n합계가 상품 개수로 계산되던 문제를 고쳤습니다.\n\n## 확인한 것\n\n- 상품이 없을 때 0원\n- 같은 상품을 여러 개 담았을 때\n", truncated: false }, copy: { kept: true, receivedAt: Date.now() - 10 * MINUTE } },
  "phone-look-budget": { id: "t2", content: { state: "budget_spent", opensAt: new Date(new Date().setHours(33, 0, 0, 0)).getTime() } },
};

/** What one turn left, as its rows under its words and its 볼 것 list draw them. */
const TURN_ROWS: LookRow[] = [
  { id: "t1", kind: "changes", name: "cart.ts", unseen: true, at: Date.now() - 2 * MINUTE },
  { id: "t2", kind: "pdf", name: "견적서.pdf", unseen: true, at: Date.now() - 3 * MINUTE },
  { id: "t3", kind: "page", name: "결제 연동 안내", unseen: true, at: Date.now() - 4 * MINUTE, url: "https://docs.example.com/payments/start", public: true },
  { id: "t4", kind: "html", name: "결제 화면 시안", unseen: false, at: Date.now() - 5 * MINUTE, outside: true },
  { id: "t5", kind: "doc", name: "작업 보고서.md", unseen: false, at: Date.now() - 6 * MINUTE },
];

/**
 * A conversation the phone draws with the desktop's parts, in the scene's language: the agent's words led by ●, a run's
 * gray line and a background failure, so each leading mark's place on its first line can be looked at and measured.
 */
export function phoneConversationDetail(language: string, rail: boolean | "notices" | "new" = false): Detail {
  const at = Date.now() - 4 * MINUTE;
  const ko = language === "ko";
  const meta = (offset: number) => ({ hide: { at_ms: at + offset } });
  const words = (id: number, text: string, offset: number, who: "agent_message_chunk" | "user_message_chunk" = "agent_message_chunk") => ({ id, update: { sessionUpdate: who, content: { type: "text", text }, messageId: `m${id}`, _meta: meta(offset) } });
  const call = (id: number, toolCallId: string, kind: string, title: string) => ({ id, update: { sessionUpdate: "tool_call", toolCallId, kind, title, status: "completed", _meta: meta(id * 1000) } });
  const updates = [
    words(1, ko ? "로그인 버그 고쳐줘" : "Fix the login bug", 0, "user_message_chunk"),
    words(2, ko ? "원인을 찾았어요. 세션 만료 시간을 잘못 읽고 있었어요." : "Found it. The session expiry was read in the wrong unit.", 2000),
    call(3, "c1", "execute", "pnpm test auth"),
    call(4, "c2", "read", "Read web/src/auth.ts"),
    call(5, "c3", "edit", "Edit web/src/auth.ts"),
    words(6, ko ? "고쳤고 테스트도 통과했어요. PR을 열게요." : "Fixed, and the tests pass. Opening the PR now.", 9000),
  ] as PhoneThreadUpdate[];
  const base = phoneLookDetail("phone-looks");
  if (rail === "notices") return { ...base, tab: "conversation", looks: { rows: [], omitted: 0 }, conversation: noticeConversation(Date.now()) };
  // What came since it was last in sight, under `여기부터 새 말` (mission-186): the approved drawing's own words.
  if (rail === "new") {
    const said = [
      words(1, ko ? "결제 재시도가 끝없이 돌아요. 고쳐 주세요." : "The payment retry never stops. Fix it.", -60 * MINUTE, "user_message_chunk"),
      words(2, ko ? "두 번까지만 다시 시도하게 할까요, 아니면 시간으로 끊을까요?" : "Should I stop it after two tries, or by time?", -58 * MINUTE),
      words(3, ko ? "좋아요, 간단한 쪽으로요" : "The simpler one", -57 * MINUTE, "user_message_chunk"),
      words(4, ko ? "두 번까지 다시 시도하게 고쳤어요." : "It now tries again twice at most.", -50 * MINUTE),
      words(5, ko ? "테스트도 모두 통과했어요. PR도 올릴까요?" : "All the tests pass too. Shall I open the PR?", 0),
    ] as PhoneThreadUpdate[];
    return { ...base, tab: "conversation", looks: { rows: [], omitted: 0 }, conversation: { messages: [], updates: said, parts: {}, sessions: {}, before: null }, fresh: { after: 4, upTo: 5 } };
  }
  if (rail) return { ...base, tab: "conversation", looks: { rows: [], omitted: 0 }, conversation: railConversation(Date.now()) };
  return { ...base, tab: "conversation", looks: { rows: [], omitted: 0 }, conversation: { messages: [], updates, parts: {}, sessions: {}, before: null } };
}

/** Words sent from the phone in `place` that the computer does not show yet, the newest still on its way: at the end of the talk, or in its waiting line (`waits`); all of it `later` with no link, or `asks`, the first of which may have arrived. */
export function phoneSent(place: string, language: string, waits: boolean, kept?: "later" | "asks"): Pick<PhoneState, "sent"> {
  const ko = language === "ko";
  const words = waits ? [ko ? "작은 화면에서도 버튼이 모두 보이는지 확인하고 결과를 알려 줘" : "Check that all the buttons fit on the smallest screen and tell me what you find"] : [ko ? "좋아요, 간단한 쪽으로요" : "Good, the simple one", ko ? "끝나면 PR도 올려 줘" : "Open a PR when it is done"];
  return { sent: words.map((text, at): SentMessage => ({ id: at + 1, requestId: `sent-${at}`, stood: null, place, state: kept ?? (at === words.length - 1 ? "going" : "taken"), ...(kept === "asks" && at === 0 ? { wrote: null } : {}), line: waits, shown: false, text, files: [], at: Date.now(), after: { id: null, line: 0, at: null }, to: { kind: "bot", box: { kind: "reply", thread: 0 }, draft: undefined, agent: null, begins: false, elsewhere: false } })) };
}

/**
 * The first of `phoneSent`'s messages said with two photos and a log as the link was lost: with the link back one photo is in and the rest
 * go up again; without it all wait.
 */
export function withFilesAgain({ sent }: Pick<PhoneState, "sent">, photo: string, linked: boolean): Pick<PhoneState, "sent" | "files"> {
  const message = sent[0]!;
  const names = ["IMG_2041.jpg", "IMG_2042.jpg", "test.log"];
  const stage = (at: number) => `00000000-0000-4000-8000-00000000000${at}`;
  names.forEach((name, at) => keepSent(stage(at), name, name.endsWith(".jpg") ? photo : null));
  const done = (at: number) => linked && at === 0;
  return {
    files: names.map((name, at) => ({ id: `again-${at}`, box: sentBox(message.id), name, size: 700_000, kind: name.endsWith(".jpg") ? "photo" : "file", thumb: name.endsWith(".jpg") ? photo : null, state: done(at) ? "ready" : "uploading", sent: done(at) ? 700_000 : 0, reason: null })),
    sent: [{ ...message, state: "later", files: names.map((name, at) => ({ name, path: `${stage(at)}-${name}` })) }],
  };
}

/** `groups` with every agent at work, or at rest. */
export function atWork(groups: readonly AgentGroup[], working: boolean): AgentGroup[] {
  return groups.map((group) => ({ ...group, rows: group.rows.map((one) => (one.kind === "agent" ? { ...one, working, status_code: working ? ("working" as const) : ("idle" as const), mark: working ? ("going" as const) : ("quiet" as const), turn: undefined } : one)) }));
}

/** An agent's terminal asking before a command, over which the phone's keys stand (issue 3978). */
export function phoneTerminalDetail(): Detail {
  const text = ["\x1b[2m›\x1b[0m 리뷰 코멘트 반영하고 테스트 돌려 줘", "", "\x1b[32m✓\x1b[0m src/paths.rs 고침 \x1b[32m+6\x1b[0m \x1b[31m-2\x1b[0m", "", "\x1b[33m? 이 명령을 실행해도 될까요?\x1b[0m", "  git push origin fix/review-2090", "", "\x1b[36m❯ 1. 예\x1b[0m", "  2. 아니요, 다르게 하기", ""].join("\n");
  return { ...phoneLookDetail("phone-looks"), tab: "terminal", view: "terminal", looks: { rows: [], omitted: 0 }, rows: { state: "ok", text, lines: 60, more: false } };
}

/** The detail of a stopped turn whose words went back to the terminal's input, after a send refused for them: the strip over the box (words-back option D). */
export function phoneLeftoverDetail(): Detail {
  const at = Date.now() - 2 * MINUTE;
  const messages: ConversationMessage[] = [
    { id: 1, who: "you", text: "로그인 버그 고쳐줘", truncated: false, at_ms: at },
    { id: 2, who: "stopped", text: "", truncated: false, at_ms: at + 20_000 },
  ];
  const base = phoneLookDetail("phone-looks");
  return { ...base, tab: "conversation", looks: { rows: [], omitted: 0 }, conversation: { messages, updates: messageUpdates(messages), parts: {}, sessions: {}, before: null }, leftover: { text: "로그인 버그 고쳐줘", refused: true } };
}

/** The detail the scene seeds: the 볼 것 list, or one of its Views opened with the content the state names. */
export function phoneLookDetail(scene: PhoneLookScene): Detail {
  const rows = phoneLooks();
  const extra: LookRow[] = [
    { id: "v5", kind: "other", name: "architecture.pdf", unseen: true, at: Date.now() - 12 * MINUTE },
    { id: "v6", kind: "image", name: "screen-recording-poster.png", unseen: true, at: Date.now() - 14 * MINUTE },
  ];
  const base: Detail = { key: KEY, view: "conversation", tab: "looks", rows: null, moreAskedAt: null, conversation: { messages: [], updates: [], parts: {}, sessions: {}, before: null }, olderAskedAt: null, looks: { rows, omitted: 0 }, look: null, ask: null, running: null, queue: null, leftover: null };
  if (scene === "phone-looks") return base;
  if (scene === "phone-look-turn") return { ...base, tab: "conversation", looks: { rows: TURN_ROWS, omitted: 0 }, conversation: turnConversation() };
  const viewed = VIEWED[scene];
  const listed = viewed.id.startsWith("t") ? TURN_ROWS : [...rows, ...extra];
  const row = listed.find((candidate) => candidate.id === viewed.id)!;
  return { ...base, looks: { rows: listed, omitted: 0 }, look: { row, requestId: `gallery-${scene}`, content: viewed.content, shown: true, refreshing: viewed.refreshing ?? false, reading: null, order: listOrder(listed), copy: viewed.copy ?? freshCopy(Date.now()) } };
}

/** A turn that opened four Views after its words (mission-177, frame ①). */
function turnConversation(): Conversation {
  const at = Date.now() - 8 * MINUTE;
  const opened = TURN_ROWS.slice(0, 4);
  const said = (id: number, who: "you" | "agent", text: string, offset: number): ConversationMessage => ({ id, who, text, truncated: false, at_ms: at + offset });
  return {
    messages: [], sessions: {}, before: null,
    updates: [
      ...messageUpdates([said(1, "you", "장바구니 합계가 이상해. 고치고 견적서도 다시 뽑아줘", 0), said(2, "agent", "합계가 상품 개수로 계산되고 있었어요. 가격을 더하도록 고치고 견적서와 결제 화면 시안도 새로 만들었어요.", 6 * MINUTE)]),
      ...opened.map((row, index): PhoneThreadUpdate => ({ id: 10 + index, update: { sessionUpdate: "tool_call", toolCallId: `open-${row.id}`, title: "", kind: "execute", status: "completed" } })),
    ],
    parts: Object.fromEntries(opened.map((row) => [`open-${row.id}`, { kind: "view" as const, view: "file" as const, target: row.id, view_id: row.id }])),
  };
}
