import { describe, expect, it } from "vitest";
import {
  ACT_MAX_NOTE_CHARS,
  ACT_MAX_SCROLL_AMOUNT,
  ACT_MAX_TEXT_BYTES,
  ACT_PHYSICAL_REASONS,
  ACT_REFUSAL_CODES,
  isActRef,
  isActResult,
  isSendKey,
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
  lists: [],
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
    expect(parseActRequest({ conversationId: "thread:7", action: { kind: "note", text: "가".repeat(ACT_MAX_NOTE_CHARS) } })?.action.kind).toBe("note");
    // A send is a press like any other: there is no second command for it.
    expect(parseActRequest({ conversationId: "thread:7", action: { kind: "submit" } })).toBeNull();
  });

  it("rejects malformed requests, bad refs, and out-of-bound caps", () => {
    expect(parseActRequest(null)).toBeNull();
    expect(parseActRequest({ conversationId: "", action: { kind: "read" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", threadId: 0, action: { kind: "read" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "click", ref: "e1" } })).toBeNull();
    // The cap counts UTF-8 bytes, as `hided` does: 6,000 Korean characters are 18,000 bytes, past it.
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "x".repeat(ACT_MAX_TEXT_BYTES + 1) } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "가".repeat(6_000) } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "x", replace: true } })?.action).toEqual({ kind: "fill", ref: "@e1", text: "x", replace: true });
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "x", replace: "yes" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "가".repeat(5_000) } })).not.toBeNull();
    // A field keeps line breaks and tabs; other control characters are refused.
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "a\n\tb" } })).not.toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "fill", ref: "@e1", text: "a\u0007b" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", target: { app: "  " }, action: { kind: "read" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "type", text: "a\tb" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "scroll", direction: "down", ref: "@e1" } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "scroll", direction: "down", amount: ACT_MAX_SCROLL_AMOUNT + 1 } })).toBeNull();
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "type", text: "" } })).toBeNull();
    for (const text of ["", "  ", "two\nlines", "x".repeat(ACT_MAX_NOTE_CHARS + 1)]) expect(parseActRequest({ conversationId: "thread:1", action: { kind: "note", text } }), text.slice(0, 10)).toBeNull();
    expect(isActRef("@1")).toBe(true);
    expect(isActRef("@snap-1:e4")).toBe(true);
    expect(isActRef("1")).toBe(false);
    expect(isActRef("@")).toBe(false);
    expect(isActRef("@a b")).toBe(false);
  });

  it("flags the keys that send, whatever the modifiers and spaces", () => {
    // Shift+Return breaks a line in most chats but sends in some apps: every Return or Enter is refused, and line breaks are written with `fill`.
    for (const key of ["Return", "enter", "cmd+return", "Ctrl+Enter", "META+ENTER", "shift+return", "alt+shift+enter", "kp_enter", "re turn", "cmd + shift + en ter"]) {
      expect(isSendKey(key), key).toBe(true);
    }
    for (const key of ["escape", "tab", "cmd+n", "up", "down", "shift+tab"]) {
      expect(isSendKey(key), key).toBe(false);
    }
  });

  it("takes the agent's own word that a press is final, and only as a word", () => {
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "click", ref: "@e1", final: true } })?.action).toEqual({ kind: "click", ref: "@e1", final: true });
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "press", key: "tab", final: false } })?.action).toEqual({ kind: "press", key: "tab" });
    expect(parseActRequest({ conversationId: "thread:1", action: { kind: "click", ref: "@e1", final: "yes" } })).toBeNull();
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
        target: { pid: 1, frame: { x: 0, y: 0, width: 800, height: 600 }, parts: [{ role: "button", name: "Emoji", bounds: { x: 0, y: 0, width: 20, height: 20 } }], at: [[0]], around: "a", line: "l", beside: "b", complete: true },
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
    expect(isActResult({ status: "noted", changed: false, app: "Slack" })).toBe(true);
    expect(isActResult({ ...physical, changed: true })).toBe(false);
    expect(isActResult({ ...refused, code: "unknown_code" })).toBe(false);
    expect(ACT_REFUSAL_CODES.has("stale_ref")).toBe(true);
    expect(ACT_REFUSAL_CODES.has("send_by_user")).toBe(true);
    expect(isActResult({ ...refused, code: "unconfirmed" })).toBe(true);
    expect(isActResult({ ...refused, code: "ambiguous_target" })).toBe(true);
    expect(isActResult({ ...ok, read: { ...READ, lists: undefined } })).toBe(false);
    expect(ACT_PHYSICAL_REASONS.has("no_background_action")).toBe(true);
    expect(ACT_PHYSICAL_REASONS.has("unchanged_after_background")).toBe(true);
  });
});
