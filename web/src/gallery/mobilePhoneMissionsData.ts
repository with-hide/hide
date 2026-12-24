// Invented missions for the gallery's phone scenes (PRD mobile-companion-ui
// B28, B31, B33-B36; doop final board F8 and F11): a release that waits on a
// decision, the steps around it, and the other groups of the missions tab.
// Names, numbers and times are fixtures, never operator data.

import type { PhoneMission, PhoneMissionNode } from "../mobile/protocol";

export const RELEASE_MISSION = "mission-release";
/** The mission of general steps of each preset and a waiting step (PRD node-presets B10, B12). */
export const PRESETS_MISSION = "mission-presets";
/** The branch the release mission's results go to (PRD mission-destination D-52, B59): its steps' branch lines end there and its head names it. */
const RELEASE_BRANCH = "release/1.2";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** An issue of the project's repository, as the core names it. */
const issue = (number: number) => ({ label: `#${number}`, url: `https://github.com/with-hide/hide/issues/${number}` });

function step(key: string, title: string, status: PhoneMissionNode["status"], over: Partial<PhoneMissionNode> = {}): PhoneMissionNode {
  return {
    key, title, kind: "change", depends_on: [], status, blocked: null, delivery: "pr", pr: null, pr_state: null, base_pr: null, stage: null,
    attention: null, landing: null, agent_runtime: "running", worker_agent: "claude", agent: null, escalation: null, ...over,
  };
}

const merged = (key: string, title: string, pr: number, worker: string, over: Partial<PhoneMissionNode> = {}): PhoneMissionNode =>
  step(key, title, "done", { pr, pr_state: "merged", worker_agent: worker, agent_runtime: "ended", ...over });

/** What a Mac that sends the card's facts adds to a step (the model, the times, the steps bar, the checkers): the release and presets missions carry them, the others are drawn as a Mac before them sends a step. */
const ran = (agent: string, model: string, startedAgo: number, tookMinutes: number | null) => ({
  run: { from: "launch" as const, agent, model },
  started_at_unix_ms: Date.now() - startedAgo,
  finished_at_unix_ms: tookMinutes == null ? null : Date.now() - startedAgo + tookMinutes * MINUTE,
});
const checked = (review: "pass" | "open", verify?: "pass" | "open"): Pick<PhoneMissionNode, "checkers"> => ({
  checkers: [
    { kind: "review", agent: "codex", state: review, bound: true, row: { device_id: "local", pane_id: "gallery-review" } },
    ...(verify ? [{ kind: "verify" as const, agent: "claude", state: verify, bound: verify === "pass" }] : []),
  ],
});

function mission(id: string, title: string, over: Partial<PhoneMission> = {}): PhoneMission {
  return {
    id, title, device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
    landing_order: [], created_at_unix_ms: Date.now() - 3 * HOUR, started_at_unix_ms: Date.now() - 3 * HOUR, closed_at_unix_ms: null, stale: false,
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: { device_id: "local", pane_id: "gallery-conductor" } },
    nodes: [], ...over,
  };
}

/** The F11 mission: eight steps, four done, two at work, one stopped on the decision the Conductor asks and one waiting on two of them, with `views` the Views linked to it to look at. */
function release(views: boolean): PhoneMission {
  const started = Date.now() - (2 * 60 + 14) * MINUTE;
  return mission(RELEASE_MISSION, "1.2.0 릴리스 준비", {
    destination: RELEASE_BRANCH,
    created_at_unix_ms: started,
    started_at_unix_ms: started,
    decision: "CI 인증서가 만료됐어요. 이번 릴리스는 서명 없이 내보낼까요?",
    question: { key: 3, why: null, options: ["서명 없이 진행", "릴리스 미루기"], recommend: null, node: "sign", asked_at_unix_ms: Date.now() - 6 * MINUTE },
    decision_views: views
      ? [
          { device_id: "local", display_id: "gallery-sign-report", view: "gallery-v1", kind: "browser", label: "서명 없이 내보낼 때 바뀌는 것", unseen: true, by: "conductor", pane_id: "gallery-conductor" },
          { device_id: "local", display_id: "gallery-sign-log", view: "gallery-v2", kind: "file", label: "ci-sign.log", by: "worker" },
        ]
      : undefined,
    nodes: [
      merged("notes", "릴리스 노트 초안", 2085, "claude", { ...ran("claude", "Sonnet 5.5", 2 * HOUR, 18), step_bar: { source: "worker", tones: ["done", "done", "done"] }, gate: look("passed", "릴리스 노트 문장", 3), ...checked("pass") }),
      merged("pin", "agy 고정 버전 올리기", 2082, "codex", ran("codex", "gpt-5.5", 2 * HOUR, 9)),
      merged("bump", "버전 번호 올리기", 2080, "claude"),
      merged("log", "체인지로그 확인", 2079, "codex"),
      // The plan gives the operator this merge: a faint orange person stands before its destination until the pull request is ready.
      // The issues each works on lead its line and sit under its title on the map (issue 3466).
      step("holder", "holder 버전 폴더 정리", "working", { issues: [issue(2088)], pr: 2091, pr_state: "pending", merge: { by: "operator", why: "holder 경로는 직접 확인", state: "ahead", prs: [2091] }, worker_agent: "codex", stage: 2, agent: { device_id: "local", pane_id: "gallery-holder" }, ...ran("codex", "gpt-5.5", 42 * MINUTE, null), step_bar: { source: "worker", tones: ["done", "done", "done", "working", "plan"], now: "리뷰 지적 반영" }, ...checked("pass", "open") }),
      step("rehearsal", "마이그레이션 리허설", "working", { issues: [issue(2088), { label: "#12", repository: "with-hide/ui", url: "https://github.com/with-hide/ui/issues/12" }], depends_on: ["holder"], pr: 2093, pr_state: "pending", base_pr: 2091, worker_agent: "claude", stage: 1, agent: { device_id: "local", pane_id: "gallery-rehearsal" }, ...ran("claude", "Opus 5.5", 17 * MINUTE, null), step_bar: { source: "worker", tones: ["done", "working", "plan", "plan"], now: "옛 상태 폴더 올려 보기" }, gate: look("open", "옛 상태 폴더를 올린 화면", 2) }),
      // Its worker Hide put to sleep: the card says so, never a wait on it (letters-missions-simplify B23).
      step("sign", "Windows 서명 단계", "working", { depends_on: ["bump"], worker_agent: "claude", stage: 0, agent_runtime: "asleep", work: { state: "asleep" }, ...ran("claude", "Sonnet 5.5", 31 * MINUTE, null), step_bar: { source: "plan", tones: ["plan", "plan", "plan"] }, gate: look("ahead", "서명 없는 설치 화면", 3) }),
      step("verify", "릴리스 빌드 확인", "planned", { kind: "general", preset: "verify", delivery: null, depends_on: ["rehearsal", "sign"], worker_agent: "claude", run: { from: "plan", agent: "claude", model: "Sonnet 5.5" }, agent_runtime: null, step_bar: { source: "plan", tones: ["plan", "plan"] } }),
    ],
  });
}

/** The release mission with no decision open and its signing step stopped after its warning, held by the safety net 22 minutes (43 after a parent got it first). */
function withNet(mission: PhoneMission, net: PhoneNetScene): PhoneMission {
  const since = Date.now() - (net === "parent" ? 43 : 22) * MINUTE;
  const choices = net === "old" ? {} : { choices: ["hand_back" as const] };
  return {
    ...mission,
    decision: null,
    question: null,
    decision_views: undefined,
    safety_net: {
      conductor_present: true,
      since_unix_ms: since,
      nodes: [{ key: "sign", title: "Windows 서명 단계", reason: "warning_stopped", pr: null, since_unix_ms: since, ...(net === "old" ? {} : { choices: ["resume" as const, "drop" as const] }) }],
      ...choices,
      ...(net === "parent" ? { parent_told: { agent_id: "agent-thread-86", name: "#86", thread: 86, told_at_unix_ms: Date.now() - 23 * MINUTE } } : {}),
    },
  };
}

/** A step's end gate as the core sends it, its 👤 pin after `pin` cells of its steps bar. */
function look(state: "ahead" | "open" | "passed", what: string, pin: number): NonNullable<PhoneMissionNode["gate"]> {
  return { state, look: what, ask: null, since_unix_ms: null, long_wait_at_unix_ms: null, via: state === "passed" ? "card" : null, said: state === "passed" ? "계속 진행" : null, pin };
}

/** General steps of each preset at work, done and planned, a deploy step's start gate ahead and asking, and a waiting step (PRD node-presets B10, B12): the phone draws each preset's icon and name until a finished one ends in its result line or verdict, as the desktop's card does. */
function presets(): PhoneMission {
  const gate = (state: "ahead" | "open") => ({ state, look: "배포해도 될지", when: "start" as const, ask: state === "open" ? 4 : null, since_unix_ms: state === "open" ? Date.now() - 2 * MINUTE : null, long_wait_at_unix_ms: null, via: null, said: null, pin: 0 });
  const general = (key: string, title: string, status: PhoneMissionNode["status"], preset: PhoneMissionNode["preset"], over: Partial<PhoneMissionNode> = {}) =>
    step(key, title, status, { kind: "general", preset, delivery: null, worker_agent: status === "planned" ? null : "claude", agent_runtime: status === "planned" ? null : status === "done" ? "ended" : "running", ...over });
  return mission(PRESETS_MISSION, "1.2.8 출시", {
    // A Conductor in the phone's list, which the head's row opens.
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: { device_id: "local", pane_id: "w2" } },
    destination: "main",
    nodes: [
      general("cause", "재시도 잠금 원인 찾기", "done", "research", { ...ran("claude", "Opus 5.5", 3 * HOUR, 26), line: "잠금 파일을 지우기 전에 다시 시도해요" }),
      // Its worker and reviewer are in the phone's list, its verifier is not: the step unfolds into its sessions.
      general("survey", "열린 PR 정리 기준", "working", "research", { ...ran("claude", "Opus 5.5", 12 * MINUTE, null), agent: { device_id: "local", pane_id: "w2" }, checkers: [{ kind: "review", agent: "codex", state: "pass", bound: true, row: { device_id: "local", pane_id: "w2" } }, { kind: "verify", agent: "claude", state: "open", bound: true }] }),
      general("check", "합친 변경 검증", "done", "verify", { depends_on: ["cause"], worker_agent: "codex", ...ran("codex", "gpt-5.5", 2 * HOUR, 34), verdict: "fail", checks: { passed: 11, total: 12 } }),
      general("copy", "사이트 문구 정리", "working", undefined),
      general("ship", "1.2.8 배포", "planned", "deploy", { depends_on: ["check"], gate: gate("open"), step_bar: { source: "plan", tones: ["plan", "plan"] } }),
      general("store", "앱 스토어 제출", "planned", "deploy", { depends_on: ["survey"], gate: gate("ahead"), step_bar: { source: "plan", tones: ["plan", "plan"] } }),
      step("login", "로그인 수정 기다림", "working", { kind: "wait", delivery: null, pr: null, worker_agent: null, agent_runtime: null, external_pr: 1232, external_base: "main", external_state: "pending" }),
    ],
  });
}

/** The five places the missions tab draws: one asking, one at work, one on another Mac, one waiting to merge, and finished ones past the three shown. */
/** The safety net drawn on the release mission's page (mission-144 E4): the core's choices, the same after Hide Bot thread #86 got it first, or an older core's card with none. */
export type PhoneNetScene = "choices" | "parent" | "old";

export function phoneMissions({ views = false, withPresets = false, net }: { views?: boolean; withPresets?: boolean; net?: PhoneNetScene } = {}): PhoneMission[] {
  return [
    ...(withPresets ? [presets()] : []),
    net ? withNet(release(views), net) : release(views),
    mission("mission-ui", "모바일 UI 개선", {
      created_at_unix_ms: Date.now() - 50 * MINUTE,
      started_at_unix_ms: Date.now() - 50 * MINUTE,
      nodes: [
        merged("a", "하단 탭 만들기", 2101, "claude"),
        step("b", "미션 탭 그리기", "working", { pr: 2102, stage: 2, agent: { device_id: "local", pane_id: "gallery-ui-b" } }),
        step("c", "PR 탭 그리기", "working", { pr: 2103, worker_agent: "codex", stage: 1, agent: { device_id: "local", pane_id: "gallery-ui-c" } }),
        step("d", "문서 고치기", "planned", { depends_on: ["b"], worker_agent: null, agent_runtime: null }),
      ],
    }),
    mission("mission-lecture", "강의 정산 자동화", {
      device_id: "mini",
      device_label: "Mac mini",
      created_at_unix_ms: Date.now() - 95 * MINUTE,
      started_at_unix_ms: Date.now() - 95 * MINUTE,
      nodes: [
        merged("a", "정산표 가져오기", 311, "codex"),
        step("b", "환불 건 합치기", "working", { pr: 312, stage: 2, agent: { device_id: "mini", pane_id: "gallery-lecture-b" } }),
        step("c", "메일 초안 만들기", "planned", { depends_on: ["b"], worker_agent: null, agent_runtime: null }),
      ],
    }),
    mission("mission-site", "사이트 문구 정리", {
      status: "merge_wait",
      created_at_unix_ms: Date.now() - 5 * HOUR,
      started_at_unix_ms: Date.now() - 5 * HOUR,
      nodes: [
        step("a", "랜딩 문구 다듬기", "done", { pr: 2088, pr_state: "pending", agent_runtime: "ended" }),
        step("b", "가격 표 고치기", "done", { pr: 2089, pr_state: "pending", worker_agent: "codex", agent_runtime: "ended", base_pr: 2088 }),
      ],
    }),
    ...[
      ["mission-closed-1", "설치 가이드 다듬기", "done", 1],
      ["mission-closed-2", "리눅스 CI 정리", "done", 2],
      ["mission-closed-3", "알림 문구 실험", "cancelled", 3],
      ["mission-closed-4", "지난 릴리스 회고", "done", 4],
    ].map(([id, title, status, days]) =>
      mission(id as string, title as string, {
        status: status as PhoneMission["status"],
        created_at_unix_ms: Date.now() - (days as number) * 24 * HOUR - 2 * HOUR,
        started_at_unix_ms: Date.now() - (days as number) * 24 * HOUR - 2 * HOUR,
        closed_at_unix_ms: Date.now() - (days as number) * 24 * HOUR,
        nodes: [merged("a", "작업", 2000 + (days as number), "claude")],
      }),
    ),
  ];
}
