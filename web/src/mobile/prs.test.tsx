// @vitest-environment jsdom
// The phone's PR tab and pull request page (docs/UI_BEHAVIOR.md, The phone
// app; PRD mobile-companion-ui B28, B37-B45, D-12, D-13): the open pull
// requests in four groups, a page with the card the core read, Merge with
// the desktop card's blocking reasons and one confirmation, the same press
// reusing its request id, the hand-over with the prompt the desktop card
// builds, and what stays when the Mac cannot be reached.
import { act } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { HEAD, card, keyOf, pr, project, standing } from "./prFixture";
import type { LookResultState, PhonePr, PhonePrFeedback, PrFileChange, ServerFrame } from "./protocol";
import { answersPing, freshPage, importPhoneApp, pageRoot, pairOn, ON_VIEW } from "./testPage";

vi.hoisted(() => {
  globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as unknown as typeof ResizeObserver;
  HTMLCanvasElement.prototype.getContext = () => null;
});

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    if (!answersPing(this, data)) this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

const CATALOG: ServerFrame = {
  type: "start_catalog",
  targets: [],
  core_platform: null,
  kinds: [{ id: "claude", models: ["opus", "sonnet"] }, { id: "codex", models: ["gpt"], efforts: ["low", "high"] }],
  remembered: { kind: "codex", models: { codex: "gpt" }, efforts: { codex: "high" } },
};

/** A phone paired and connected to a fake hided that has listed the given pull requests. */
async function connect(items: PhonePr[], feedback: PhonePrFeedback | null = null) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const store = await import("./store");
  const container = document.createElement("div");
  document.body.append(container);
  const root = pageRoot(container);
  await pairOn(connection);
  // This page's own socket, the only one: another would be a connection an earlier test left running.
  expect(FakeSocket.instances).toHaveLength(1);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
  await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
  const prs = (next: PhonePr[], reading = project(), now: PhonePrFeedback | null = feedback) => serve({ type: "prs", projects: [reading], items: next, feedback: now });
  await prs(items);
  await act(async () => root.render(<App />));
  // A sheet draws into the document, not into the page's container.
  const q = (selector: string) => document.body.querySelector<HTMLElement>(selector);
  const click = (selector: string) => act(async () => q(selector)!.click());
  const sent = (type: string) => socket.sent.filter((message) => message.type === type);
  const lose = () => act(async () => socket.onclose?.());
  /** The loss has lasted long enough to be said (`link.ts`; its timing is connection.test.ts's). */
  const lasts = () => act(async () => store.patch({ away: "reconnecting" }));
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
    }).then(() => container.remove());
  return { container, socket, serve, prs, q, click, sent, lose, lasts, connection, store, unmount };
}

importPhoneApp();

afterEach(() => {
  vi.unstubAllGlobals();
});

const typeInto = (input: HTMLTextAreaElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });

it("lists the open pull requests in four groups with the desktop's line, no badge on the tab, and leaves a merged one out", async () => {
  const items = [
    pr(2090, { title: "fix: keep paths on the wire" }),
    standing(2091, "ci", { group: "waiting", state: "pending", reason: { kind: "ci", count: 2 } }),
    standing(2088, "failed", { group: "blocked", state: "failed", reason: { kind: "failed", name: "web-e2e", count: 1 } }),
    standing(2079, "waiting_review", { group: "waiting", state: "pending", reason: { kind: "waiting_review" } }),
    standing(2050, "merged", { group: "merged", state: "merged", badge: "merged", reason: { kind: "merged" } }),
  ];
  const { container, click, unmount } = await connect(items);
  try {
    const tab = container.querySelector('[data-phone-tab="prs"]')!;
    expect(tab.hasAttribute("data-phone-tab-count")).toBe(false);
    await click('[data-phone-tab="prs"]');

    expect([...container.querySelectorAll("[data-phone-pr-group]")].map((group) => [group.getAttribute("data-phone-pr-group"), group.getAttribute("data-phone-pr-group-count")])).toEqual([
      ["ready", "1"], ["running", "1"], ["failed", "1"], ["review", "1"],
    ]);
    expect(container.querySelector(`[data-phone-pr="${keyOf(2050)}"]`)).toBeNull();
    const failed = container.querySelector(`[data-phone-pr="${keyOf(2088)}"]`)!;
    expect(failed.getAttribute("data-phone-pr-reason")).toBe("failed");
    expect(failed.textContent).toContain("web-e2e");
    expect(container.querySelector(`[data-phone-pr="${keyOf(2090)}"] [data-phone-pr-line]`)!.textContent).toContain("Merge");
    // The desktop list's own line: the approvals follow the leading word of a review wait and close every other reason.
    const approvals = (number: number) => container.querySelector(`[data-phone-pr="${keyOf(number)}"] [data-phone-pr-line] [data-pr-approvals]`)!;
    expect(approvals(2079).nextElementSibling).not.toBeNull();
    expect(approvals(2090).nextElementSibling).toBeNull();
  } finally {
    await unmount();
  }
});

it("says there are no open pull requests, keeps the last list dimmed under one line when GitHub cannot be read, and names a gh that is not signed in", async () => {
  const { container, click, prs, unmount } = await connect([]);
  try {
    await click('[data-phone-tab="prs"]');
    expect(container.querySelector('[data-phone-prs-state="empty"]')).not.toBeNull();

    const stale = project({ github: [{ failure_category: "network_or_rate_limit", available: false, loading: false, stale: true, last_success_at_unix_ms: 1_000, unread_queries: [], host: null }] });
    await prs([pr(1)], stale);
    expect(container.querySelector('[data-phone-prs-state="stale"]')).not.toBeNull();
    expect(container.querySelector(`[data-phone-pr="${keyOf(1)}"]`)).not.toBeNull();

    const signedOut = project({ github: [{ failure_category: "not_logged_in", available: false, loading: false, stale: false, last_success_at_unix_ms: null, unread_queries: [], host: null }] });
    await prs([], signedOut);
    expect(container.querySelector('[data-phone-prs-state="blocked"]')!.getAttribute("data-phone-prs-gh")).toBe("not_logged_in");
  } finally {
    await unmount();
  }
});

it("opens a page that reads the card, shows its files and lines and GitHub's address, and blocks Merge with the desktop's reason", async () => {
  const blocked = pr(7, { checks: "pending", state: "pending", work: { ...pr(7).work!, merge_state: "blocked", pending_checks: 2, check_counts: undefined } });
  const { container, click, sent, q, unmount } = await connect([pr(1), blocked]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    expect(sent("read_pr")).toHaveLength(1);
    expect(sent("read_pr")[0]).toMatchObject({ type: "read_pr", pr: "p1#1" });
    expect(container.querySelector(`${ON_VIEW} [data-phone-tabs]`)).toBeNull();
    expect(q("[data-phone-pr-github]")!.getAttribute("href")).toBe("https://github.com/with-hide/hide/pull/1");
    expect(q("[data-phone-pr-branch]")!.textContent).toContain("feat/change-1");
    expect(q('[data-phone-pr-file="hided/src/mobile/wire.rs"] [data-phone-pr-lines]')!.getAttribute("data-phone-pr-lines")).toBe("+71 -8");
    expect(q("[data-phone-pr-files]")!.querySelector("[data-phone-pr-lines]")!.getAttribute("data-phone-pr-lines")).toBe("+77 -10");
    expect(q('[data-phone-pr-reviewer="tansfil"]')!.getAttribute("data-phone-pr-reviewer-state")).toBe("approved");
    // Doop 18: the review is one row, the count and then the reviewer on the same line; the chip and Merge are words alone.
    expect(q("[data-phone-pr-review]")!.textContent).toBe("Reviewapprovals 1/1 · tansfil");
    expect(q("[data-phone-pr-pill] svg")).toBeNull();
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).querySelector("svg")).toBeNull();
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).disabled).toBe(false);

    await click('[data-phone-back="prs"]');
    await click(`[data-phone-pr="${keyOf(7)}"]`);
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).disabled).toBe(true);
    expect(q("[data-phone-pr-merge-why]")!.getAttribute("data-phone-pr-merge-why")).toBe("ci");
  } finally {
    await unmount();
  }
});

it("heads a page with one line like every page, and leaves a long title to wrap in the body, for a GitLab merge request too", async () => {
  const long = "fix: keep Windows paths on the wire when the checkout sits under a very long folder name that cannot fit one line";
  const gitlab = pr(9, {
    title: long,
    url: "https://gitlab.com/with-hide/hide/-/merge_requests/9",
    reference: { repository: { host: "gitlab", authority: "gitlab.com", path: "with-hide/hide" }, number: 9, key: "gitlab:with-hide/hide!9", label: "!9", url: "https://gitlab.com/with-hide/hide/-/merge_requests/9", checks_url: "", files_url: "" },
  });
  const { click, q, unmount } = await connect([pr(1, { title: long }), gitlab]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    const head = q("[data-phone-pr-page] > header")!;
    expect(head.querySelector("h1")!.textContent).toBe("#1");
    expect(head.querySelector("[data-phone-pr-branch]")!.textContent!.replace(/\s+/g, " ").trim()).toBe("feat/change-1 → main");
    expect(head.querySelector("[data-phone-pr-github]")!.getAttribute("aria-label")).toBe("Open on GitHub");
    expect(head.querySelector("[data-phone-back]")!.getAttribute("data-phone-back")).toBe("prs");
    // The title is the body's first line, never the head's, and the state chip follows it.
    expect(head.textContent).not.toContain(long);
    const title = q("[data-phone-pr-title]")!;
    expect(title.textContent).toBe(long);
    expect(head.contains(title)).toBe(false);
    expect(title.nextElementSibling!.getAttribute("data-phone-pr-pill")).toBe("mergeable");

    await click('[data-phone-back="prs"]');
    await click(`[data-phone-pr="${keyOf(9)}"]`);
    expect(q("[data-phone-pr-page] > header h1")!.textContent).toBe("!9");
    expect(q("[data-phone-pr-github]")!.getAttribute("aria-label")).toBe("Open on GitLab");
    expect(q("[data-phone-pr-github]")!.getAttribute("href")).toBe("https://gitlab.com/with-hide/hide/-/merge_requests/9");
  } finally {
    await unmount();
  }
});

it("asks once with nothing preselected, sends one merge for the head and method it showed, and the same press again reuses its request id", async () => {
  const { click, sent, q, serve, unmount } = await connect([pr(1)]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    await click("[data-phone-pr-merge]");
    const sheet = q("[data-phone-pr-confirm]")!;
    expect(sheet.getAttribute("data-phone-pr-confirm")).toBe("merge");
    expect(sheet.textContent).toContain("Merge PR #1 into main?");
    // Neither button holds the keyboard, and nothing was sent by opening the question.
    expect(sheet.contains(document.activeElement) && document.activeElement !== sheet).toBe(false);
    expect(sent("merge_pr")).toHaveLength(0);

    await click("[data-phone-pr-confirm-no]");
    expect(q("[data-phone-pr-confirm]")).toBeNull();
    expect(sent("merge_pr")).toHaveLength(0);

    await click("[data-phone-pr-merge]");
    await click("[data-phone-pr-confirm-yes]");
    expect(sent("merge_pr")).toHaveLength(1);
    const first = sent("merge_pr")[0]!;
    expect(first).toMatchObject({ type: "merge_pr", pr: "p1#1", head: HEAD, method: "squash" });
    // The button shows the merge going out and cannot be pressed again.
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).disabled).toBe(true);

    // hided could not say whether it sent: the press goes again under the same id.
    await serve({ type: "pr_result", request_id: first.request_id as string, action: "merge_pr", pr: "p1#1", ok: false, reason: "in_flight" });
    expect(q("[data-phone-pr-notice]")).not.toBeNull();
    await click("[data-phone-pr-merge]");
    await click("[data-phone-pr-confirm-yes]");
    expect(sent("merge_pr")).toHaveLength(2);
    expect(sent("merge_pr")[1]!.request_id).toBe(first.request_id);
  } finally {
    await unmount();
  }
});

it("closes the confirmation without sending when the head moved while it was open, and says so when hided refuses a head the list moved past", async () => {
  const { click, sent, q, serve, prs, unmount } = await connect([pr(1)]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    await click("[data-phone-pr-merge]");
    expect(q("[data-phone-pr-confirm]")).not.toBeNull();
    await prs([pr(1, { card: card({ head: "b".repeat(40) }) })]);
    expect(q("[data-phone-pr-confirm]")).toBeNull();
    expect(sent("merge_pr")).toHaveLength(0);

    await click("[data-phone-pr-merge]");
    await click("[data-phone-pr-confirm-yes]");
    const request = sent("merge_pr")[0]!;
    expect(request.head).toBe("b".repeat(40));
    await serve({ type: "pr_result", request_id: request.request_id as string, action: "merge_pr", pr: "p1#1", ok: false, reason: "head_moved" });
    expect(q("[data-phone-pr-notice]")!.textContent).toContain("changed in the meantime");
    // A refusal that sent nothing is a new press: a new request id.
    await click("[data-phone-pr-merge]");
    await click("[data-phone-pr-confirm-yes]");
    expect(sent("merge_pr")[1]!.request_id).not.toBe(request.request_id);
  } finally {
    await unmount();
  }
});

it("words the merge queue where the repository has one, and sends no method for it", async () => {
  const queued = pr(1, { card: card({ merge: { methods: ["squash"], queue: true, can_merge: true } }) });
  const { click, sent, q, unmount } = await connect([queued]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    expect(q("[data-phone-pr-merge]")!.getAttribute("data-phone-pr-merge")).toBe("queue");
    expect(q("[data-phone-pr-merge]")!.textContent).toBe("Add to merge queue");
    await click("[data-phone-pr-merge]");
    expect(q("[data-phone-pr-confirm]")!.textContent).toContain("Add PR #1 to the main merge queue?");
    await click("[data-phone-pr-confirm-yes]");
    expect(sent("merge_pr")[0]).not.toHaveProperty("method");
  } finally {
    await unmount();
  }
});

it("shows what a refused or finished merge did in the desktop's words, and reads the card again on Look again", async () => {
  const refused = pr(1, { card: card({ write: { action: "merge", head: HEAD, method: "squash", phase: "failed", reason: "not_mergeable" } }) });
  const { click, sent, q, prs, unmount } = await connect([refused]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    expect(q("[data-phone-pr-write]")!.getAttribute("data-phone-pr-write-reason")).toBe("not_mergeable");
    // GitHub's refusal would only repeat, so Merge stays off until the card is read again.
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).disabled).toBe(true);
    await click("[data-phone-pr-look-again]");
    expect(sent("read_pr").at(-1)).toMatchObject({ pr: "p1#1", look_again: true });

    // Into a merge queue the pull request stays open and says it is queued; merged, its state changes and the buttons go.
    const done = card({ merge: { methods: ["squash"], queue: true, can_merge: true }, write: { action: "merge", head: HEAD, method: null, phase: "done", reason: null } });
    await prs([pr(1, { card: done, work: { ...pr(1).work!, queue: { state: "at", position: 1 } } })]);
    expect(q("[data-phone-pr-write]")!.textContent).toBe("Added to the merge queue");
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).disabled).toBe(true);
    await prs([pr(1, { state: "merged", badge: "merged", card: card({ write: { action: "merge", head: HEAD, method: "squash", phase: "done", reason: null } }) })]);
    expect(q("[data-phone-pr-pill]")!.getAttribute("data-phone-pr-pill")).toBe("merged");
    expect(q("[data-phone-pr-merge]")).toBeNull();
    expect(q("[data-phone-pr-delegate]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("names no merge method where the host merges by its own settings, and still sends the event's one method", async () => {
  const own = pr(1, { card: card({ merge: { methods: ["merge"], queue: false, can_merge: true, host_sets_method: true } }) });
  const { click, sent, q, unmount } = await connect([own]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    await click("[data-phone-pr-merge]");
    const sheet = q("[data-phone-pr-confirm]")!;
    expect(sheet.textContent).toContain(HEAD.slice(0, 7));
    expect(sheet.textContent).not.toContain("Merge commit");
    await click("[data-phone-pr-confirm-yes]");
    expect(sent("merge_pr")[0]).toMatchObject({ head: HEAD, method: "merge" });
  } finally {
    await unmount();
  }
});

it("shows a gitlab.com merge that set auto-merge only, or found the request budget spent, as its own outcome in the desktop's words", async () => {
  const { click, q, prs, unmount } = await connect([pr(1)]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    for (const reason of ["auto_merge", "budget_spent"] as const) {
      await prs([pr(1, { card: card({ write: { action: "merge", head: HEAD, method: "merge", phase: "failed", reason } }) })]);
      const shown = q("[data-phone-pr-write]")!;
      expect(shown.getAttribute("data-phone-pr-write-reason")).toBe(reason);
      // The words are the card's own, never the key.
      expect(shown.textContent).not.toContain("work.card.fail");
    }
  } finally {
    await unmount();
  }
});

it("hands a pull request to an agent with the desktop card's prompt, the remembered kind and model, and one request", async () => {
  const feedback: PhonePrFeedback = {
    request_id: "",
    pr_number: 1,
    phase: "ready",
    failed_checks: [{ name: "web-e2e", url: "https://ci.example/1" }],
    change_requests: [{ author: "tansfil", body: "Rename it" }],
    failure: null,
  };
  const { click, sent, q, serve, prs, unmount } = await connect([pr(1, { checkout: false })]);
  try {
    await click('[data-phone-tab="prs"]');
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    await click("[data-phone-pr-delegate]");
    expect(sent("start_sheet").at(-1)).toMatchObject({ open: true });
    const read = sent("read_pr_feedback")[0]!;
    expect(read).toMatchObject({ pr: "p1#1" });
    expect(q("[data-phone-pr-delegate-new-worktree]")).not.toBeNull();
    await serve(CATALOG);
    await prs([pr(1, { checkout: false })], project(), { ...feedback, request_id: read.request_id as string });

    // The prompt is the desktop card's (`delegatePrompt`), and the kind and model are what the desktop remembers.
    const prompt = q("[data-phone-pr-delegate-prompt]") as HTMLTextAreaElement;
    expect(prompt.value).toContain("Fix the failed CI and change requests of PR #1 (feat/change-1): Change 1");
    expect(prompt.value).toContain("- web-e2e https://ci.example/1");
    expect(prompt.value).toContain("- tansfil: Rename it");
    expect(q("[data-phone-pr-delegate-agent]")!.getAttribute("data-phone-pr-delegate-agent")).toBe("codex");
    expect(q("[data-phone-pr-delegate-agent]")!.textContent).toBe("gpt· high");
    expect(q("[data-phone-pr-delegate-branch]")!.textContent).toBe("feat/change-1");

    await typeInto(prompt, `${prompt.value}\nAlso update the docs.`);
    await click("[data-phone-pr-delegate-submit]");
    expect(sent("delegate_pr")).toHaveLength(1);
    const request = sent("delegate_pr")[0]!;
    expect(request).toMatchObject({ type: "delegate_pr", pr: "p1#1", kind: "codex", model: "gpt", effort: "high" });
    expect(request.prompt).toContain("Also update the docs.");

    // A refusal keeps what was edited; a start closes the sheet and says so on the page.
    await serve({ type: "start_result", request_id: request.request_id as string, ok: false, reason: "agent_start.unknown_model" });
    expect(q("[data-phone-pr-delegate-error]")).not.toBeNull();
    expect((q("[data-phone-pr-delegate-prompt]") as HTMLTextAreaElement).value).toContain("Also update the docs.");
    await click("[data-phone-pr-delegate-submit]");
    const again = sent("delegate_pr")[1]!;
    await serve({ type: "start_result", request_id: again.request_id as string, ok: true, reason: null, device_id: "local", pane_id: "p9" });
    expect(q("[data-phone-pr-delegate-sheet]")).toBeNull();
    expect(q("[data-phone-pr-delegated]")).not.toBeNull();
    expect(sent("start_sheet").at(-1)).toMatchObject({ open: false });
  } finally {
    await unmount();
  }
});

it("keeps the last list and page dimmed under the unreachable line, and turns Merge, hand-over and Look again off", async () => {
  const refused = pr(1, { card: card({ write: { action: "merge", head: HEAD, method: "squash", phase: "failed", reason: "unreachable" } }) });
  const { container, click, q, lose, lasts, unmount } = await connect([refused, pr(2)]);
  try {
    await click('[data-phone-tab="prs"]');
    await lose();
    expect(container.querySelector("[data-phone-unreachable], [aria-busy='true']")).toBeNull();
    await lasts();
    expect(container.querySelector("[data-phone-unreachable]")).not.toBeNull();
    expect(container.querySelectorAll("[data-phone-pr]")).toHaveLength(2);
    await click(`[data-phone-pr="${keyOf(1)}"]`);
    expect((q("[data-phone-pr-merge]") as HTMLButtonElement).disabled).toBe(true);
    expect((q("[data-phone-pr-delegate]") as HTMLButtonElement).disabled).toBe(true);
    expect((q("[data-phone-pr-look-again]") as HTMLButtonElement).disabled).toBe(true);
  } finally {
    await unmount();
  }
});

/** A page open on pull request 2090 of a computer that sends its files' lines, with one generated file beside the two it lists. */
async function onPrPage(over: { sends?: boolean } = {}) {
  const files = [...card().files!, { path: "web/pnpm-lock.yaml", additions: 9, deletions: 1, generated: true }, { path: "docs/paths.md", additions: 3, deletions: 0, generated: false }];
  const at = (head: string) => pr(2090, { card: card({ head, files, files_total: files.length }) });
  const page = await connect([at(HEAD)]);
  await page.serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", ...(over.sends === false ? {} : { pr_files: true }) });
  await page.click('[data-phone-tab="prs"]');
  await page.click(`[data-phone-pr="${keyOf(2090)}"]`);
  const last = () => page.sent("read_pr_file").at(-1) as { request_id: string; pr: string; head: string; file: string };
  const change = (status: PrFileChange["status"], more: Partial<PrFileChange> = {}): PrFileChange => ({ status, previous: null, generated: false, ...more });
  /** Answers the last file asked for with its lines, or with the state that says why there are none. */
  const lines = async (text: string, said: PrFileChange, truncated = false) => {
    const { request_id } = last();
    const size = new TextEncoder().encode(text).length;
    await page.serve({ type: "look_head", request_id, view_id: keyOf(2090), mode: "diff", size, total: size, truncated, chunks: size ? 1 : 0, change: said });
    if (size) await page.serve({ type: "look_chunk", request_id, seq: 0, data: btoa(text) });
    await page.serve({ type: "look_end", request_id, view_id: keyOf(2090) });
  };
  const result = (state: LookResultState, said?: PrFileChange) => page.serve({ type: "look_result", request_id: last().request_id, view_id: keyOf(2090), state, ...(said ? { change: said } : {}) });
  const shown = () => page.q(`${ON_VIEW} [data-phone-pr-file-page]`);
  const press = (path: string) => page.click(`${ON_VIEW} [data-phone-pr-file-open="${path}"]`);
  return { ...page, at, last, lines, result, change, shown, press };
}

const HUNKS = "@@ -1,2 +1,2 @@\n fn main() {\n-  old();\n+  new();\n";

it("opens a changed file's lines, goes to the next one from it and comes back to the pull request in one step", async () => {
  const page = await onPrPage();
  try {
    await page.press("hide-platform/src/path.rs");
    expect(page.sent("read_pr_file")).toEqual([{ type: "read_pr_file", request_id: expect.any(String), pr: keyOf(2090), head: HEAD, file: "hide-platform/src/path.rs" }]);
    expect(page.shown()!.querySelector("[data-phone-head-title]")!.textContent).toBe("path.rs");
    expect(page.shown()!.querySelector("[data-phone-head-line]")!.textContent).toMatch(/\+6 −2.*1\/3/);
    expect(page.shown()!.querySelector('[data-phone-look-lines="loading"]')).not.toBeNull();
    await page.lines(HUNKS, page.change("modified"));
    const drawn = [...page.shown()!.querySelectorAll("[data-phone-look-line]")].map((line) => line.getAttribute("data-phone-look-line"));
    expect(drawn).toEqual(["context", "removed", "added"]);

    await page.click(`${ON_VIEW} [data-phone-pr-file-next]`);
    expect(page.last().file).toBe("hided/src/mobile/wire.rs");
    expect(page.shown()!.textContent).not.toContain("new();");
    // The generated file between them is counted on the page and is no page of its own.
    await page.result("binary", page.change("modified"));
    await page.press("docs/paths.md");
    expect(page.last().file).toBe("docs/paths.md");
    expect(page.shown()!.querySelector("[data-phone-pr-file-place]")!.textContent).toBe("3/3");
    expect(page.shown()!.querySelector("[data-phone-pr-file-next]")).toBeNull();

    await page.click(`${ON_VIEW} [data-phone-back]`);
    expect(page.shown()).toBeNull();
    expect(page.q(`${ON_VIEW} [data-phone-pr-page]`)!.getAttribute("data-phone-pr-page")).toBe(keyOf(2090));
  } finally {
    await page.unmount();
  }
});

it("lists the files' names and counts alone from a computer that sends no lines", async () => {
  const page = await onPrPage({ sends: false });
  try {
    const row = page.q(`${ON_VIEW} [data-phone-pr-file="hide-platform/src/path.rs"]`)!;
    expect(row.textContent).toBe("hide-platform/src/path.rs+6−2");
    expect(page.q(`${ON_VIEW} [data-phone-pr-files] button`)).toBeNull();
    await act(async () => row.click());
    expect(page.sent("read_pr_file")).toEqual([]);
  } finally {
    await page.unmount();
  }
});

it("says what a file is over its lines, and why there are none, each in its own words", async () => {
  const page = await onPrPage();
  const words = () => page.shown()!.querySelector("[data-phone-look-lines]")!.getAttribute("data-phone-look-lines");
  const facts = () => page.shown()!.querySelector("[data-phone-pr-file-facts]")?.textContent;
  const host = () => page.shown()!.querySelector("[data-phone-pr-file-host]")?.getAttribute("href");
  const reopen = async () => {
    await page.click(`${ON_VIEW} [data-phone-back]`);
    page.store.patch({ prRead: null });
    await page.press("hide-platform/src/path.rs");
  };
  try {
    await page.press("hide-platform/src/path.rs");
    await page.lines(HUNKS, page.change("renamed", { previous: "hide-platform/src/paths.rs", generated: true }), true);
    expect(facts()).toMatch(/hide-platform\/src\/paths\.rs · /);
    expect(page.shown()!.querySelector("[data-phone-look-truncated]")).not.toBeNull();
    expect(host()).toBe("https://github.com/with-hide/hide/pull/2090");
    await reopen();
    await page.lines(HUNKS, page.change("deleted"));
    expect([facts(), words()]).toEqual([expect.stringMatching(/\S/), "code"]);
    await reopen();
    await page.lines("", page.change("renamed", { previous: "a.rs" }));
    expect(words()).toBe("no_lines");
    await reopen();
    await page.lines("", page.change("added"));
    expect(words()).toBe("empty");
    const said = new Set<string>();
    for (const [state, tag] of [["binary", "binary"], ["too_large", "too_large"], ["not_found", "gone"], ["unavailable", "failed"], ["device_unreachable", "device_unreachable"]] as const) {
      await reopen();
      await page.result(state);
      expect(words()).toBe(tag);
      said.add(page.shown()!.querySelector("[data-phone-look-lines]")!.textContent!);
    }
    expect(said.size).toBe(5);
  } finally {
    await page.unmount();
  }
});

it("says the pull request moved on, reads its card again and then the file at the new head", async () => {
  const page = await onPrPage();
  const next = "b".repeat(40);
  try {
    await page.press("hide-platform/src/path.rs");
    const reads = page.sent("read_pr").length;
    await page.result("head_moved");
    expect(page.shown()!.querySelector('[data-phone-look-lines="head_moved"]')).not.toBeNull();
    expect(page.sent("read_pr").slice(reads)).toEqual([expect.objectContaining({ pr: keyOf(2090), look_again: true })]);
    expect(page.sent("read_pr_file")).toHaveLength(1);
    await page.prs([page.at(next)]);
    expect(page.last()).toMatchObject({ head: next, file: "hide-platform/src/path.rs" });
    await page.lines(HUNKS, page.change("modified"));
    expect(page.shown()!.querySelector("[data-phone-pr-file-moved]")).not.toBeNull();
    expect(page.shown()!.querySelector('[data-phone-look-lines="code"]')).not.toBeNull();
  } finally {
    await page.unmount();
  }
});

it("asks for the file again at a press or as it is opened again when the card did not move with it", async () => {
  const page = await onPrPage();
  try {
    await page.press("hide-platform/src/path.rs");
    await page.result("head_moved");
    const reads = page.sent("read_pr").length;
    await page.click(`${ON_VIEW} [data-phone-pr-file-look-again]`);
    expect(page.sent("read_pr")).toHaveLength(reads + 1);
    expect(page.sent("read_pr_file")).toHaveLength(2);
    expect(page.last()).toMatchObject({ head: HEAD, file: "hide-platform/src/path.rs" });
    await page.result("head_moved");
    await page.click(`${ON_VIEW} [data-phone-back]`);
    await page.press("hide-platform/src/path.rs");
    expect(page.sent("read_pr_file")).toHaveLength(3);
    await page.lines(HUNKS, page.change("modified"));
    expect(page.shown()!.querySelector('[data-phone-look-lines="code"]')).not.toBeNull();
    // An answer of the file stands: opened again, it is shown and not asked for.
    await page.click(`${ON_VIEW} [data-phone-back]`);
    await page.press("hide-platform/src/path.rs");
    expect(page.shown()!.querySelector('[data-phone-look-lines="code"]')).not.toBeNull();
    expect(page.sent("read_pr_file")).toHaveLength(3);
  } finally {
    await page.unmount();
  }
});

it("says the pull request could not be read, with a way to read it again, when its card has no files and is not being read", async () => {
  const page = await onPrPage();
  try {
    await page.press("hide-platform/src/path.rs");
    const unread = page.at(HEAD);
    await page.prs([{ ...unread, card: { ...unread.card!, files: null, failed: ["files"] } }]);
    const reads = page.sent("read_pr").length;
    await page.click(`${ON_VIEW} [data-phone-look-lines-retry]`);
    expect(page.sent("read_pr").slice(reads)).toEqual([expect.objectContaining({ look_again: true })]);
  } finally {
    await page.unmount();
  }
});

it("asks again for the lines the lost connection cut off, once the computer is back", async () => {
  const page = await onPrPage();
  try {
    await page.press("hide-platform/src/path.rs");
    await page.lose();
    expect(page.shown()!.querySelector('[data-phone-look-lines="failed"]')).not.toBeNull();
    // Back in reach, the page asks without a press.
    await act(async () => { window.dispatchEvent(new Event("online")); });
    const socket = FakeSocket.instances.at(-1)!;
    expect(socket).not.toBe(page.socket);
    await act(async () => socket.onopen?.());
    await act(async () => socket.onmessage?.({ data: JSON.stringify({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", pr_files: true }) }));
    expect(socket.sent.filter((message) => message.type === "read_pr_file")).toEqual([expect.objectContaining({ pr: keyOf(2090), head: HEAD, file: "hide-platform/src/path.rs" })]);
  } finally {
    await page.unmount();
  }
});
