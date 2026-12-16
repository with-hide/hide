// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { threadLines, type AcpSessionUpdate } from "../../desk";
import type { ToolLine } from "./rows";
import { ToolLineView } from "./tool-lines";

let mounted: ReturnType<typeof createRoot>[] = [];

beforeEach(() => vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true));
afterEach(async () => {
  for (const root of mounted) await act(async () => root.unmount());
  mounted = [];
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function render(node: React.ReactNode): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push(root);
  await act(async () => root.render(node));
  return host;
}

/** A command as a session's reader sends it: the call with the folder it ran in, when its record says it, then its end. */
function command(status: "completed" | "failed", printed: string | null, cwd: string | null): ToolLine {
  const updates: AcpSessionUpdate[] = [
    { sessionUpdate: "tool_call", toolCallId: "c", title: "git branch --show-current", kind: "execute", status: "pending", rawInput: { command: "git branch --show-current" }, _meta: { hide: cwd === null ? {} : { cwd } } },
    { sessionUpdate: "tool_call_update", toolCallId: "c", status, ...(printed === null ? {} : { content: [{ type: "content", content: { type: "text", text: printed } }] }) },
  ];
  const [line] = threadLines(updates);
  if (line?.kind !== "tool") throw new Error("a command reads as a tool line");
  return line;
}

const reason = (host: HTMLElement) => host.querySelector("[data-tool-failure-reason]")?.textContent ?? null;
const folder = (host: HTMLElement) => host.querySelector("[data-tool-failure-folder]")?.textContent ?? null;

describe("a failed command in an opened run (issue 3915)", () => {
  it("says under its head the first line it printed and the folder it ran in", async () => {
    const host = await render(<ToolLineView line={command("failed", "\nfatal: not a git repository (or any of the parent directories): .git\n", "~/hide-bot/rooms/1")} />);
    expect(host.querySelector("[data-desk-thread-line='tool'] p")?.textContent).toBe("git branch --show-currentFailed");
    expect(reason(host)).toBe("fatal: not a git repository (or any of the parent directories): .git");
    // Red stays on the failure's mark alone; the reason reads in the muted grey (operator 2026-12-16).
    expect(host.querySelector("[data-tool-failure-reason]")?.className).toContain("text-muted-foreground");
    expect(host.querySelector("[data-tool-failure-reason]")?.className).not.toContain("text-destructive");
    expect(folder(host)).toBe("~/hide-bot/rooms/1");
    expect(host.querySelector("[data-tool-failure-folder] [role='img']")?.getAttribute("aria-label")).toBe("Working folder");
  });

  it("ends the reason in … where it cut a long line or left later lines out", async () => {
    const long = await render(<ToolLineView line={command("failed", `Access to the path '${"C:\\a".repeat(100)}' is denied.`, null)} />);
    expect(reason(long)).toBe(`Access to the path '${"C:\\a".repeat(100)}`.slice(0, 200) + "…");
    const more = await render(<ToolLineView line={command("failed", "error: one\nerror: two", null)} />);
    expect(reason(more)).toBe("error: one…");
  });

  it("says Failed alone when its record holds neither what it printed nor its folder, and the folder alone when that is all", async () => {
    const bare = await render(<ToolLineView line={command("failed", null, null)} />);
    expect(bare.querySelector("[data-tool-failure]")).toBeNull();
    expect(bare.textContent).toBe("git branch --show-currentFailed");
    const placed = await render(<ToolLineView line={command("failed", "  \n", "/srv/app")} />);
    expect(reason(placed)).toBeNull();
    expect(folder(placed)).toBe("/srv/app");
  });

  it("says nothing more under a command that did not fail", async () => {
    const host = await render(<ToolLineView line={command("completed", "main", "~/app")} />);
    expect(host.querySelector("[data-tool-failure]")).toBeNull();
  });
});
