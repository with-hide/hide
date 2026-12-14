import { describe, expect, it } from "vitest";
import {
  ACT_MAX_SCROLL_AMOUNT,
  ACT_MAX_TEXT_CHARS,
  ACT_PHYSICAL_REASONS,
  ACT_REFUSAL_CODES,
  isActRef,
  isActResult,
  isSubmitKey,
  parseActRequest,
  type ActReadView,
  type ActResult,
} from "./contract";

const READ: ActReadView = {
  readId: "r-1",
  readAt: 1_700_000_000_000,
  unit: "point",
  app: { name: "Slack", pid: 42 },
  window: { id: "w-1", title: "Self DM", url: null },
  focus: { ref: "@s1:e2", role: "field", name: "Message", value: "" },
  pieces: [{ role: "field", text: "Message", depth: 1, ref: "@s1:e2", visible: true }],
  elements: [{ ref: "@s1:e2", role: "field", name: "Message", actions: ["set-value"], visible: true }],
  complete: true,
  dropped: {},
};

describe("act contract", () => {
  it("parses every supported action kind with optional target and thread id", () => {
    expect(parseActRequest({ conversationId: "thread:7", threadId: 7, action: { kind: "read" } })).toEqual({
      conversationId: "thread:7",
      threadId: 7,
      action: { kind: "read" },
    });
    expect(parseActRequest({ conversationId: "thread:7", target: { app: "캘린더" }, action: { kind: "fill", ref: "@s1:e2", text: "회의" } })).toEqual({
      conversationId: "thread:7",
      target: { app: "캘린더" },
      action: { kind: "fill", ref: "@s1:e2", text: "회의" },
    });
    expect(parseActRequest({ conversationId: "pane:p1", target: { windowId: "w-1" }, action: { kind: "click", ref: "@e3" } })).toEqual({
      conversationId: "pane:p1",
      target: { windowId: "w-1" },
      action: { kind: "click", ref: "@e3" },
    });
    expect(parseActRequest({ conversationId: "local", action: { kind: "scroll", direction: "down", amount: 5 } })).toEqual({
      conversationId: "local",
      action: { kind: "scroll", direction: "down", amount: 5 },
    });
    expect(parseActRequest({ conversationId: "local", action: { kind: "scroll", ref: "@s1:e9" } })).toEqual({
      conversationId: "local",
      action: { kind: "scroll", ref: "@s1:e9" },
    });
    expect(parseActRequest({ conversationId: "local", action: { kind: "type", text: "hello", ref: "@e2" } })).toEqual({
      conversationId: "local",
      action: { kind: "type", text: "hello", ref: "@e2" },
    });
    expect(parseActRequest({ conversationId: "local", action: { kind: "press", key: "escape" } })).toEqual({
      conversationId: "local",
      action: { kind: "press", key: "escape" },
    });
    expect(parseActRequest({ conversationId: "thread:7", action: { kind: "submit" } })).toEqual({
      conversationId: "thread:7",
      action: { kind: "submit" },
    });
    expect(parseActRequest({ conversationId: "thread:7", action: { kind: "submit", ref: "@s1:e4" } })).toEqual({
      conversationId: "thread:7",
      action: { kind: "submit", ref: "@s1:e4" },
    });
  });

  it("rejects malformed requests, bad refs, and out-of-bound caps", () => {
    expect(parseActRequest(null)).toBeNull();
    expect(parseActRequest({ conversationId: "", action: { kind: "read" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", threadId: 0, action: { kind: "read" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "click", ref: "e1" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "x".repeat(ACT_MAX_TEXT_CHARS + 1) } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "scroll", direction: "down", ref: "@e1" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "scroll", direction: "down", amount: ACT_MAX_SCROLL_AMOUNT + 1 } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "type", text: "" } })).toBeNull();
    expect(isActRef("@1")).toBe(true);
    expect(isActRef("@snap-1:e4")).toBe(true);
    expect(isActRef("1")).toBe(false);
    expect(isActRef("@")).toBe(false);
    expect(isActRef("@a b")).toBe(false);
  });

  it("flags submit key combos so press cannot bypass submit", () => {
    // Shift+Return breaks a line in most chats but sends in some apps: every Return or Enter is `submit`'s, and line breaks are written with `fill`.
    for (const key of ["Return", "enter", "cmd+return", "Ctrl+Enter", "META+ENTER", "shift+return", "alt+shift+enter", "kp_enter"]) {
      expect(isSubmitKey(key), key).toBe(true);
    }
    for (const key of ["escape", "tab", "cmd+n", "up", "down", "shift+tab"]) {
      expect(isSubmitKey(key), key).toBe(false);
    }
  });

  it("pins ok, needs_physical, and refused result envelopes", () => {
    const ok: ActResult = {
      status: "ok",
      changed: true,
      via: "set_value",
      observed: "field value updated",
      attempts: [{ step: "set_value", outcome: "verified" }],
      read: READ,
    };
    const physical: ActResult = {
      status: "needs_physical",
      changed: false,
      reason: "no_background_action",
      message: "Button has no background accessibility press; physical click needed",
      attempts: [{ step: "ax_press", outcome: "unsupported", detail: "ACTION_NOT_SUPPORTED" }],
      physical: {
        kind: "click",
        app: "Slack",
        windowId: "w-1",
        windowTitle: "Self DM",
        ref: "@s1:e5",
        label: "Emoji",
        point: { x: 420, y: 680, unit: "point" },
      },
      read: READ,
    };
    const refused: ActResult = {
      status: "refused",
      changed: false,
      code: "stale_ref",
      message: "Element ref is from an earlier read",
      nextAction: "Run hide app read to get fresh element refs",
    };

    expect(isActResult(ok)).toBe(true);
    expect(isActResult(physical)).toBe(true);
    expect(isActResult(refused)).toBe(true);
    expect(isActResult({ ...physical, changed: true })).toBe(false);
    expect(isActResult({ ...refused, code: "unknown_code" })).toBe(false);
    expect(ACT_REFUSAL_CODES.has("stale_ref")).toBe(true);
    expect(ACT_REFUSAL_CODES.has("use_submit")).toBe(true);
    expect(ACT_PHYSICAL_REASONS.has("no_background_action")).toBe(true);
    expect(ACT_PHYSICAL_REASONS.has("unchanged_after_background")).toBe(true);
  });
});
