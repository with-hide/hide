// @vitest-environment jsdom
// Settings › Devices' phone group (operator review 2026-11-23; UI_BEHAVIOR.md,
// Settings › Devices' phones): a phone is one more device, Add device › 폰 is
// the one way to pair one, and a paired machine's view of this one draws the
// same group.
import { StrictMode, act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "../actions";
import { TooltipProvider } from "../components/ui/tooltip";
import type { MobileState, PhoneRow } from "../mobileSettings";
import { NOTHING_UNDER_WAY } from "../pairing";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import type { DispatchFn } from "../ws";
import { DevicesTab } from "./DevicesTab";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

const phone = (over: Partial<PhoneRow> = {}): PhoneRow => ({ id: "p1", name: "iPhone", last_seen_ms: 0, connected: true, road: "relay", notifications: "on", revoke_at_ms: 7 * 86_400_000, ...over });

function frame(over: Partial<MobileState> = {}): MobileState {
  return {
    relay: { state: "connected" },
    url: "https://app.withhide.dev/",
    qr: null,
    code_expires_at_ms: null,
    phones: [phone()],
    max_phones: 4,
    push_mode: "app_closed",
    now_ms: 0,
    ...over,
  };
}

afterEach(() => {
  document.body.innerHTML = "";
  vi.useRealTimers();
});

const LOCAL = { agent_scope: { kind: "none" }, id: "local", label: null, kind: "local", state: "local", message: null, ssh_alias: null, agent_count: 0, test: null };

/** `own`: this machine's own window, which hided sends the `pairing` frame; a paired machine's view of this one gets none. */
async function mount(mobile: MobileState | null, own = true, strict = false) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} unobserve() {} });
  vi.useFakeTimers({ toFake: ["Date"] });
  // jsdom lays nothing out, so it has no scrolling.
  Element.prototype.scrollIntoView = () => undefined;
  vi.setSystemTime(0);
  const events: Parameters<DispatchFn>[0][] = [];
  const actions = createActions((event) => { events.push(event); return true; });
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const saved = useShellStore.getState();
  await act(async () => {
    useShellStore.setState({ connection: "live", mobile, pairing: own ? NOTHING_UNDER_WAY : null, rest: { navigator: { focused_device_id: "local", devices: [LOCAL], peers: [] }, status: { remote: [] }, ui_state: {} } } as never);
    const tab = <TooltipProvider><DevicesTab actions={actions} /></TooltipProvider>;
    root.render(strict ? <StrictMode>{tab}</StrictMode> : tab);
  });
  const q = (selector: string) => document.body.querySelector(selector) as HTMLElement | null;
  const press = async (selector: string) => { await act(async () => { q(selector)?.click(); }); };
  const set = async (next: Partial<MobileState>) => { await act(async () => { useShellStore.setState({ mobile: { ...useShellStore.getState().mobile!, ...next } }); }); };
  return { events, q, press, set, unmount: async () => { await act(async () => root.unmount()); useShellStore.setState(saved, true); } };
}

const escape = () => act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
const kinds = (events: Parameters<DispatchFn>[0][]) => events.map((event) => event.kind).filter((kind) => kind.startsWith("mobile_"));

async function openMenu(q: (selector: string) => HTMLElement | null, id: string) {
  await act(async () => {
    q(`[data-mobile-phone-menu="${id}"]`)?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  });
}
const menuItems = (id: string) => [...document.querySelectorAll(`[data-mobile-phone-menu-content="${id}"] [role="menuitem"]`)].map((item) => item.textContent);

it("shows a phone as a device row in its own group, with no switch, no way to choose and no QR (mockup 3, 4; mission-127)", async () => {
  const { events, q, unmount } = await mount(frame());
  const group = q('[data-device-section="phones"]')!;
  expect(group.querySelector("h3")?.textContent).toBe("Phones");
  expect(group.querySelector('[role="switch"]')).toBeNull();
  // The same row as every device: its line under the name and its state at the right (Doop ①).
  const row = q('[data-mobile-phone-state="p1:connected"]')!;
  expect(row.querySelector("[data-device-line]")?.textContent).toBe("Receiving notifications");
  expect(row.querySelector('[data-device-line="warn"]')).toBeNull();
  expect(row.querySelector("[data-device-status]")?.textContent).toBe("●connected");
  // Nothing pairs from the group itself, and there is no way to choose.
  expect(group.querySelector("[data-mobile-qr], [data-mobile-show-code], [data-mobile-problem], [data-mobile-method-open]")).toBeNull();
  // Showing the tab makes no code (B58).
  expect(kinds(events)).toEqual(["mobile_observe"]);
  await openMenu(q, "p1");
  expect(menuItems("p1")).toEqual(["Rename", "Connection details…", "Disconnect…"]);
  await escape();
  await unmount();
});

it("says why phones cannot connect in one line over the rows only while the relay is down or refused (mockup 5)", async () => {
  const { events, q, press, set, unmount } = await mount(frame({ relay: { state: "connecting" } }));
  expect(q("[data-mobile-problem]")).toBeNull();
  await set({ relay: { state: "retrying" } });
  expect(q('[data-mobile-problem="retrying"]')?.textContent).toBe("Relay unreachable · RetryingRetry now");
  await press('[data-mobile-retry="true"]');
  expect(kinds(events)).toContain("mobile_retry");
  await set({ relay: { state: "refused", reason: "unsupported_version" } });
  expect(q('[data-mobile-problem="refused"]')?.textContent).toBe("This Hide is too oldUpdate");
  // With no phone and no QR window the relay is off, which is not a problem to show.
  await set({ relay: { state: "off" }, phones: [] });
  expect(q("[data-mobile-problem]")).toBeNull();
  // A link that waits to tell a revoked phone so, or carries a bot, is down for no phone either.
  await set({ relay: { state: "retrying" }, phones: [] });
  expect(q("[data-mobile-problem]")).toBeNull();
  await unmount();
});

it("says a phone paired the old Tailscale way needs the QR again, and its button opens the QR window (mission-127)", async () => {
  const { events, q, press, unmount } = await mount(frame({ phones: [phone(), phone({ id: "old", name: "iPad", connected: false, road: null, rescan: true })] }));
  // Its line is the warning, and its one button stands where the state would (Doop ②).
  const old = q('[data-mobile-phone-state="old:rescan"]')!;
  expect(old.querySelector('[data-device-line="warn"]')?.textContent).toBe("Scan the QR again");
  expect(old.querySelector("[data-device-status]")).toBeNull();
  expect(q('[data-mobile-phone-state="p1:connected"] [data-device-line="warn"]')).toBeNull();
  expect(q('[data-mobile-rescan-qr="p1"]')).toBeNull();
  await press('[data-mobile-rescan-qr="old"]');
  expect(q('[data-mobile-pair-dialog="true"]')).not.toBeNull();
  expect(kinds(events).at(-1)).toBe("mobile_show_code");
  await escape();
  // 빼기 still takes it away.
  await openMenu(q, "old");
  expect(menuItems("old")).toEqual(["Rename", "Connection details…", "Disconnect…"]);
  await escape();
  await unmount();
});

it("names a connected phone's road in its connection details, and none while it is away (mission-127)", async () => {
  const { q, press, unmount } = await mount(frame({ phones: [phone({ road: "direct" }), phone({ id: "p2", name: "Android", connected: false, road: null })] }));
  await openMenu(q, "p1");
  await press('[data-mobile-details="p1"]');
  expect(q('[data-mobile-road="direct"]')?.textContent).toBe("Direct · Tailscale");
  await escape();
  await openMenu(q, "p2");
  await press('[data-mobile-details="p2"]');
  expect(q('[data-mobile-details-dialog="p2"]')).not.toBeNull();
  expect(q("[data-mobile-road]")).toBeNull();
  await escape();
  await unmount();
});

it("opens Add device on phone, SSH server and computer with Hide; Phone asks for one code as it opens, shows the relay until the code comes, and closing ends it (Doop ③ ④, B58)", async () => {
  const { events, q, press, set, unmount } = await mount(frame({ relay: { state: "off" }, phones: [] }));
  await press('[data-device-add-open="true"]');
  expect([...document.querySelectorAll("[data-add-choice]")].map((choice) => choice.getAttribute("data-add-choice"))).toEqual(["phone", "ssh", "hide"]);
  await press('[data-add-choice="phone"]');
  expect(q("[data-add-device-dialog]")).toBeNull();
  expect(q('[data-mobile-pair-dialog="true"]')).not.toBeNull();
  expect(kinds(events)).toEqual(["mobile_observe", "mobile_show_code"]);
  // The relay comes up for the code, which hided makes once it is connected.
  await set({ relay: { state: "connecting" } });
  expect(q('[data-mobile-connection="connecting"]')).not.toBeNull();
  await set({ relay: { state: "connected" }, qr: "https://app.withhide.dev/#pair=x", code_expires_at_ms: 300_000 });
  expect(kinds(events).filter((kind) => kind === "mobile_show_code")).toHaveLength(1);
  expect(q("[data-mobile-qr]")?.getAttribute("data-mobile-qr")).toBe("https://app.withhide.dev/#pair=x");
  expect(q("[data-mobile-countdown]")?.textContent).toBe("Expires in 5:00 · Works once");
  // How a phone scans it: the Hide app from either store, opened outside Hide, or the camera with no app.
  const store = q("[data-mobile-app-store]") as HTMLAnchorElement;
  const play = q("[data-mobile-play-store]") as HTMLAnchorElement;
  expect([store.href, store.target]).toEqual(["https://apps.apple.com/app/hide-remote-coding-agents/id6832780181", "_blank"]);
  expect([play.href, play.target]).toEqual(["https://play.google.com/store/apps/details?id=me.grab.hide.android", "_blank"]);
  expect(q('[data-mobile-scan="app"]')?.textContent).toBe("In the Hide app, tap Scan QR code.");
  expect(q('[data-mobile-scan="camera"]')?.textContent).toBe("No app? Scan it with the phone's camera and tap Connect on the page that opens.");
  // The phone that scans it closes the window.
  await set({ qr: null, code_expires_at_ms: null, phones: [phone()] });
  expect(q("[data-mobile-pair-dialog]")).toBeNull();
  expect(kinds(events).at(-1)).toBe("mobile_hide_code");
  await unmount();
});

it("still shows a code when the window is mounted twice, as React does in development", async () => {
  const { events, press, unmount } = await mount(frame(), true, true);
  await press('[data-device-add-open="true"]');
  await press('[data-add-choice="phone"]');
  const codes = kinds(events).filter((kind) => kind === "mobile_show_code" || kind === "mobile_hide_code");
  expect(codes.at(-1)).toBe("mobile_show_code");
  await escape();
  await unmount();
});

it("offers a fresh code once the shown one expired, a press away", async () => {
  const expired = await mount(frame());
  await expired.press('[data-device-add-open="true"]');
  await expired.press('[data-add-choice="phone"]');
  await expired.set({ qr: "https://app.withhide.dev/#pair=x", code_expires_at_ms: -1 });
  expect(expired.q("[data-mobile-qr]")).toBeNull();
  expect(kinds(expired.events).filter((kind) => kind === "mobile_show_code")).toHaveLength(1);
  await expired.press('[data-mobile-show-code="true"]');
  expect(kinds(expired.events).filter((kind) => kind === "mobile_show_code")).toHaveLength(2);
  await expired.unmount();
});

it("opens Add device on its three choices, phone first, from every way in (mission-127, Doop ③)", async () => {
  const { q, unmount } = await mount(frame());
  await act(async () => { useUiStore.getState().openAddDevice(); });
  expect([...q("[data-add-choose]")!.querySelectorAll("[data-add-choice]")].map((choice) => choice.getAttribute("data-add-choice"))).toEqual(["phone", "ssh", "hide"]);
  await unmount();
});

it("brings the phone group into view when a phone's settings are asked for, and opens no Add device", async () => {
  const { q, unmount } = await mount(frame());
  const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
  await act(async () => { useUiStore.getState().openPhones(); });
  expect(scrolled).toHaveBeenCalledTimes(1);
  expect((scrolled.mock.contexts[0] as Element).querySelector('[data-mobile-tab="true"]')).not.toBeNull();
  expect(q("[data-add-choose]")).toBeNull();
  expect(useUiStore.getState().devicesRequest).toBeNull();
  scrolled.mockRestore();
  await unmount();
});

it("renames a phone, keeping the name it paired with, and an empty field gives that one back (mockup 4)", async () => {
  const { events, q, press, unmount } = await mount(frame({ phones: [phone({ name: "Work phone", own_name: "iPhone" })] }));
  await openMenu(q, "p1");
  await press('[data-mobile-rename="p1"]');
  const input = q('[data-device-rename-input="p1"]') as HTMLInputElement;
  expect(input.value).toBe("Work phone");
  // The window says what a phone's name changes, never the computer's words.
  expect(q('[data-device-rename-dialog="p1"]')?.textContent).toContain("The name this computer shows the phone under, here and in hide phone list. The phone keeps its own name.");
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, " ");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await press('[data-device-rename-go="p1"]');
  expect(events.find((event) => event.kind === "mobile_rename")?.payload).toEqual({ phone_id: "p1", name: "" });
  await openMenu(q, "p1");
  await press('[data-mobile-details="p1"]');
  expect(q('[data-mobile-own-name="p1"]')?.textContent).toBe("iPhone");
  await unmount();
});

it("disconnects a phone only after its confirm", async () => {
  const { events, q, press, unmount } = await mount(frame());
  await openMenu(q, "p1");
  await press('[data-mobile-revoke-menu="p1"]');
  expect(kinds(events)).not.toContain("mobile_revoke");
  await press('[data-mobile-revoke="p1"]');
  expect(events.find((event) => event.kind === "mobile_revoke")?.payload).toEqual({ phone_id: "p1" });
  await unmount();
});

it("draws the same phone group on a paired machine's view, where Add device opens the QR window at once (D-70, D-76)", async () => {
  // The markup without the ids React numbers per mount.
  const markup = (q: (selector: string) => HTMLElement | null) => q('[data-device-section="phones"]')!.outerHTML.replace(/ id="[^"]*"/g, "");
  const own = await mount(frame({ relay: { state: "retrying" } }));
  const drawn = markup(own.q);
  await own.unmount();
  const { events, q, press, set, unmount } = await mount(frame({ relay: { state: "retrying" } }), false);
  expect(markup(q)).toBe(drawn);
  // It watches the page as this machine's window does, so its leaving counts toward ending the code.
  expect(kinds(events)).toEqual(["mobile_observe"]);
  await openMenu(q, "p1");
  expect(menuItems("p1")).toEqual(["Rename", "Connection details…", "Disconnect…"]);
  await escape();
  // It adds no computer (B52): Add device is a phone's, the QR window with no question first.
  await press('[data-device-add-open="true"]');
  expect(q("[data-add-device-dialog]")).toBeNull();
  expect(q('[data-mobile-pair-dialog="true"]')).not.toBeNull();
  expect(kinds(events).at(-1)).toBe("mobile_show_code");
  await set({ relay: { state: "connected" } });
  await set({ qr: "https://app.withhide.dev/#pair=x", code_expires_at_ms: 300_000 });
  expect(q("[data-mobile-qr]")?.getAttribute("data-mobile-qr")).toBe("https://app.withhide.dev/#pair=x");
  await escape();
  await unmount();
});
