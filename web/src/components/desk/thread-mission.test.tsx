// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../../actions";
import { clientI18n } from "../../i18n/translator";
import type { Mission, SnapshotRest } from "../../snapshot";
import { useShellStore } from "../../store";
import { TooltipProvider } from "../ui/tooltip";
import { useThreadMission } from "./thread-mission";

// with-hide/hide issue 3802 and its approved drawing ① ②: the mission a thread's
// session conducts asks in the thread, over its box; a choice pressed there is
// the operator's own answer, sent to the mission and never to the bot, the
// card goes and the answer stands at the conversation's foot; `직접 답하기`
// answers in words; the mission's end leaves its completion card.

const roots: Root[] = [];

afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  await clientI18n.changeLanguage("en");
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

function mission(extra: Partial<Mission> = {}): Mission {
  return { id: "mission-140", title: "Reports", workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "p1", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra };
}

const LONG = "에이전트가 연 파일만 보여 주고, 같은 폴더의 다른 파일은 운영자가 직접 열 때까지 감춰 두는 쪽으로 정해 주세요";
const asking = mission({
  decision: "바깥 파일을 어디까지 보여 줄까요?",
  question: { key: 3, why: null, options: [LONG, "같은 폴더까지"], recommend: 1, node: null, asked_at_unix_ms: Date.now() },
  asks: [{ kind: "decision", since_unix_ms: Date.now() }],
});

function Harness({ actions }: { actions: ReturnType<typeof createActions> }) {
  const { ask, foot } = useThreadMission(["mission-140"], actions);
  return <TooltipProvider><div data-ask="">{ask}</div><div data-foot="">{foot}</div></TooltipProvider>;
}

async function mount(one: Mission): Promise<{ sent: unknown[]; host: HTMLElement }> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  await clientI18n.changeLanguage("ko");
  useShellStore.setState({ rest: { missions: { items: [one] } } as unknown as SnapshotRest, connection: "live" });
  const sent: unknown[] = [];
  const actions = createActions((event) => sent.push(event));
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(<Harness actions={actions} />));
  return { sent, host };
}

it("asks the mission's question over the box, and a pressed choice is the operator's answer to the mission", async () => {
  const { sent, host } = await mount(asking);
  const card = host.querySelector("[data-thread-mission-ask='mission-140']")!;
  expect(card.textContent).toContain("미션이 묻는 것");
  expect(card.textContent).toContain("M140");
  expect(card.querySelector("[data-thread-mission-recommended]")?.textContent).toContain("추천");
  expect(card.querySelector("[data-thread-mission-option='1']")?.textContent).toContain(LONG);

  await act(async () => (card.querySelector("[data-thread-mission-option='1']") as HTMLButtonElement).click());
  expect(sent).toEqual([{ schema_version: 2, kind: "mission_answer", payload: { mission: "mission-140", key: 3, option: 1 } }]);
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  const answered = host.querySelector("[data-thread-mission-answered]")!;
  expect(answered.textContent).toContain("미션에 답함");
  expect(answered.textContent).toContain(LONG);
});

it("answers in words from the card's own field", async () => {
  const { sent, host } = await mount(asking);
  await act(async () => (host.querySelector("[data-thread-mission-write]") as HTMLButtonElement).click());
  const field = host.querySelector("[data-thread-mission-input]") as HTMLInputElement;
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
  const { sent, host } = await mount(mission({ status: "done", nodes: [node("a", 11, "merged"), node("b", 12, "mergeable")], answer: { key: 3, text: "같은 폴더까지", option: 2, state: "waiting" } }));
  expect(host.querySelector("[data-thread-mission-ask]")).toBeNull();
  const end = host.querySelector("[data-thread-mission-end='done']")!;
  expect(end.textContent).toContain("미션 완료 · 2/2");
  expect(end.textContent).toContain("머지를 기다리는 PR이 1개 있어요");
  expect(end.querySelector("[data-thread-mission-pulls='2']")).not.toBeNull();
  expect(host.querySelector("[data-thread-mission-answered='settled']")?.textContent).toContain("같은 폴더까지");
  await act(async () => (end.querySelector("[data-thread-mission-report]") as HTMLButtonElement).click());
  expect(sent.length).toBeGreaterThan(0);
});
