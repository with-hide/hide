import { readFileSync } from "node:fs";
import { createContext, runInContext } from "node:vm";
import { expect, it } from "vitest";

// Only browser APIs are substituted. Run the shipped worker itself and
// inspect the notifications a phone receives, not a copy of its formatter.
function phoneWorker() {
  type Event = { data: unknown; waitUntil: (work: Promise<unknown>) => void };
  const listeners = new Map<string, (event: Event) => void>();
  const stored = new Map<string, Response>();
  const shown: { title: string; body: string; tag: string }[] = [];
  const closed: string[] = [];
  // The app origin's root worker (`/sw.js` at `/`), as the app registers it.
  const self = {
    addEventListener: (kind: string, listener: (event: Event) => void) => listeners.set(kind, listener),
    location: new URL("https://app.withhide.dev/sw.js"),
    registration: {
      scope: "https://app.withhide.dev/",
      showNotification: async (title: string, options: { body: string; tag: string }) => { shown.push({ title, body: options.body, tag: options.tag }); },
      getNotifications: async () => [{ tag: "old", close: () => closed.push("old") }],
    },
  };
  const caches = { open: async () => ({
    put: async (key: string, value: Response) => { stored.set(key, value); },
    match: async (key: string) => stored.get(key)?.clone(),
  }) };
  runInContext(readFileSync(new URL("../../public/m/sw.js", import.meta.url), "utf8"), createContext({ self, caches, Response, URL }));
  async function dispatch(kind: string, data: unknown) {
    const pending: Promise<unknown>[] = [];
    listeners.get(kind)!({ data, waitUntil: (work) => pending.push(work) });
    await Promise.all(pending);
  }
  return { shown, closed,
    words: (words: Record<string, string>) => dispatch("message", { type: "words", words }),
    push: (data: Record<string, unknown>) => dispatch("push", { json: () => data }),
  };
}

it("shows the row's status and exact sentence, replaces by the same tag and withdraws seen notices", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "Needs your attention", done: "Done", status_question: "Question", status_approval: "Approval", status_error: "Blocked", status_done: "Done", status_unfinished: "Unfinished" });
  for (const [status_code, detail] of [["question", "배포할 환경을 골라 주세요"], ["approval", "계획 승인 대기"], ["error", "로그인이 필요해요"], ["done", "배포 완료"], ["unfinished", "테스트 세 개 남음"]]) {
    await phone.push({ title: "Add a dark mode switch", state: status_code === "done" || status_code === "unfinished" ? "done" : "needs_you", status_code, detail, place: "my-app", tag: "node|w1:p1", clear: ["old"] });
  }
  expect(phone.shown).toEqual([
    { title: "Add a dark mode switch", body: "Question · 배포할 환경을 골라 주세요 · my-app", tag: "node|w1:p1" },
    { title: "Add a dark mode switch", body: "Approval · 계획 승인 대기 · my-app", tag: "node|w1:p1" },
    { title: "Add a dark mode switch", body: "Blocked · 로그인이 필요해요 · my-app", tag: "node|w1:p1" },
    { title: "Add a dark mode switch", body: "Done · 배포 완료 · my-app", tag: "node|w1:p1" },
    { title: "Add a dark mode switch", body: "Unfinished · 테스트 세 개 남음 · my-app", tag: "node|w1:p1" },
  ]);
  expect(phone.closed).toEqual(["old", "old", "old", "old", "old"]);
});

it("words a View to look at as the eye with the View's name, and an older page's words as the section (status-model.md, A View to look at)", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_look: "볼 것" });
  await phone.push({ title: "task", state: "needs_you", status_code: "look", detail: "report.html", place: "project" });
  await phone.words({ needs_you: "내 차례", done: "읽을 것" });
  await phone.push({ title: "task", state: "needs_you", status_code: "look", detail: "report.html", place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["볼 것 · report.html · project", "내 차례 · report.html · project"]);
});

it("words a question the core asks for the agent from its subject, in the words the page posted (hide-plan B14)", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "Needs your attention", done: "Done", status_question: "Question", subject_plan_review: "Plan review · {{count}} steps" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: null, subject: { cause: "plan_review", steps: 5 }, place: "project" });
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: null, subject: { cause: "plan_review", steps: 5 }, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["Question · Plan review · 5 steps · project", "질문 · project"]);
});

it("words a mission decision as 판단 and its line, and an unknown cause as the payload's sentence (needs-you-cleanup B4)", async () => {
  const phone = phoneWorker();
  const decision = { cause: "mission_decision", line: "Skip the check line?" };
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문", subject_mission_decision: "판단" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Skip the check…", subject: decision, place: "project" });
  // Words cached by a page from before the cause keep the row's own word.
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Skip the check…", subject: decision, place: "project" });
  // A cause this worker does not know draws the row's plain sentence.
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Plain sentence", subject: { cause: "later_cause" }, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["판단 · Skip the check line? · project", "질문 · Skip the check line? · project", "질문 · Plain sentence · project"]);
});

it("words a mission node raised to the operator as 확인 필요, its title and why (PRD mission-node-simple B14)", async () => {
  const phone = phoneWorker();
  const raised = { cause: "mission_attention", node: "device-row-simple", reason: "worker_ended" };
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문", subject_mission_attention: "확인 필요", subject_mission_attention_worker_ended: "일꾼 끝남, 일 남음" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "device-row-simple", subject: raised, place: "project" });
  // Words cached by a page from before the cause keep the row's own word and sentence.
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "device-row-simple", subject: raised, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["확인 필요 · device-row-simple · 일꾼 끝남, 일 남음 · project", "질문 · device-row-simple · project"]);
});

it("words a parent that rests without answering its child's question by the child's title, in the words the page posted", async () => {
  const phone = phoneWorker();
  const subject = { cause: "child_unanswered", child: "m5-removal-verify" };
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문", subject_child_unanswered: "답하지 않고 멈춤 · {{child}} 질문 · 열어서 답하게 하기" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "검증 2라운드와 병합이 아직 남았습니다", subject, place: "project" });
  // Words cached by a page from before the cause keep the row's own sentence.
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "검증 2라운드와 병합이 아직 남았습니다", subject, place: "project" });
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문", subject_child_unanswered: "답하지 않고 멈춤 · {{child}} 질문 · 열어서 답하게 하기", subject_child_unanswered_here: "답하지 않고 멈춤 · {{child}} 질문 · 열어서 답하기" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "검증 2라운드와 병합이 아직 남았습니다", subject: { ...subject, answer_here: true }, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["질문 · 답하지 않고 멈춤 · m5-removal-verify 질문 · 열어서 답하게 하기 · project", "질문 · 검증 2라운드와 병합이 아직 남았습니다 · project", "질문 · 답하지 않고 멈춤 · m5-removal-verify 질문 · 열어서 답하기 · project"]);
});

it("words an unconfirmed brief by which input it was and whether its composer held it", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_idle: "대기", subject_input_unconfirmed_brief: "브리프 확인 안 됨", subject_input_unconfirmed_letter: "편지 확인 안 됨", subject_input_unconfirmed_brief_held: "브리프 못 받음", subject_input_unconfirmed_letter_held: "편지 못 받음" });
  await phone.push({ title: "task", state: "needs_you", status_code: "idle", detail: "Waiting", subject: { cause: "input_unconfirmed", input: "brief", spent: false, held: false }, place: "project" });
  await phone.push({ title: "task", state: "needs_you", status_code: "idle", detail: "Waiting", subject: { cause: "input_unconfirmed", input: "letter", spent: true, held: true }, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["대기 · 브리프 확인 안 됨 · project", "대기 · 편지 못 받음 · project"]);
});

it("words a person's turn as 사람 차례, its kind, where and the device it waits on (PRD ask-human B13)", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "질문", subject_human_turn: "사람 차례", subject_human_turn_auth: "인증", subject_human_turn_permission: "허용" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Sign in", subject: { cause: "human_turn", id: "a.1", kind: "auth", place: "github.com/login", device: "mini" }, place: "project" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Allow", subject: { cause: "human_turn", id: "a.2", kind: "permission", place: "System Settings > Camera" }, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["사람 차례 · 인증 · github.com/login · mini · project", "사람 차례 · 허용 · System Settings > Camera · project"]);
});

it("words a stop on a screen only a person ends by what stopped it, never by the turn before's sentence", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_approval: "허용", subject_screen_another_account: "다른 계정 세션이라 멈췄어요", subject_screen_usage_limit: "사용 한도에 닿았어요" });
  await phone.push({ title: "task", state: "needs_you", status_code: "approval", detail: null, subject: { cause: "screen", asks: "another_account" }, place: "project" });
  await phone.push({ title: "task", state: "needs_you", status_code: "approval", detail: "Earlier turn's line", subject: { cause: "screen", asks: "usage_limit" }, place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["허용 · 다른 계정 세션이라 멈췄어요 · project", "허용 · 사용 한도에 닿았어요 · project"]);
});

it("leads with the status word with no detail too, and works with older payloads and cached page words", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_done: "끝남", status_question: "질문", status_stopped: "멈춤" });
  await phone.push({ title: "task", state: "needs_you", place: "project" });
  await phone.push({ title: "task", state: "done", status_code: "stopped", detail: null, place: "project" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Choose staging?", place: "" });
  await phone.push({ title: "task", state: "done", status_code: "done", detail: "배포 완료", place: "project" });
  await phone.words({ needs_you: "내 차례", done: "읽을 것" });
  await phone.push({ title: "task", state: "needs_you", status_code: "question", detail: "Choose staging?", place: "project" });
  expect(phone.shown.map(({ body }) => body)).toEqual(["내 차례 · project", "멈춤 · project", "질문 · Choose staging?", "끝남 · 배포 완료 · project", "내 차례 · Choose staging? · project"]);
  const newPhone = phoneWorker();
  await newPhone.push({ title: "task", state: "done", detail: "배포 완료", place: "project" });
  expect(newPhone.shown).toEqual([{ title: "task", body: "배포 완료 · project", tag: undefined }]);
});

// PRD device-connect-iroh D-70: the phones already paired hear once that a new one connected, named by the computer and the
// new phone; a page from before the words says the new phone alone.
it("words a new phone paired with a computer, under that computer's name", async () => {
  const phone = phoneWorker();
  await phone.words({ needs_you: "내 차례", done: "읽을 것", phone_paired: "새 폰이 연결됐어요" });
  await phone.push({ title: "build-box", state: "phone_paired", detail: "Pixel 9", place: "", tag: "|" });
  await phone.words({ needs_you: "내 차례", done: "읽을 것" });
  await phone.push({ title: "build-box", state: "phone_paired", detail: "Pixel 9", place: "", tag: "|" });
  expect(phone.shown.map(({ title, body }) => `${title}: ${body}`)).toEqual(["build-box: 새 폰이 연결됐어요 · Pixel 9", "build-box: Pixel 9"]);
});

// mission-126: lines that enter 내 차례 within one window are one notice, worded by the page's batch words with its count and
// first line; a page from before them words it as its first line, and a single line keeps its own words.
it("words several lines at once as one notice of 내 차례 with its count and first line", async () => {
  const phone = phoneWorker();
  const batch = { title: "Add a dark mode switch", state: "needs_you", status_code: "question", detail: "배포할 환경을 골라 주세요", place: "my-app", kind: "list", count: 3, tag: "hide:list|1700000000000-3" };
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "확인할 것", notice_batch_title: "내 차례 {{count}}건", notice_batch_body: "{{first}} 외 {{rest}}건" });
  await phone.push(batch);
  await phone.push({ ...batch, kind: "agent", count: undefined, tag: "node|w1:p1" });
  await phone.words({ needs_you: "내 차례", done: "읽을 것", status_question: "확인할 것" });
  await phone.push(batch);
  expect(phone.shown).toEqual([
    { title: "내 차례 3건", body: "Add a dark mode switch 외 2건", tag: "hide:list|1700000000000-3" },
    { title: "Add a dark mode switch", body: "확인할 것 · 배포할 환경을 골라 주세요 · my-app", tag: "node|w1:p1" },
    { title: "Add a dark mode switch", body: "확인할 것 · 배포할 환경을 골라 주세요 · my-app", tag: "hide:list|1700000000000-3" },
  ]);
});

it("a hosted push stays bound to its registration's device and opens that agent in the loader", async () => {
  for (const room of ["a".repeat(43), "b".repeat(43)]) {
    const handlers = new Map<string, (event: unknown) => void>();
    let notification: { data: unknown } | null = null;
    const opened: string[] = [];
    const self = {
      location: new URL("https://app.withhide.dev/sw.js"),
      registration: { scope: `https://app.withhide.dev/push/${room}/`, getNotifications: async () => [],
        showNotification: async (_title: string, options: { data: unknown }) => { notification = options; } },
      clients: { matchAll: async () => [], openWindow: async (url: string) => { opened.push(url); } },
      addEventListener: (kind: string, listener: (event: unknown) => void) => handlers.set(kind, listener),
    };
    const caches = { open: async () => ({ match: async () => undefined }) };
    runInContext(readFileSync(new URL("../../public/m/sw.js", import.meta.url), "utf8"), createContext({ self, caches, Response, URL, URLSearchParams }));
    const work: Promise<unknown>[] = [];
    const waitUntil = (promise: Promise<unknown>) => work.push(promise);
    handlers.get("push")!({ data: { json: () => ({ title: "Ready", device_id: "device", pane_id: "pane", room: "untrusted" }) }, waitUntil });
    await Promise.all(work);
    handlers.get("notificationclick")!({ notification: { ...notification!, close: () => {} }, waitUntil });
    await Promise.all(work);
    expect(opened).toEqual([`/?host=${room}&open=device%7Cpane`]);
  }
});
