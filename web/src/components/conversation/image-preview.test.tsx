// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ImagePreview } from "./image-preview";

// A picture opened large that could not be read says so, rather than waiting on an empty scrim (mission-168, a bot
// room's picture opened where it was pressed).

let mounted: ReturnType<typeof createRoot>[] = [];
beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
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
