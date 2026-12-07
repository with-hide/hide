// @vitest-environment jsdom
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DeskCommand } from "../../snapshot";
import type { MentionTree } from "../../deskComposer";
import { DeskCommandMenu } from "./desk-command-menu";
import { DeskMentionMenu } from "./desk-mention-menu";

// Operator 2026-12-07: "슬래시 쳤을 때 위에 뜨는 거에서 밑으로 내리면 같이 안 따라 내려와." The composer moves the
// highlight from the box, past cmdk's own keys, so the list the `/` and `@` menus share (`DeskMenuList`) brings the
// highlighted row into view itself whenever it changes, and leaves the list where it is on a draw that keeps it.

const noop = () => undefined;
let scrolled: { value: string | null; options: unknown }[] = [];
let root: Root;
let container: HTMLDivElement;
const scrollIntoView = Element.prototype.scrollIntoView;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  scrolled = [];
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  Element.prototype.scrollIntoView = function (this: Element, options?: unknown) {
    scrolled.push({ value: this.getAttribute("data-value"), options });
  };
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
  Element.prototype.scrollIntoView = scrollIntoView;
});

const draw = async (menu: ReactNode) => act(async () => root.render(menu));

describe("the composer's menus follow the highlighted row", () => {
  const commands: DeskCommand[] = Array.from({ length: 12 }, (_, at) => ({ name: `/command-${at}`, description: `does ${at}` }));
  const slash = (active: string, query = "") => (
    <DeskCommandMenu agent="Claude" panel={{ kind: "rows", commands }} query={query} active={active} onActive={noop} onPick={noop} />
  );

  it("brings the / row the arrows reach past the visible five into view", async () => {
    await draw(slash("/command-0"));
    scrolled = [];
    for (const at of [1, 2, 3, 4, 5, 6]) await draw(slash(`/command-${at}`));
    expect(scrolled.at(-1)).toEqual({ value: "/command-6", options: { block: "nearest" } });
    expect(scrolled.map((one) => one.value)).toEqual(["/command-1", "/command-2", "/command-3", "/command-4", "/command-5", "/command-6"]);
  });

  it("leaves the / list where it is on a draw that keeps the highlighted row", async () => {
    await draw(slash("/command-6"));
    scrolled = [];
    await draw(slash("/command-6", ""));
    await draw(slash("/command-6", "command"));
    expect(scrolled).toEqual([]);
  });

  it("still brings the @ row the arrows reach into view", async () => {
    const session = (id: string) => ({ id, name: `session ${id}`, agent_kind: "claude", mark: "quiet" as const, detail: null, parent: null, project: "herdr-ide", branch: null, last_prompt_at_unix_ms: null });
    const tree: MentionTree = {
      rows: Array.from({ length: 16 }, (_, at) => ({ session: session(`p${at}`), depth: 0, children: 0, open: false, crumb: null })),
      found: [],
      threads: [],
      projects: [],
    };
    const mention = (active: string) => (
      <DeskMentionMenu tree={tree} active={active} onActive={noop} onSession={noop} onProject={noop} onFold={noop} onBack={noop} />
    );
    await draw(mention("session:p0"));
    scrolled = [];
    await draw(mention("session:p15"));
    expect(scrolled).toEqual([{ value: "session:p15", options: { block: "nearest" } }]);
  });
});
