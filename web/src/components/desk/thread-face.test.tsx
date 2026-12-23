// @vitest-environment jsdom
import { act, useContext } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { Automation } from "../../snapshot";
import { useShellStore } from "../../store";
import { ThreadAutos } from "./thread-face";

// Two threads an automation keeps, on one screen: each row reads its own automation from the store, and neither row's read
// redraws the other (round 3, S15; the candidate's room never drew once a 반복 and a 한 번 thread stood side by side).

const roots: Root[] = [];
afterEach(async () => {
  await act(async () => roots.splice(0).forEach((root) => root.unmount()));
  document.body.innerHTML = "";
  useShellStore.setState({ automations: null });
  vi.restoreAllMocks();
});

const automation = (id: string, thread: number, schedule: Automation["schedule"], next: number): Automation => ({
  id, name: id, task: "할 일", schedule, reads_as: schedule, next_run_at_unix_ms: next, agent: { kind: "claude" },
  folder: { path: `/auto/${id}`, default: true, worktree: false }, running: false, done: false, unseen: 0, records: [],
  thread: { number: thread, bot: "hide", state: "done" },
} as Automation);

function Mark({ thread }: { thread: number }) {
  const auto = useContext(ThreadAutos).useAuto(thread);
  return <span data-mark={thread}>{auto ? `${auto.kind}:${auto.next}` : "none"}</span>;
}

it("draws two marked threads side by side, each with its own mark", async () => {
  const error = vi.spyOn(console, "error").mockImplementation(() => {});
  useShellStore.setState({ automations: { unseen: 0, items: [
    automation("daily", 1, { kind: "daily", time: "09:00" }, 1_000),
    automation("call", 2, { kind: "once", date: "2026-12-19", time: "10:00" }, 2_000),
  ] } } as never);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  roots.push(root);
  await act(async () => root.render(<><Mark thread={1} /><Mark thread={2} /><Mark thread={3} /></>));
  expect([...host.querySelectorAll("[data-mark]")].map((one) => one.textContent)).toEqual(["repeat:1000", "clock:2000", "none"]);
  expect(error.mock.calls.flat().map(String).filter((said) => /Maximum update depth|getSnapshot should be cached/.test(said))).toEqual([]);
});
