// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "../ui/tooltip";
import { useUiStore } from "../../ui";
import { ImagePreview, PicturePreview, RoutePictures, useOpenPicture, type PreviewImage } from "./image-preview";

// A picture opened large that could not be read says so, rather than waiting on an empty scrim (mission-168, a bot
// room's picture opened where it was pressed).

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
});
async function render(node: React.ReactNode) {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(node));
}

it("says a picture could not be read, and waits on one still being read", async () => {
  await render(<ImagePreview images={[{ src: null, name: "shot.png", failed: true }]} at={0} onAt={() => undefined} />);
  expect(document.body.querySelector("[data-image-preview-failed]")?.textContent).toBe("Can't show this image");
  expect(document.body.querySelector("[data-image-preview-loading]")).toBeNull();
  await act(async () => mounted.pop()!.unmount());
  await render(<ImagePreview images={[{ src: null, name: "shot.png" }]} at={0} onAt={() => undefined} />);
  expect(document.body.querySelector("[data-image-preview-loading]")).not.toBeNull();
  expect(document.body.querySelector("[data-image-preview-failed]")).toBeNull();
});

// A bot room takes the pictures its conversations open and draws them beside the conversation (operator 2026-12-22): the
// conversation opens no layer of its own, and the docked view closes on Escape and its ✕, the keyboard going back.
it("hands a conversation's pictures to the room that routes them, and closes its docked view on Escape and ✕", async () => {
  const shot: PreviewImage[] = [{ src: "data:image/png;base64,AA", name: "shot.png" }];
  const routed: [readonly PreviewImage[], number][] = [];
  function Opener() {
    const open = useOpenPicture();
    return <button type="button" data-open="true" onClick={() => open?.(shot, 0)}>open</button>;
  }
  await render(<RoutePictures open={(images, at) => routed.push([images, at])}><PicturePreview><Opener /></PicturePreview></RoutePictures>);
  await act(async () => document.querySelector<HTMLElement>("[data-open]")!.click());
  expect(routed).toEqual([[shot, 0]]);
  expect(document.body.querySelector("[data-image-preview]"), "no layer over the window").toBeNull();

  const closed: (number | null)[] = [];
  const opener = document.querySelector<HTMLElement>("[data-open]")!;
  opener.focus();
  await render(<TooltipProvider><ImagePreview docked images={shot} at={0} onAt={(at) => closed.push(at)} /></TooltipProvider>);
  const docked = document.body.querySelector<HTMLElement>("[data-image-preview-docked]")!;
  expect(document.activeElement).toBe(docked);
  expect(docked.querySelector("h2")?.textContent).toBe("shot.png");
  // Escape runs the newest layer's close, which the docked view registered.
  await act(async () => useUiStore.getState().escapeLayers.at(-1)!());
  await act(async () => docked.querySelector<HTMLElement>("[data-image-preview-close]")!.click());
  expect(closed).toEqual([null, null]);
  await act(async () => mounted.pop()!.unmount());
  expect(document.activeElement).toBe(opener);
});
