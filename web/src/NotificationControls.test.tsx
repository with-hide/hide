// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions, type Actions } from "./actions";
import { NotificationRows, useNotificationControl } from "./NotificationControls";
import type { NotificationPermission } from "./host";
import { useShellStore } from "./store";
import type { DispatchFn } from "./ws";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
afterEach(() => { document.body.innerHTML = ""; delete window.hideHost; });

function Probe({ actions, permission }: { actions: Actions; permission: NotificationPermission }) {
  const control = useNotificationControl(actions, "settings", permission);
  return control && <NotificationRows control={control} />;
}

it("keeps one switch for 내 차례, with no Done switch, shows the permission/test row while it is on, and sends one event per toggle", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const notify = vi.fn();
  window.hideHost = { kind: "electron", platform: "darwin", notify } as never;
  const saved = useShellStore.getState();
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  // A snapshot from a core before mission-126 may still carry the Done switch; it changes nothing.
  const preferences = (needsYou: boolean, done = false) => useShellStore.setState({ rest: { ui_state: { desktop_notifications: needsYou, desktop_notifications_done: done } } } as never);
  const needsYou = () => document.querySelector<HTMLButtonElement>("[data-notification-switch]")!;
  try {
    for (const [needs, done] of [[false, false], [true, false], [false, true]] as const) {
      await act(async () => { preferences(needs, done); root.render(<Probe actions={actions} permission="granted" />); });
      expect(needsYou().getAttribute("aria-checked")).toBe(String(needs));
      expect(document.querySelector("[data-notification-done-switch]")).toBeNull();
      expect(document.querySelector("[data-notification-test]") !== null).toBe(needs);
    }
    await act(async () => { preferences(false); });
    await act(async () => { needsYou().click(); });
    expect(events).toEqual([{ schema_version: 2, kind: "desktop_notifications_set", payload: { enabled: true } }]);
    expect(notify).toHaveBeenCalledTimes(1);
    await act(async () => { preferences(true); root.render(<Probe actions={actions} permission="denied" />); });
    expect(document.querySelector("[data-notification-open-settings]")).not.toBeNull();
    await act(async () => { root.render(<Probe actions={actions} permission="no_service" />); });
    expect(needsYou().disabled).toBe(true);
    expect(needsYou().getAttribute("aria-checked")).toBe("false");
    expect(document.querySelector("[data-notification-test]")).toBeNull();
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(saved, true);
  }
});
