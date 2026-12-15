// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { clientI18n } from "../../i18n/translator";
import type { DeskContextUsage } from "../../snapshot";
import { TooltipProvider } from "../ui/tooltip";
import { DeskComposer } from "./desk-composer";

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
  await act(async () => { await clientI18n.changeLanguage("en"); });
});

/** A thread's reply box, as Hide Bot draws it, with its session's context or none. */
async function box(context: DeskContextUsage | null, language: "ko" | "en" = "ko") {
  await act(async () => { await clientI18n.changeLanguage(language); });
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(<TooltipProvider><DeskComposer value="" label="reply" placeholder="스레드에 답장" context={context} onChange={() => undefined} onSend={() => undefined} /></TooltipProvider>));
  return host;
}

it("draws the share in percent left of send, the amounts in K and M as its name", async () => {
  const host = await box({ used: 45_210, size: 1_000_000 });
  const meter = host.querySelector<HTMLElement>("[data-desk-context]")!;
  expect(meter.textContent).toBe("5%");
  expect(meter.getAttribute("aria-label")).toBe("컨텍스트 45.2K / 1M 토큰");
  expect(meter.dataset.deskContext).toBe("rest");
  expect(meter.className).toContain("text-muted-foreground");
  expect(meter.querySelector("[data-desk-context-fill]")?.getAttribute("stroke-dasharray")).toBe("5 100");
  // Just before send, on the box's foot.
  expect(meter.nextElementSibling?.getAttribute("data-desk-composer-send")).toBe("true");

  const english = await box({ used: 120_410, size: 256_000 }, "en");
  expect(english.querySelector("[data-desk-context]")?.getAttribute("aria-label")).toBe("Context 120.4K / 256K tokens");
});

it("takes the warning colour from 80%, and fills no more than the ring", async () => {
  const below = (await box({ used: 794_000, size: 1_000_000 })).querySelector<HTMLElement>("[data-desk-context]")!;
  expect([below.textContent, below.dataset.deskContext]).toEqual(["79%", "rest"]);
  const at = (await box({ used: 800_000, size: 1_000_000 })).querySelector<HTMLElement>("[data-desk-context]")!;
  expect([at.textContent, at.dataset.deskContext]).toEqual(["80%", "warn"]);
  expect(at.className).toContain("text-warning");
  const past = (await box({ used: 1_040_000, size: 1_000_000 })).querySelector<HTMLElement>("[data-desk-context]")!;
  expect(past.textContent).toBe("100%");
  expect(past.querySelector("[data-desk-context-fill]")?.getAttribute("stroke-dasharray")).toBe("100 100");
});

it("draws nothing while the session's context is unknown", async () => {
  const host = await box(null);
  expect(host.querySelector("[data-desk-context]")).toBeNull();
  expect(host.querySelector("[data-desk-composer-send]")).not.toBeNull();
});
