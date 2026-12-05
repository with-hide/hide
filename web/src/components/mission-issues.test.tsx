// @vitest-environment jsdom
import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { MissionIssue } from "../snapshot";
import { NodeIssueLine, NodeIssueLinks, shortIssueName } from "./mission-issues";

// A node's issues as docs/ui-behavior/missions.md draws them (issue 3466): the card's line shows three and `+N`, another
// repository's after its last name, and the panel's links open each page the core made, an issue with none staying a name.
const ISSUES: MissionIssue[] = [
  { label: "#87", url: "https://github.com/acme/app/issues/87" },
  { label: "#12", repository: "with-hide/ui", url: "https://github.com/with-hide/ui/issues/12" },
  { label: "#7", repository: "acme/billing", url: "https://gitlab.com/acme/billing/-/issues/7" },
  { label: "#91" },
  { label: "#93" },
];

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

async function draw(node: ReactNode) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(node));
  return { container, unmount: () => act(async () => root.unmount()) };
}

it("shows three issues on a card, another repository's after its last name, and counts the rest", async () => {
  const view = await draw(<NodeIssueLine issues={ISSUES} />);
  try {
    const shown = [...view.container.querySelectorAll("[data-node-issue]")];
    expect(shown.map((one) => one.textContent)).toEqual(["#87", "ui#12", "billing#7"]);
    expect(shown[1]!.getAttribute("title")).toBe("with-hide/ui#12");
    expect(view.container.querySelector("[data-node-issues-more]")?.textContent).toBe("+2");
  } finally {
    await view.unmount();
  }
  const none = await draw(<NodeIssueLine issues={[]} />);
  expect(none.container.innerHTML).toBe("");
  await none.unmount();
});

it("opens each issue's page from the panel and leaves one with no page as its name", async () => {
  const opened: [string, boolean][] = [];
  const view = await draw(<NodeIssueLinks issues={ISSUES} onOpen={(url, modifier) => opened.push([url, modifier])} />);
  try {
    const link = view.container.querySelector<HTMLButtonElement>('[data-panel-issue="with-hide/ui#12"]')!;
    await act(async () => link.click());
    expect(opened).toEqual([["https://github.com/with-hide/ui/issues/12", false]]);
    expect(view.container.querySelector('[data-panel-issue="#91"]')!.tagName).toBe("SPAN");
  } finally {
    await view.unmount();
  }
  expect(ISSUES.map(shortIssueName)).toEqual(["#87", "ui#12", "billing#7", "#91", "#93"]);
});
