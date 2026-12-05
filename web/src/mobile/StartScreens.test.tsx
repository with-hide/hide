// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import type { TFunction } from "i18next";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { AddScreen, FirstScreen, StartSettings } from "./StartScreens";

let root: Root;
let host: HTMLElement;
const t = ((key: string) => key) as unknown as TFunction;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
});
afterEach(async () => { await act(async () => root.unmount()); host.remove(); });

it("the first screen has the three steps and routes its scan, demo and settings buttons", async () => {
  const calls: string[] = [];
  await act(async () => root.render(<FirstScreen t={t} error={null} onScan={() => calls.push("scan")} onDemo={() => calls.push("demo")} onSettings={() => calls.push("settings")} />));
  expect(host.querySelectorAll("ol > li")).toHaveLength(3);
  for (const selector of ["[data-phone-scan]", "[data-phone-demo-entry]", "[data-phone-first-settings]"]) host.querySelector<HTMLElement>(selector)!.click();
  expect(calls).toEqual(["scan", "demo", "settings"]);
});

it("the start settings shows no computer, the display and about rows, and a way back", async () => {
  let back = 0;
  await act(async () => root.render(<StartSettings t={t} onBack={() => { back += 1; }} />));
  expect(host.querySelector('[data-phone-settings-section="computers"]')?.textContent).toContain("mobile.first.noComputers");
  expect(host.querySelector('[data-phone-setting="language"]')).not.toBeNull();
  // No computer is connected here, so an unchosen language follows the phone, not a Mac.
  expect(host.querySelector('[data-phone-setting="language"]')?.textContent).toContain("mobile.settings.followPhone");
  expect(host.querySelector('[data-phone-setting="language"]')?.textContent).not.toContain("mobile.settings.followMac");
  expect(host.querySelector('[data-phone-setting="privacy"]')).not.toBeNull();
  host.querySelector<HTMLElement>("[data-phone-settings-back]")!.click();
  expect(back).toBe(1);
});

it("the add page folds the pasted link under the scan, says when the browser is full, and goes back", async () => {
  let back = 0;
  await act(async () => root.render(<AddScreen t={t} full={false} onBack={() => { back += 1; }} onPair={() => {}} />));
  expect(host.querySelectorAll("ol > li")).toHaveLength(3);
  expect(host.querySelector("[data-phone-add-full]")).toBeNull();
  // The link field is one row under the scan until it is asked for.
  expect(host.querySelector("input")).toBeNull();
  await act(async () => host.querySelector<HTMLElement>("[data-phone-paste-open]")!.click());
  expect(host.querySelector("input")).not.toBeNull();
  expect(host.querySelector<HTMLButtonElement>("[data-phone-paste-connect]")!.disabled).toBe(true);
  host.querySelector<HTMLElement>("[data-phone-add-back]")!.click();
  expect(back).toBe(1);
  await act(async () => root.render(<AddScreen t={t} full onBack={() => {}} onPair={() => {}} />));
  expect(host.querySelector("[data-phone-add-full]")?.textContent).toBe("mobile.relay.limit");
});

it("기기 추가 is the one 컴퓨터 추가 page: three steps from the computer's 기기 추가 › 폰, the scan, the paste row and SSH as one line", async () => {
  await act(async () => root.render(<AddScreen t={t} full={false} onBack={() => {}} onPair={() => {}} />));
  expect(host.querySelector("h1")?.textContent).toBe("mobile.add.title");
  expect([...host.querySelectorAll("ol > li")].map((step) => step.textContent)).toEqual(["1mobile.add.step1", "2mobile.add.step2", "3mobile.add.step3"]);
  expect(host.querySelector("[data-phone-scan]")?.textContent).toBe("mobile.relay.scan");
  // An SSH server is added on the computer: on the phone it is one line that presses nothing.
  const server = host.querySelector("[data-phone-add-server]")!;
  expect(server.textContent).toBe("mobile.add.server");
  expect(server.closest("button")).toBeNull();
  expect(host.querySelector("[data-phone-add-kind]")).toBeNull();
  // The line comes after the scan and the paste row, at the foot of the page.
  expect(host.querySelector("[data-phone-paste-open]")!.compareDocumentPosition(server) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

it("a refused code is one warning line above the button, which then reads 다시 스캔; a camera failure keeps 스캔", async () => {
  for (const [error, button] of [["notHideQr", "mobile.relay.scanAgain"], ["oldHideQr", "mobile.relay.scanAgain"], ["qrError", "mobile.relay.scanAgain"], ["cameraError", "mobile.relay.scan"]] as const) {
    await act(async () => root.render(<FirstScreen t={t} error={error} onScan={() => {}} onDemo={() => {}} onSettings={() => {}} />));
    const alert = host.querySelector('[role="alert"]')!;
    const scan = host.querySelector("[data-phone-scan]")!;
    expect(alert.textContent).toBe(`mobile.relay.${error}`);
    expect(alert.compareDocumentPosition(scan) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(scan.textContent).toBe(button);
  }
  await act(async () => root.render(<FirstScreen t={t} error={null} onScan={() => {}} onDemo={() => {}} onSettings={() => {}} />));
  expect(host.querySelector('[role="alert"]')).toBeNull();
  expect(host.querySelector("[data-phone-scan]")?.textContent).toBe("mobile.relay.scan");
});

it("a scanner that did not open names the paste row only on the page that has it", async () => {
  // The first screen has no paste row: its line points at the phone's camera alone.
  await act(async () => root.render(<FirstScreen t={t} error="scannerDownloading" onScan={() => {}} onDemo={() => {}} onSettings={() => {}} />));
  expect(host.querySelector('[role="alert"]')?.textContent).toBe("mobile.relay.scannerDownloading");
  expect(host.querySelector("[data-phone-scan]")?.textContent).toBe("mobile.relay.scan");
  await act(async () => root.unmount());
  root = createRoot(host);
  // The add page has it, so the line adds it.
  vi.stubGlobal("location", { ...window.location, protocol: "https:", origin: "https://localhost" });
  vi.stubGlobal("Capacitor", { getPlatform: () => "android", nativePromise: async () => { throw Object.assign(new Error("x"), { code: "play_services_missing" }); }, addListener: () => ({ remove: () => undefined }) });
  try {
    await act(async () => root.render(<AddScreen t={t} full={false} onBack={() => {}} onPair={() => {}} />));
    await act(async () => host.querySelector<HTMLElement>("[data-phone-scan]")!.click());
    expect(host.querySelector('[role="alert"]')?.textContent).toBe("mobile.relay.scannerNoPlayServices mobile.relay.scannerPaste");
    expect(host.querySelector("[data-phone-paste-open]")).not.toBeNull();
  } finally { vi.unstubAllGlobals(); }
});
