// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { HostPicker } from "./HostPicker";
import type { PhoneDevice } from "./protocol";
import { patch, usePhone } from "./store";

afterEach(() => { patch({ devices: [], connected: false, demo: false }); vi.unstubAllGlobals(); });

async function drawn(node: React.ReactNode): Promise<{ container: HTMLElement; end: () => Promise<void> }> {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const container = document.body.appendChild(document.createElement("div"));
  const root = createRoot(container);
  await act(async () => root.render(node));
  return { container, end: async () => { await act(async () => root.unmount()); container.remove(); } };
}

// The head is the computer's name without `.local` and nothing else, while its accessible name keeps the full `name + devices` that a
// screen reader and a test press it by, and its description says whether it is connected.
it("draws the computer's name alone in the head, whatever it reaches and however it is connected", async () => {
  const devices: PhoneDevice[] = [
    { device_id: "local", label: null, local: true, connected: true, needs_you: 1, working: 0 },
    { device_id: "mini", label: "Mac mini", connected: true, needs_you: 0, working: 0, link: "ssh" },
    { device_id: "window", label: "window", connected: false, needs_you: 0, working: 0, link: "ssh" },
  ];
  patch({ devices, connected: true, demo: false });
  const { container, end } = await drawn(<HostPicker name="hoyeonui-MacBookPro.local" />);
  try {
    const head = container.querySelector<HTMLElement>("[data-phone-host-picker]")!;
    const said = () => document.getElementById(head.getAttribute("aria-describedby")!)?.textContent;
    expect(head.getAttribute("aria-label")).toBe("hoyeonui-MacBookPro.local + Mac mini");
    expect(head.textContent).toBe("hoyeonui-MacBookPro");
    expect(said()).toBe("Connected");
    await act(async () => patch({ connected: false, away: "reconnecting" }));
    expect(head.textContent).toBe("hoyeonui-MacBookPro");
    expect(said()).toBe("Not connected");
  } finally {
    await end();
  }
});

// H3: the demo's sheet ends with Settings too, which nothing else opens.
it.each([["a computer's", false], ["the demo's", true]])("opens Settings from the foot of %s device sheet, which goes down", async (_, demo) => {
  patch({ connected: true, demo, settingsOpen: false });
  const { container, end } = await drawn(<HostPicker name="Mac" />);
  try {
    await act(async () => container.querySelector<HTMLElement>("[data-phone-host-picker]")!.click());
    const open = () => document.querySelector<HTMLElement>('[data-phone-device-sheet][data-state="open"]');
    const presses = [...open()!.querySelectorAll<HTMLElement>("[data-slot=sheet-body] button")];
    expect(presses.at(-1)!.getAttribute("data-phone-settings-open")).toBe("true");
    await act(async () => presses.at(-1)!.click());
    expect(usePhone.getState().settingsOpen).toBe(true);
    expect(open()).toBeNull();
  } finally {
    patch({ settingsOpen: false });
    await end();
  }
});
