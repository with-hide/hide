// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterAll, afterEach, expect, it, vi } from "vitest";
import { createActions } from "../../actions";
import { clientI18n } from "../../i18n/translator";
import type { DeskItem, Mission, SnapshotRest } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { MissionAnswerLine } from "../conversation/mission-answer-line";
import { TooltipProvider } from "../ui/tooltip";
import { useThreadMission } from "./thread-mission";
import { blankMission } from "../../blankRows";

// The take-over button's module chain loads xterm; answer its canvas probe at the browser boundary before it imports.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

// with-hide/hide issue 3802 and its approved drawing ① ②: the mission a thread's
// session conducts asks in the thread, over its box; a choice pressed there is
// the operator's own answer, sent to the mission and never to the bot, the
// card goes and the answer stands as the conversation's newest line until the
// core's own item for it (mission-149) takes its place, the line saying where
// the answer is while the mission holds it; `직접 답하기` answers in words; the
// mission's end leaves its completion card.

const roots: Root[] = [];

afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  await clientI18n.changeLanguage("en");
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

function mission(extra: Partial<Mission> = {}): Mission {
  return { ...blankMission(), id: "mission-140", title: "Reports", workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { thread: { thread: 7 }, pane_id: "hide:thread:7", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra };
}

const LONG = "에이전트가 연 파일만 보여 주고, 같은 폴더의 다른 파일은 운영자가 직접 열 때까지 감춰 두는 쪽으로 정해 주세요";
const asking = mission({
  decision: "바깥 파일을 어디까지 보여 줄까요?",
  question: { key: 3, why: null, options: [LONG, "같은 폴더까지"], recommend: 1, node: null, asked_at_unix_ms: Date.now() },
  asks: [{ kind: "decision", since_unix_ms: Date.now() }],
});

type AnswerItem = Extract<DeskItem, { kind: "mission_answer" }>;
function answerItem(extra: Partial<AnswerItem> = {}): AnswerItem {
  return { kind: "mission_answer", id: 9, mission: "mission-140", question: "바깥 파일을 어디까지 보여 줄까요?", answer: LONG, option: 1, key: 3, at_ms: 1, ...extra };
}

/** The hook's card and foot, and each answer line of the conversation drawn by the conversation's own part with the hook's look. */
function Harness({ actions, asking = ["mission-140"], made = ["mission-140"], items = [] }: { actions: ReturnType<typeof createActions>; asking?: string[]; made?: string[]; items?: AnswerItem[] }) {
  const { ask, foot, missionAnswer } = useThreadMission(7, asking, made, items, actions);
  return (
    <TooltipProvider>
      <div data-ask="">{ask}</div>
      <div data-items="">{items.map((item) => <MissionAnswerLine key={item.id} answer={item} look={missionAnswer(item)} />)}</div>
      <div data-foot="">{foot}</div>
    </TooltipProvider>
  );
}

async function mount(one: Mission | Mission[], lists: { asking?: string[]; made?: string[]; items?: AnswerItem[] } = {}): Promise<{ sent: unknown[]; host: HTMLElement; root: Root; actions: ReturnType<typeof createActions> }> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  useShellStore.setState({ rest: { missions: { items: Array.isArray(one) ? one : [one] } } as unknown as SnapshotRest, connection: "live" });
  const sent: unknown[] = [];
  const actions = createActions((event) => sent.push(event));
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(<Harness actions={actions} {...lists} />));
  return { sent, host, root, actions };
}

it("asks the mission's question over the box, and a pressed choice is the operator's answer to the mission", async () => {
  const { sent, host } = await mount(asking);
  const card = host.querySelector("[data-thread-mission-ask='mission-140']")!;
  expect(card.querySelector("[data-thread-mission-open]")?.textContent).toBe("M140 · 바깥 파일을 어디까지 보여 줄까요?");
  expect(card.querySelector("[data-thread-mission-recommended]")?.textContent).toContain("추천");
  expect(card.querySelector("[data-thread-mission-option='1']")?.textContent).toContain(LONG);

  await act(async () => (card.querySelector("[data-thread-mission-option='1']") as HTMLButtonElement).click());
  expect(sent).toEqual([{ schema_version: 2, kind: "mission_answer", payload: { mission: "mission-140", key: 3, option: 1 } }]);
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  // The pressed answer has no delivery state, even before the thread page updates.
  const pending = host.querySelector("[data-thread-mission-pending='mission-140'] [data-mission-answer-state='settled']")!;
  expect(pending.textContent).toContain("M140 물음:");
  expect(pending.textContent).toContain("바깥 파일을 어디까지 보여 줄까요?");
  expect(pending.textContent).toContain(`→ 나: ${LONG}`);
});

it("draws the answer once, on the core's item, without delivery controls while the thread holds it", async () => {
  const kept = { ...asking, answer: { key: 3, text: LONG, option: 1 } };
  // The mission kept the answer before the thread's page brought its item: the line stands at the foot until it comes.
  const { host, root, actions } = await mount(kept);
  expect(host.querySelector("[data-thread-mission-pending='mission-140'] [data-mission-answer-state='settled']")).not.toBeNull();
  await act(async () => root.render(<Harness actions={actions} items={[answerItem()]} />));
  expect(host.querySelector("[data-thread-mission-pending]")).toBeNull();
  const line = host.querySelector("[data-items] [data-mission-answer='mission-140']")!;
  expect(line.getAttribute("data-mission-answer-state")).toBe("settled");
  expect(line.textContent).toContain("지도에서 보기");
  expect(line.querySelector("[data-mission-answer-sent]")).toBeNull();
});

it("offers 다시 보내기 on the answer's line while its delivery is unconfirmed, and sends the mission's resend", async () => {
  const unconfirmed = { ...asking, conductor: { ...asking.conductor, thread: undefined }, answer: { key: 3, text: LONG, option: 1, state: "unconfirmed" as const } };
  const { sent, host } = await mount(unconfirmed, { items: [answerItem()] });
  const line = host.querySelector("[data-items] [data-mission-answer='mission-140']")!;
  expect(line.textContent).toContain("전달 확인 안 됨");
  await act(async () => (line.querySelector("[data-mission-answer-resend]") as HTMLButtonElement).click());
  expect(sent).toEqual([{ schema_version: 2, kind: "mission_answer", payload: { mission: "mission-140", key: 3, resend: true } }]);
  expect(host.querySelector("[data-items] [data-mission-answer='mission-140']")?.getAttribute("data-mission-answer-state")).toBe("sending");
});

it.each(["resend", "now"] as const)("reports a refused %s on the pressed pane answer only, until a successful retry", async (action) => {
  const delivery = action === "resend" ? { state: "unconfirmed" as const } : { state: "waiting" as const, hold: "typing" as const };
  const pane = { ...asking, conductor: { ...asking.conductor, thread: undefined }, answer: { key: 3, text: LONG, option: 1, ...delivery } };
  const items = [answerItem({ id: 8, key: 2 }), answerItem()];
  const { host, root, actions } = await mount(pane, { items });
  const presses: unknown[] = [];
  const refused = createActions((event) => { presses.push(event); return false; });
  await act(async () => root.render(<Harness actions={refused} items={items} />));
  const [previous, current] = host.querySelectorAll("[data-mission-answer]");
  const press = () => act(async () => current!.querySelector<HTMLButtonElement>(`[data-mission-answer-${action}]`)!.click());
  await press();
  expect(presses).toMatchObject([{ kind: "mission_answer", payload: { key: 3, [action]: true } }]);
  expect(current!.querySelector("[role=alert]")?.textContent).toContain("보내지 못함");
  expect(previous!.querySelector("[role=alert]")).toBeNull();
  await act(async () => root.render(<Harness actions={actions} items={items} />));
  await press();
  expect(current!.querySelector("[role=alert]")).toBeNull();
});

it("opens the mission's map at the question's node when the answer's line is pressed", async () => {
  const settled = mission({ nodes: [{ key: "rail", title: "목록 열" } as unknown as Mission["nodes"][number]] });
  const { host } = await mount(settled, { asking: [], items: [answerItem({ node: "rail" })] });
  const line = host.querySelector("[data-items] [data-mission-answer='mission-140']")!;
  expect(line.getAttribute("data-mission-answer-state")).toBe("settled");
  await act(async () => (line.querySelector("[data-mission-answer-open]") as HTMLButtonElement).click());
  expect(useUiStore.getState().missionPick).toEqual({ mission: "mission-140", node: "rail" });
});

it.each([{ options: [] }, { options: ["계속 진행", "고칠 점 있음"] }])("offers the field at once and submits text as a written answer ($options)", async ({ options }) => {
  const { sent, host } = await mount({ ...asking, question: { ...asking.question!, options } });
  const field = host.querySelector("[data-mission-answer-input]") as HTMLInputElement;
  await act(async () => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    set.call(field, "  둘 다 아니고 폴더 하나만  ");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
  expect(sent).toEqual([{ schema_version: 2, kind: "mission_answer", payload: { mission: "mission-140", key: 3, text: "둘 다 아니고 폴더 하나만" } }]);
});

it("leaves the completion card when the mission ends, with its report and pull requests", async () => {
  const node = (key: string, pr: number, state: "merged" | "mergeable") => ({ key, title: key, kind: "change", depends_on: [], status: "done", pr, pr_state: state, prs: [{ number: pr, state, url: null }] }) as unknown as Mission["nodes"][number];
  // Delivered and done: the mission forgot the answer (`settle_answered`); the conversation's item for it stands alone.
  const { sent, host } = await mount(mission({ status: "done", nodes: [node("a", 11, "merged"), node("b", 12, "mergeable")], answer: null }), { items: [answerItem({ answer: "같은 폴더까지" })] });
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  const end = host.querySelector("[data-thread-mission-end='done']")!;
  expect(end.textContent).toContain("미션 완료 · 2/2");
  expect(end.textContent).toContain("머지를 기다리는 PR이 1개 있어요");
  expect(end.querySelector("[data-thread-mission-pulls='2']")).not.toBeNull();
  expect(host.querySelector("[data-items] [data-mission-answer-state='settled']")?.textContent).toContain("같은 폴더까지");
  expect(host.querySelector("[data-thread-mission-pending]")).toBeNull();
  await act(async () => (end.querySelector("[data-thread-mission-report]") as HTMLButtonElement).click());
  expect(sent.length).toBeGreaterThan(0);
});

it("shows a press only on the mission it was made on, never on the next one in the slot", async () => {
  // Review R4: A pressed, then A takes its question down and B asks with the same key: B's card stands, A's answer is not B's.
  const a = { ...asking, id: "mission-1" };
  const b = { ...asking, id: "mission-2", decision: "다른 질문인가요?" };
  const { host, root, actions } = await mount([a, b], { asking: ["mission-1", "mission-2"], made: ["mission-1", "mission-2"] });
  await act(async () => (host.querySelector("[data-thread-mission-option='2']") as HTMLButtonElement).click());
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  const settled = { ...a, decision: null, question: null, asks: [] };
  await act(async () => {
    useShellStore.setState({ rest: { missions: { items: [settled, b] } } as unknown as SnapshotRest });
    root.render(<Harness actions={actions} asking={["mission-2"]} made={["mission-1", "mission-2"]} />);
  });
  expect(host.querySelector("[data-thread-mission-ask='mission-2']")?.textContent).toContain("다른 질문인가요?");
  expect(host.querySelector("[data-thread-mission-pending]")).toBeNull();
});

it("keeps a finished mission's completion card while another mission runs in the thread", async () => {
  const done = mission({ id: "mission-1", status: "done", closed_at_unix_ms: 2 });
  const { host } = await mount([done, { ...asking, id: "mission-2" }], { asking: ["mission-2"], made: ["mission-1", "mission-2"] });
  expect(host.querySelector("[data-thread-mission-ask='mission-2']")).not.toBeNull();
  expect(host.querySelector("[data-thread-mission-end='done'][data-thread-mission-id='mission-1']")).not.toBeNull();
});

it("leaves another Conductor's decision and takeover off this thread, even if the old chip still asks", async () => {
  const pane = { ...asking, conductor: { ...asking.conductor, thread: undefined } };
  const other = { ...asking, id: "mission-2", conductor: { ...asking.conductor, thread: { thread: 8 } } };
  const { host } = await mount([pane, other], { asking: [pane.id, other.id], made: [pane.id, other.id] });
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
});

it.each(([
  ["en", "Put away", "Put all away"], ["ko", "치우기", "모두 치우기"],
  ["zh-CN", "收起", "全部收起"], ["ja", "片付ける", "すべて片付ける"],
] as const).flatMap(([language, single, all]) => [
  { language, what: "a decision", one: asking, word: single },
  { language, what: "a raise alone", one: mission({ asks: [{ kind: "takeover", since_unix_ms: 1 }] }), word: single },
  { language, what: "two asks", one: { ...asking, conductor_letters: { count: 2, reason: "draft" as const, since_unix_ms: 1 }, asks: [...asking.asks!, { kind: "letters" as const, since_unix_ms: 1 }] }, word: all },
]))("puts $what away from the card's head in $language, and leaves when the core stops listing it", async ({ language, one, word }) => {
  const { sent, host, root, actions } = await mount(one);
  await act(async () => { await clientI18n.changeLanguage(language); });
  const put = host.querySelector<HTMLButtonElement>("[data-thread-mission-ask] [data-mission-put-away]")!;
  expect(host.querySelectorAll("[data-mission-put-away]")).toHaveLength(1);
  expect(put.textContent).toBe(word);
  expect(put.parentElement?.querySelector("[data-thread-mission-open]")).not.toBeNull();
  await act(async () => put.click());
  expect(sent).toEqual([{ schema_version: 2, kind: "mission_put_away", payload: { mission: "mission-140" } }]);
  // The mission still asks, on its map; a newer ask puts it back into what the thread's missions ask.
  await act(async () => root.render(<Harness actions={actions} asking={[]} />));
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  await act(async () => root.render(<Harness actions={actions} />));
  expect(host.querySelector("[data-thread-mission-ask]")).not.toBeNull();
});

it("reports a dropped press on the question without claiming an answer", async () => {
  const { host, root } = await mount(asking);
  await act(async () => root.render(<Harness actions={createActions(() => false)} />));
  await act(async () => host.querySelector<HTMLButtonElement>("[data-thread-mission-option]")!.click());
  expect(host.querySelector("[data-thread-mission-ask] [role=alert]")?.textContent).toBeTruthy();
  expect(host.querySelector("[data-thread-mission-pending]")).toBeNull();
});

it("keeps a finished mission's report and pull requests past the head's eight chips", async () => {
  // Review round 1, R3: one finished and eight open; the head's chips keep the eight open, the thread still ends the first.
  const node = { key: "a", title: "a", kind: "change", depends_on: [], status: "done", pr: 11, pr_state: "mergeable", prs: [{ number: 11, state: "mergeable", url: null }] } as unknown as Mission["nodes"][number];
  const done = mission({ id: "mission-1", status: "done", closed_at_unix_ms: 2, nodes: [node] });
  const open = Array.from({ length: 8 }, (_, index) => mission({ id: `mission-${index + 2}` }));
  const { host } = await mount([done, ...open], { asking: [], made: ["mission-1", ...open.map((one) => one.id)] });
  const end = host.querySelector("[data-thread-mission-end='done'][data-thread-mission-id='mission-1']");
  expect(end?.querySelector("[data-thread-mission-report]")).not.toBeNull();
  expect(end?.querySelector("[data-thread-mission-pulls='1']")).not.toBeNull();
});

it("lists the files and pages the question shows, and a press opens one beside the thread without leaving it", async () => {
  // Operator decision 2026-12-09: the mission screen's own list, and a press in the thread names the thread, open or closed.
  const view = (kind: "file" | "browser", label: string, closed = false) => ({ device_id: "mac", checkout_path: "/repo", display_id: `d-${label}`, view: `t-${label}`, kind, label, by: "conductor" as const, closed });
  const shown = { ...asking, decision_views: [view("file", "plan.md"), view("browser", "screens", true)] };
  const { sent, host } = await mount(shown);
  const rows = [...host.querySelectorAll("[data-thread-mission-ask='mission-140'] [data-mission-banner-view]")] as HTMLButtonElement[];
  expect(rows.map((row) => row.getAttribute("data-mission-banner-view"))).toEqual(["d-plan.md", "d-screens"]);
  expect(rows[1]!.getAttribute("data-linked-view-state")).toBe("closed");
  const screen = useUiStore.getState().screen;

  for (const row of rows) await act(async () => row.click());
  expect(sent).toEqual([
    { schema_version: 2, kind: "mission_view_reopen", payload: { mission: "mission-140", key: 3, view: "t-plan.md", thread: 7 } },
    { schema_version: 2, kind: "mission_view_reopen", payload: { mission: "mission-140", key: 3, view: "t-screens", thread: 7 } },
  ]);
  expect(useUiStore.getState().deskRoom.left).toEqual({ session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" });
  expect(useUiStore.getState().screen).toEqual(screen);
});

// mission-144 E1, E5: the mission a thread's session conducts holds its safety net in the thread as the map's 내 차례 draws it,
// `Conductor에게 다시 맡기기` and a held row's `⋯`, and a press there is the map's one `mission_attention` event.
it("holds the mission's safety net in the thread as the map draws it, and its hand-back is the map's one event", async () => {
  const since = Date.now() - 43 * 60_000;
  const net = mission({
    nodes: [{ key: "screen", title: "화면", status: "working" } as unknown as Mission["nodes"][number]],
    safety_net: { conductor_present: true, since_unix_ms: since, nodes: [{ key: "screen", title: "화면", reason: "warning_stopped", pr: null, since_unix_ms: since, choices: ["resume", "drop"] }], choices: ["hand_back"], parent_told: { agent_id: "t", name: "#86", thread: 86, told_at_unix_ms: since } },
    asks: [{ kind: "safety_net", since_unix_ms: since }],
  });
  const { sent, host } = await mount(net);
  const card = host.querySelector("[data-thread-mission-ask='mission-140'] [data-mission-turn-item='safety_net']")!;
  expect(card.textContent).toContain("봇 스레드 #86에서 먼저 받았지만 풀리지 않았어요");
  expect(card.querySelector("[data-mission-conversation]")).toBeNull();
  expect(card.querySelector("[data-mission-held-more='screen']")).not.toBeNull();
  await act(async () => (card.querySelector("[data-mission-net-choice='hand_back']") as HTMLButtonElement).click());
  expect(sent).toEqual([{ schema_version: 2, kind: "mission_attention", payload: { mission: "mission-140", node: "", action: "hand_back", since_unix_ms: since } }]);
});

// A former Conductor's safety net belongs on the map alone (B13).
it("keeps a pane's takeover and safety net off the thread's card", async () => {
  const gone = mission({
    conductor: { pane_id: "p1", name: "conductor", agent_kind: "claude", session: null, present: false, takes_answers: false },
    safety_net: { conductor_present: false, since_unix_ms: 1, nodes: [] },
    asks: [{ kind: "takeover", since_unix_ms: 1 }],
  });
  const { host } = await mount(gone);
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
});

it("shows just the remaining pulls in landing order on a merge wait, each opening its own card", async () => {
  const node = (key: string, prs: number[], remaining?: number[]) => ({
    key, title: key, kind: "change", depends_on: [], status: "done", pr: prs.at(-1), pr_state: "mergeable",
    prs: prs.map((number) => ({ number, state: number === 10 ? "merged" : "mergeable", url: null })),
    merge: remaining && { state: "due", prs: remaining },
  }) as unknown as Mission["nodes"][number];
  const { host, actions } = await mount(mission({
    status: "merge_wait", landing_order: ["b", "a", "c"], asks: [],
    nodes: [node("a", [10, 11]), node("b", [12, 13, 14], [12, 14]), node("c", [15], []), node("d", [16])],
  }));
  const open = vi.spyOn(actions, "openPrCard").mockImplementation(() => {});
  const end = host.querySelector("[data-thread-mission-end='merge_wait']")!;
  expect(end).not.toBeNull();
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  const pulls = [...end.querySelectorAll<HTMLButtonElement>("[data-thread-mission-pull]")];
  expect(pulls.map((pull) => pull.textContent)).toEqual(["#12", "#14", "#11"]);
  await act(async () => pulls[1]!.click());
  expect(open).toHaveBeenCalledWith("w", 14);
});

// PRD mission-multi-repo D-18: two repositories' #12 held on one merge wait are two buttons, each opening in its own
// repository's project, by the pulls the core holds with their repositories.
it("holds two repositories' #12 apart on a merge wait, each opening in its own repository's project", async () => {
  const node = (key: string, repo: string) => ({
    key, title: key, kind: "change", depends_on: [], status: "done", pr: 12, pr_state: "mergeable", repos: [{ key: repo }],
    prs: [{ number: 12, repo, state: "mergeable", url: null }],
    merge: { state: "due", prs: [12], pulls: [{ repo, number: 12 }] },
  }) as unknown as Mission["nodes"][number];
  const repos = [{ key: "repo", label: "repo", root: "/repo", git: true, workspace_id: "w", worked: true }, { key: "fe-a", label: "fe-a", root: "/repo/fe-a", git: true, workspace_id: "w-fe", worked: true }];
  const { host, actions } = await mount(mission({ status: "merge_wait", landing_order: ["api", "login"], asks: [], repos, nodes: [node("api", "repo"), node("login", "fe-a")] }));
  const open = vi.spyOn(actions, "openPrCard").mockImplementation(() => {});
  const pulls = [...host.querySelectorAll<HTMLButtonElement>("[data-thread-mission-end='merge_wait'] [data-thread-mission-pull]")];
  expect(pulls.map((pull) => pull.textContent)).toEqual(["#12", "#12"]);
  await act(async () => pulls[1]!.click());
  expect(open).toHaveBeenLastCalledWith("w-fe", 12);
  await act(async () => pulls[0]!.click());
  expect(open).toHaveBeenLastCalledWith("w", 12);
});

it.each([{ stale: true }, { answer_failed: "send_failed" as const }])("restores the card and tells a failed press there ($stale, $answer_failed)", async (failure) => {
  const { host } = await mount(asking);
  await act(async () => host.querySelector<HTMLButtonElement>("[data-thread-mission-option]")!.click());
  expect(host.querySelector("[data-thread-mission-pending]")).not.toBeNull();
  await act(async () => {
    useShellStore.setState({ rest: { missions: { items: [{ ...asking, ...failure }] } } as unknown as SnapshotRest });
  });
  expect(host.querySelector("[data-thread-mission-pending]")).toBeNull();
  expect(host.querySelector("[data-thread-mission-ask] [role=alert]")?.textContent).toBeTruthy();
  expect(host.querySelector<HTMLInputElement>("[data-mission-answer-input]")?.disabled).toBe("stale" in failure);
});
