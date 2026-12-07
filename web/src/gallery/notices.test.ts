import { afterEach, describe, expect, it } from "vitest";
import { missionListed, noticesOf, restingOn, threadListed } from "../notices";
import type { DeskSection, DeskThreadsSection, Mission, SnapshotRest } from "../snapshot";
import { useShellStore } from "../store";
import { layGalleryNotices } from "./notices";

const saved = useShellStore.getState();
let stop = () => {};
afterEach(() => {
  stop();
  useShellStore.setState(saved, true);
});

const mission = (id: string, extra: Partial<Mission>): Mission => ({ id, title: id, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "local", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "p1", name: "c", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra }) as unknown as Mission;
const scope = (needs_you: number, done: number) => ({ groups: { needs_you, done, working: 0, seen: 0 } });
const row = (number: number, state: string) => ({ number, bot: "hide", state });
const threads = { rows: [row(1, "waiting"), row(2, "thinking"), row(3, "done")], live_rows: [], asks: [{ id: "desk:1:3", thread: 1, bot: "hide", title: "t" }], resting: [{ id: "desk:4:2", thread: 4, bot: "hide", title: "r" }], reads: [3] } as unknown as DeskThreadsSection;
const desk = (enabled: boolean) => ({ settings: { enabled } }) as unknown as DeskSection;
const seed = (enabled: boolean) => useShellStore.setState({
  rest: {
    navigator: { devices: [{ id: "local", kind: "local", agent_scope: scope(2, 1) }, { id: "box", kind: "remote", agent_scope: scope(1, 0) }] },
    missions: { items: [mission("asks", { decision: "Which base?" }), mission("works", {}), mission("closed", { status: "done", closed_at_unix_ms: 2, decision: "late?" })] },
  } as unknown as SnapshotRest,
  desk: desk(enabled), deskThreads: threads,
});

describe("the gallery's stand-in notice list (mission-135)", () => {
  it("lays on every scene the list the core would publish beside the scene's sections", () => {
    stop = layGalleryNotices();
    seed(true);
    const notices = noticesOf(useShellStore.getState().rest);
    expect(["asks", "works", "closed"].map((id) => missionListed(notices, id))).toEqual([true, false, false]);
    expect([1, 2, 3].map((thread) => threadListed(notices, thread))).toEqual([true, false, false]);
    expect(notices.items.filter((item) => item.group === "working").map((item) => item.place)).toEqual([{ kind: "bot", device: "local", bot: "hide", thread: 2 }]);
    expect(restingOn(notices, "local").map((item) => item.kind)).toEqual(["bot_thread_read_question"]);
    // Each device's tile is its scope's 내 차례 and 읽을 것.
    expect(notices.tiles).toEqual([{ device: "local", needs_you: 2, done: 1 }, { device: "box", needs_you: 1, done: 0 }]);
  });

  it("lays the list on a scene that seeds a device without its scope, or without its scope's groups, which counts none (mission-135 verify round 2)", () => {
    stop = layGalleryNotices();
    useShellStore.setState({ rest: { navigator: { devices: [{ id: "local", kind: "local", label: "This Mac" }, { id: "box", kind: "remote", agent_scope: {} }] }, missions: { items: [mission("asks", { decision: "Which base?" })] } } as unknown as SnapshotRest });
    const notices = noticesOf(useShellStore.getState().rest);
    expect(missionListed(notices, "asks")).toBe(true);
    expect(notices.tiles).toEqual([{ device: "local", needs_you: 0, done: 0 }, { device: "box", needs_you: 0, done: 0 }]);
  });

  it("lists no Hide Bot line while Hide Bot is off, and lays the list again when the scene changes", () => {
    stop = layGalleryNotices();
    seed(false);
    expect(noticesOf(useShellStore.getState().rest).items.map((item) => item.kind)).toEqual(["mission_ask"]);
    useShellStore.setState({ desk: desk(true) });
    expect(noticesOf(useShellStore.getState().rest).items.map((item) => item.kind)).toContain("bot_thread_asks");
  });
});
