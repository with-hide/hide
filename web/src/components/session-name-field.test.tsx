// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { clientI18n } from "../i18n/translator";
import type { SnapshotRest, WorkSession } from "../snapshot";
import { useShellStore } from "../store";
import type { DispatchFn } from "../ws";
import { SessionNameField } from "./session-name-field";
import { TooltipProvider } from "./ui/tooltip";

// A session's name field as docs/ui-behavior/sidebar.md and agent-panes.md
// describe it: Enter sends one rename, the core's answer closes the field or
// keeps it with the failure line, and Escape leaves the name as it was.
const SESSION: WorkSession = { device_id: "local", agent: "claude", session_id: "native-1" };

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

afterEach(async () => {
  await clientI18n.changeLanguage("en");
  useShellStore.setState({ rest: null });
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

async function field(onDone: () => void) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><SessionNameField session={SESSION} name="자동 제목" onRename={actions.renameSession} onDone={onDone} /></TooltipProvider>));
  const input = container.querySelector<HTMLInputElement>("[data-session-renaming]")!;
  const type = (value: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const press = (key: string) => act(async () => { input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });
  const answer = (phase: "succeeded" | "failed") => act(async () => {
    const request = (events.at(-1)!.payload as { request_id: string }).request_id;
    useShellStore.setState({ rest: { status: { session_rename: { request_id: request, phase } } } as unknown as SnapshotRest });
  });
  return { input, events, type, press, answer, unmount: () => act(async () => root.unmount()) };
}

it("sends one rename on Enter, keeps the words with the failure line, and closes once the core saved it", async () => {
  const onDone = vi.fn();
  const view = await field(onDone);
  try {
    expect(view.input.value).toBe("자동 제목");
    expect(view.input.getAttribute("aria-label")).toBe("Session name");
    await view.type("결제 버그 고치기");
    await view.press("Enter");
    await view.press("Enter");
    expect(view.events).toEqual([{ schema_version: 2, kind: "session_rename", payload: { request_id: expect.any(String), session: SESSION, name: "결제 버그 고치기" } }]);
    await view.answer("failed");
    expect(view.input.value).toBe("결제 버그 고치기");
    expect(view.input.getAttribute("aria-invalid")).toBe("true");
    expect(document.body.textContent).toContain("The name could not be saved · Retry");
    expect(onDone).not.toHaveBeenCalled();
    await view.press("Enter");
    expect(view.events).toHaveLength(2);
    await view.answer("succeeded");
    expect(onDone).toHaveBeenCalledTimes(1);
  } finally {
    await view.unmount();
  }
});

it("leaves the name as it was on Escape", async () => {
  const onDone = vi.fn();
  const view = await field(onDone);
  try {
    await view.type("안 쓸 이름");
    await view.press("Escape");
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(view.events).toEqual([]);
  } finally {
    await view.unmount();
  }
});

it("closes without a rename on Enter when the name is the one it opened with", async () => {
  const onDone = vi.fn();
  const view = await field(onDone);
  try {
    await view.type(" 자동 제목 ");
    await view.press("Enter");
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(view.events).toEqual([]);
  } finally {
    await view.unmount();
  }
});
