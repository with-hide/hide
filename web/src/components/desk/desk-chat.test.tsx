// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, onTestFinished, vi } from "vitest";
import type { DeskItem } from "../../desk";
import { TooltipProvider } from "../ui/tooltip";
import { LinkOpenContext, type LinkOpener } from "../../linkOpen";
import { renderMarkdown } from "../../mobile/markdown";
import { DeskChat, FoundWords, MarkedText, noticeSettled, type DeskFound } from "./desk-chat";
import { useShellStore } from "../../store";

it("draws the bot's interim words on the rail and only the closing text in the reply body", async () => {
  const interim = "The session id was `agent-56611`; send to it by name.";
  const mission = { id: "mission-63", title: "결제 흐름 정리" };
  const answer = "편지를 보냈어요.";
  const reply: DeskItem = {
    kind: "reply", id: 14, agent: "claude", text: answer, at_ms: 1, state: "done", thought_ms: null, mentions: [], missions: [mission],
    lines: [
      { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "first", title: "List", status: "completed" } },
      { kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: `${interim} @mission(${mission.id} ${mission.title})` } } },
      { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "second", title: "Send", status: "completed" } },
    ], steps: {},
  };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={[reply]} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));

  expect(Array.from(container.querySelectorAll("[data-conversation-text]"), (row) => row.textContent)).toEqual([answer]);
  // Finished, its steps stand folded in one line over its answer (frame dqk_SRhC8M ③), which opens to them.
  const trail = container.querySelector<HTMLElement>("[data-conversation-turn-trail]")!;
  expect(trail.textContent).toBe("Used 2 tools");
  expect(container.querySelector("[data-rail-progress]")).toBeNull();
  await act(async () => trail.querySelector("button")!.click());
  const progress = container.querySelector("[data-rail-progress]");
  expect(progress?.textContent).toContain("send to it by name.");
  expect(progress?.querySelector("[data-desk-mission-mention]")?.textContent).toBe(mission.title);
  // The run before it is a step of its own and the one after it hangs under it, on one rail (frame dqk_SRhC8M ②).
  expect(progress?.getAttribute("data-rail-link")).toBe("up down");
});

// Conductor 2026-12-18 (mission-168): a long post of the operator's or of an outside writer folds to six lines, and the
// bot's long answer, a report or a table, always stands whole.
it("folds a long post of mine and of an automation, and never the bot's long answer", async () => {
  const long = Array.from({ length: 12 }, (_, at) => `${at + 1}번째 줄`).join("\n");
  const items: DeskItem[] = [
    { kind: "user", id: 1, text: long, at_ms: 1, mentions: [] },
    { kind: "reply", id: 2, agent: "claude", text: long, at_ms: 2, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
    { kind: "user", id: 3, text: long, at_ms: 3, mentions: [], author: { kind: "automation", id: "a1", name: "새 댓글 확인", day: "12-18" } },
  ];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // Every block lays out 12 lines of 20 px, as a browser would draw these words.
  const line = 20;
  const style = vi.spyOn(window, "getComputedStyle").mockReturnValue({ lineHeight: `${line}px`, fontSize: `${line}px` } as CSSStyleDeclaration);
  const height = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(12 * line);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    style.mockRestore();
    height.mockRestore();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  const folds = (selector: string) => [...container.querySelectorAll(selector)].map((one) => one.querySelector<HTMLElement>("[data-folded-words]")?.dataset.foldedWords ?? "whole");
  expect(folds("[data-desk-item='user']")).toEqual(["folded", "folded"]);
  expect(folds("[data-conversation-text]")).toEqual(["whole"]);
});

it("draws in the small ask window the rows the room draws, steps included", async () => {
  const call = (id: string, title: string, status: "completed" | "in_progress" = "completed") => ({ kind: "tool" as const, at: 0, call: { sessionUpdate: "tool_call" as const, toolCallId: id, title, status } });
  const items: DeskItem[] = [
    { kind: "user", id: 1, text: "창 읽어 줘", at_ms: 1, mentions: [] },
    { kind: "model", id: 2, model: "gateway-1", effort: "depth-2" },
    { kind: "reply", id: 3, agent: "claude", text: "읽었어요.", at_ms: 3, state: "done", thought_ms: 900, mentions: [], missions: [], lines: [call("a", "Read"), { kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "게시물을 보는 중" } } }, call("b", "Scroll")], steps: {} },
  ];
  const live = { text: "", lines: [call("c", "Press", "in_progress")], cut: 0, mentions: [], missions: [] };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const account = { id: "work", name: "Work", refused: null, models: [{ id: "gateway-1", label: "Team model" }], efforts: [{ id: "depth-2", label: "Deep" }] };
  const agents = [{ id: "claude", label: "Claude Code", state: "ready" as const, detail: null, signed_in: true, login_command: "", models: [], efforts: [], profiles: [account] }];
  const drawn = async (size: "desktop" | "window") => {
    await act(async () => root.render(
      <TooltipProvider>
        <DeskChat size={size} items={items} live={live} working={{ phase: "files", since: null }} jobs={{}} agents={agents} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
      </TooltipProvider>,
    ));
    return Array.from(container.querySelectorAll("[data-thread-row], [data-desk-item], [data-working-line]"), (one) => one.getAttribute("data-thread-row") ?? one.getAttribute("data-desk-item") ?? `working:${one.getAttribute("data-working-line")}`);
  };
  const room = await drawn("desktop");
  expect(room).toContain("model");
  const line = container.querySelector("[data-desk-item=model]")?.textContent;
  expect(line).toContain("Team model");
  expect(line).toContain("Deep");
  expect(room).toContain("working:files");
  expect(await drawn("window")).toEqual(room);
});

// mission-132 `find`: a find's hit in a Hide Bot thread lights its term where it first stands, in a reply's words, the
// operator's words or the first post, as a session's find lights its message, and brings it to the middle.
it("lights a find's hit in a reply, in the operator's words and in the first post, and brings it to the middle", async () => {
  const scrolled: string[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent ?? ""); };
  const items: DeskItem[] = [
    { kind: "user", id: 3, text: "포트를 바꿔 줘", at_ms: 1, mentions: [] },
    { kind: "reply", id: 4, agent: "claude", text: "Port 8080으로 바꿨어요.", at_ms: 2, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
  ];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const first = { item: 1, text: "배포 포트 점검", mentions: [], attachments: [], at_ms: 0, replies: 2 };
  const draw = (found: DeskFound) => root.render(
    <TooltipProvider>
      <DeskChat items={items} first={first} found={found} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  );
  const lit = () => Array.from(container.querySelectorAll("[data-desk-found] [data-markdown-lit]"), (one) => one.textContent);
  await act(async () => draw({ item: 4, term: "port", at: "1/3:4" }));
  expect(lit()).toEqual(["Port"]);
  expect(scrolled.at(-1)).toBe("Port");
  await act(async () => draw({ item: 3, term: "포트", at: "2/3:3" }));
  expect(lit()).toEqual(["포트"]);
  expect(container.querySelector("[data-desk-found] [data-desk-item='user']")).not.toBeNull();
  await act(async () => draw({ item: 1, term: "포트", at: "3/3:1" }));
  expect(lit()).toEqual(["포트"]);
  expect(container.querySelector("[data-desk-found]")?.hasAttribute("data-desk-thread-first")).toBe(true);
  expect(scrolled).toHaveLength(3);
});

// PRD external-connections B11-B13: while an outside connection reads the thread, the approval card says only Hide
// answers it; a connection's own post and the question it answered name it, never as the operator's.
it("says on an approval that only Hide answers it while a connection reads the thread, and names the connection's post and answer", async () => {
  const hermes = { kind: "connection" as const, id: "c1", name: "Hermes" };
  const items: DeskItem[] = [
    { kind: "ask", id: 2, question: "메일을 보낼까요?", choices: [], session: null, at_ms: 1, answer: { choice: null, text: "응", at_ms: 2, message: 3, author: hermes } },
    { kind: "user", id: 3, text: "응", at_ms: 2, mentions: [], author: hermes },
    { kind: "approval", id: 4, card: "command", command: "send-mail", folder: null, reason: null, state: "waiting", options: [], chosen: null, refusal: null },
  ] as DeskItem[];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const draw = (outsideReaches: boolean, posts = items) => act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={posts} jobs={{}} agents={[]} outsideReaches={outsideReaches} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  await draw(true);
  expect(container.querySelector("[data-desk-approval-hide-only]")).not.toBeNull();
  expect(container.querySelector('[data-post-author="connection"]')?.textContent).toContain("Hermes");
  expect(container.querySelector("[data-desk-ask-answered-by]")?.textContent).toBe("Hermes");
  // final3.html ③: the answered line reads the connection's words, its name and when, not the question.
  const answered = container.querySelector('[data-desk-ask-card="answered"]')!.textContent!;
  expect(answered).toContain("“응”");
  expect(answered).not.toContain("메일을 보낼까요?");
  expect(container.querySelector('[data-desk-ask-card="answered"] time')).not.toBeNull();
  await draw(false);
  expect(container.querySelector("[data-desk-approval-hide-only]")).toBeNull();

  const author = { kind: "operator" as const, from: "Muse" };
  await draw(false, [
    { kind: "ask", id: 5, question: "메일을 보낼까요?", choices: [], session: null, at_ms: 4, answer: { choice: null, text: "응", at_ms: 5, message: 6, author } },
    { kind: "user", id: 6, text: "응", at_ms: 5, mentions: [], author },
  ] as DeskItem[]);
  expect(container.querySelector("[data-desk-ask-answered-by]")?.textContent).toBe("Me · via Muse");
  expect(container.querySelector("[data-post-author-chip]")).toBeNull();
});

// S1 (PRD external-connections B44): one rule settles every notice once a later item of the thread answers it, so after a
// failed fetch and a successful 다시 받기 neither the 받는 중 line pulses nor 받지 못했어요 offers 다시 받기 above the answer.
it("settles a notice once a later item answers it: no action and no pulse, whatever its kind", async () => {
  const preparing = { kind: "notice", id: 1, notice: "preparing", agent: "claude", detail: null, at_ms: 1 };
  const failed = { kind: "notice", id: 2, notice: "install_failed", agent: "claude", detail: "npm failed", at_ms: 2 };
  const turn = { kind: "notice", id: 4, notice: "turn_failed", agent: "claude", detail: null, at_ms: 4 };
  const reply = { kind: "reply", id: 3, agent: "claude", text: "다 됐어요", at_ms: 3, state: "done", thought_ms: null, mentions: [], missions: [] };
  const items = [preparing, failed, reply] as unknown as DeskItem[];
  expect([0, 1, 2].map((index) => noticeSettled(items, index, false))).toEqual([true, true, false]);
  expect(noticeSettled([preparing] as unknown as DeskItem[], 0, false)).toBe(false);
  // A failed turn is settled by a message waiting to go too; another kind is not.
  expect(noticeSettled([turn] as unknown as DeskItem[], 0, true)).toBe(true);
  expect(noticeSettled([failed] as unknown as DeskItem[], 0, true)).toBe(false);
  // Hide's question about the work it cut settles the fetch that work waited on; a question of the bot's own does not.
  const ask = { kind: "ask", id: 5, question: "?", choices: [], session: null, at_ms: 5, answer: null };
  expect(noticeSettled([preparing, { ...ask, lost: { at_unix_ms: 5 } }] as unknown as DeskItem[], 0, false)).toBe(true);
  expect(noticeSettled([preparing, ask] as unknown as DeskItem[], 0, false)).toBe(false);

  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const draw = (shown: DeskItem[]) => act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={shown} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  const words = (kind: string) => container.querySelector<HTMLElement>(`[data-desk-notice="${kind}"] span`)!;
  await draw([preparing, failed] as unknown as DeskItem[]);
  expect(words("preparing").className).not.toContain("animate-pulse");
  expect(container.querySelector('[data-desk-notice="install_failed"] [data-desk-notice-action="reinstall"]')).not.toBeNull();
  await draw(items);
  expect(words("preparing").className).not.toContain("animate-pulse");
  expect(container.querySelector("[data-desk-notice-action]")).toBeNull();
  await draw([preparing] as unknown as DeskItem[]);
  expect(words("preparing").className).toContain("animate-pulse");
});

// Mission-132 thread-chips: a bot thread's working line has no owl, since the bot's face says who works, and a reply that
// names a thread in its words draws the thread's chip, which opens it.
it("draws a bot thread's working line without the owl and a thread its reply names as the thread's chip", async () => {
  const reply: DeskItem = { kind: "reply", id: 3, agent: "claude", text: "이어갈 만한 건 @thread(18 커리큘럼 정리)예요.", at_ms: 1, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} };
  const asked: DeskItem = { kind: "user", id: 4, text: "그럼 그걸로", at_ms: 2, mentions: [] };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const onMention = vi.fn();
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={[reply, asked]} live={{ text: "", lines: [], cut: 0, mentions: [], missions: [] }} working={{ phase: "thinking", since: null }} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={onMention} onHanded={noop} />
    </TooltipProvider>,
  ));

  expect(container.querySelector("[data-working-line]")).not.toBeNull();
  expect(container.querySelector("[data-working-owl]")).toBeNull();
  const chip = container.querySelector<HTMLElement>('[data-conversation-text] [data-mention-chip="thread"]')!;
  expect(chip.textContent).toBe("#18 커리큘럼 정리");
  await act(async () => chip.click());
  expect(onMention).toHaveBeenCalledWith({ kind: "thread", id: "18", name: "커리큘럼 정리" });
});

// mission-135 my-links: a web address in the operator's words is the link an answer draws (the same part, the same
// address) and a press on it reaches the same opener; a mention stays its chip, a find lights inside an address, and
// the words stay as typed.
it("draws a web address in the operator's words as an answer's link that opens through the link opener, keeping chips and the lit stretch", async () => {
  const short = "https://youtu.be/dQw4w9WgXcQ";
  const watch = "https://www.youtube.com/watch?v=9bZkp7q19f0&t=42s";
  const reddit = "https://www.reddit.com/r/rust/comments/1h8x2kq/what_is_the_most_underrated_crate_you_have_used_in_production_this_year/";
  const words = `이 두 영상 봐줘 ${short} 그리고 ${watch}.\n@project(proj-1 hide) 쪽 얘기는 ${reddit} 여기, 코드는 \`https://example.com/x\` 처럼 두고 javascript:alert(1) 은 링크 아님`;
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const opened: [string, boolean][] = [];
  const opener: LinkOpener = { open: (url, modifier) => opened.push([url, modifier]), modifier: (press) => press.metaKey || press.ctrlKey };
  const draw = (found: string | null) => root.render(
    <LinkOpenContext.Provider value={opener}>
      <TooltipProvider>
        <p data-words="mine"><MarkedText text={words} found={found} /></p>
        <div data-words="answer">{renderMarkdown(short)}</div>
      </TooltipProvider>
    </LinkOpenContext.Provider>,
  );
  await act(async () => draw(null));
  const mine = container.querySelector("[data-words='mine']")!;
  const links = Array.from(mine.querySelectorAll("a"));
  // Each address, and only an address the answer would link: the sentence's full stop and code stay words.
  expect(links.map((link) => [link.textContent, link.getAttribute("href")])).toEqual([[short, short], [watch, watch], [reddit, reddit]]);
  // The answer's own link part: the same element, look and address as the answer drawing the same address.
  const answer = container.querySelector("[data-words='answer'] a")!;
  expect(links[0]!.outerHTML).toBe(answer.outerHTML);
  // The words stay as typed around the chip, which keeps its place.
  expect(mine.querySelector("[data-mention-chip='project']")?.textContent).toContain("hide");
  expect(mine.textContent).toBe(words.replace("@project(proj-1 hide)", mine.querySelector("[data-mention-chip='project']")!.textContent!));

  await act(async () => links[2]!.click());
  links[1]!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, metaKey: true }));
  expect(opened).toEqual([[reddit, false], [watch, true]]);

  // A find's term inside an address lights inside the link, which still opens the whole address.
  await act(async () => draw("underrated"));
  const lit = Array.from(mine.querySelectorAll("[data-markdown-lit]"));
  expect(lit.map((one) => one.textContent)).toEqual(["underrated"]);
  expect(lit[0]!.closest("a")?.getAttribute("href")).toBe(reddit);
  expect(mine.querySelector("a[href*='reddit']")?.textContent).toBe(reddit);
});

// A room's post row draws its words with the same links; a post the row holds only the start of may end inside an
// address, which then is no link, since it would open a page the operator never named.
it("draws a room post's addresses as links, but not one its cut end runs into", async () => {
  const whole = "https://youtu.be/dQw4w9WgXcQ";
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const text = `영상 ${whole} 그리고 https://www.reddit.com/r/rust/comm`;
  await act(async () => root.render(<p><FoundWords text={text} term="영상" cut /></p>));
  expect(Array.from(container.querySelectorAll("a"), (link) => link.getAttribute("href"))).toEqual([whole]);
  expect(container.textContent).toBe(`${text}…`);
  expect(container.querySelector("[data-markdown-lit]")?.textContent).toBe("영상");
  await act(async () => root.render(<p><FoundWords text={text} term={null} /></p>));
  expect(Array.from(container.querySelectorAll("a"), (link) => link.textContent)).toEqual([whole, "https://www.reddit.com/r/rust/comm"]);
});

it("shows on an approval each command line the asked line would have Hide run, whole, and where: a plan's in the mission's folder (D3, mission-151)", async () => {
  const long = `pnpm --dir web test -- ${"src/very/long/path/test-file.test.ts ".repeat(8)}&& test -f done`;
  const items: DeskItem[] = [
    { kind: "approval", id: 4, card: "command", command: "hide mission plan --file plan.json", folder: "/repo", reason: null, state: "waiting", options: [], chosen: null, refusal: null, plan_runs: [long, "test -f /tmp/x"] },
  ] as DeskItem[];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} jobs={{}} agents={[]} outsideReaches={false} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  const runs = [...container.querySelectorAll("[data-desk-approval-run]")];
  expect(runs.map((run) => run.textContent)).toEqual([long, "test -f /tmp/x"]);
  // Whole: never folded or cut.
  expect(runs.every((run) => !run.className.includes("line-clamp") && !run.className.includes("truncate"))).toBe(true);
  // They run in the mission's checkout, not the line's folder.
  expect(container.querySelector('[data-desk-approval-runs-in="mission"]')?.textContent).toContain("Commands Hide runs in the mission's folder until one exits 0");
  expect(container.querySelector('[data-desk-approval-runs-in="folder"]')).toBeNull();
});

// Mission-163: the room's new-topic divider stands where the core placed it, between the answer before it and the message
// after it, with what stays; a command that starts the session over says so where it was written.
it("draws the new topic's divider in its place and the room's restart notice", async () => {
  const items = [
    { kind: "user", id: 1, text: "pay by card", at_ms: 1, mentions: [] },
    { kind: "reply", id: 2, agent: "claude", text: "Done", at_ms: 2, state: "done", thought_ms: null, mentions: [], missions: [] },
    { kind: "topic", id: 3, at_ms: 3 },
    { kind: "user", id: 4, text: "/clear", at_ms: 4, mentions: [] },
    { kind: "notice", id: 5, notice: "restart_in_room", agent: "claude", detail: null },
  ] as unknown as DeskItem[];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  const divider = container.querySelector<HTMLElement>("[data-desk-item='topic']")!;
  expect(divider.textContent).toContain("Start a new topic");
  expect(divider.textContent).toContain("Earlier messages and memories stay.");
  const text = container.textContent ?? "";
  expect(text.indexOf("Done")).toBeLessThan(text.indexOf("Start a new topic"));
  expect(text.indexOf("Start a new topic")).toBeLessThan(text.indexOf("/clear"));
  expect(container.querySelector("[data-desk-notice='restart_in_room']")?.textContent).toContain("Start a new topic");
});

// Mission-163 review round 2: a pick that could not open says so with the restart that goes on where the thread is.
it("offers the restart on a notice that a picked agent could not open", async () => {
  const items = [{ kind: "notice", id: 1, notice: "switch_failed", agent: "codex", detail: null }] as unknown as DeskItem[];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const onNoticeAction = vi.fn();
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} held={false} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={onNoticeAction} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  expect(container.querySelector("[data-desk-notice='switch_failed']")?.textContent).toContain("Could not open");
  const restart = container.querySelector<HTMLElement>("[data-desk-notice='switch_failed'] [data-desk-notice-action='restart']");
  expect(restart).not.toBeNull();
  await act(async () => restart!.click());
  expect(onNoticeAction).toHaveBeenCalled();
});

// round-3 (mission-169 S5, S13; review round 1): an automation's thread heads with its first run, which the page holds
// apart from its items (`first`); that run stands as its day line like every other, a quiet run folds, and the line
// under a run that could not check stands once, under its reply's last row, however many rows the reply is drawn as.
it("draws an automation thread's first run as its day line, folds quiet runs and puts a run's foot once under its reply", async () => {
  const DAY = 86_400_000;
  const author = (number: number, outcome: "unchecked" | "nothing") => ({ kind: "automation" as const, id: "a1", name: "인프런 질문 확인", day: "12-18", run: { number, outcome, note: outcome === "unchecked" ? "로그인 화면" : "없음" } });
  const first = { item: 1, text: "질문 게시판을 확인해 줘", mentions: [], attachments: [], at_ms: 0, replies: 4, author: author(1, "unchecked") };
  const items: DeskItem[] = [
    {
      kind: "reply", id: 2, agent: "claude", text: "로그인이 풀려 있어요.", at_ms: 1_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {},
      lines: [
        { kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "게시판을 열어 볼게요." } } },
        { kind: "tool", at: 0, call: { sessionUpdate: "tool_call", toolCallId: "open", title: "Open", status: "completed" } },
      ],
    } as DeskItem,
    { kind: "user", id: 3, text: "질문 게시판을 확인해 줘", at_ms: DAY, mentions: [], author: author(2, "nothing") },
    { kind: "reply", id: 4, agent: "claude", text: "새 질문 없음", at_ms: DAY + 1_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
    { kind: "user", id: 5, text: "질문 게시판을 확인해 줘", at_ms: 2 * DAY, mentions: [], author: author(3, "nothing") },
    { kind: "reply", id: 6, agent: "claude", text: "새 질문 없음", at_ms: 2 * DAY + 1_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} },
  ];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} first={first} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  // The first run is its day line, not the post's words.
  expect(container.querySelector("[data-desk-thread-first='1'] [data-auto-run-day]")).not.toBeNull();
  expect(container.querySelector("[data-desk-thread-first='1'] [data-desk-user-words]")).toBeNull();
  // Its foot once, under the reply's last row.
  expect(Array.from(container.querySelectorAll("[data-auto-run-foot]"), (one) => one.getAttribute("data-auto-run-foot"))).toEqual(["miss"]);
  // The two quiet runs next to each other are one line; their replies are hidden.
  expect(container.querySelectorAll("[data-auto-run-quiet]")).toHaveLength(1);
  expect(container.textContent).not.toContain("새 질문 없음");
});

// The core marks the first run's outcome on the thread's head as on a later run's message: a first run that reported
// nothing folds, and one whose head carries no outcome ended without reporting and says so (정한 것 30).
it("folds a quiet first run and says a first run that never reported", async () => {
  const head = (run: { number: number; outcome?: "nothing" }) => ({ item: 1, text: "질문 게시판을 확인해 줘", mentions: [], attachments: [], at_ms: 0, replies: 1, author: { kind: "automation" as const, id: "a1", name: "인프런 질문 확인", day: "12-18", run } });
  const items: DeskItem[] = [{ kind: "reply", id: 2, agent: "claude", text: "새 질문 1개", at_ms: 1_000, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} }];
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  const draw = (first: ReturnType<typeof head>) => act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} first={first} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  await draw(head({ number: 1 }));
  expect(container.querySelector("[data-desk-thread-first='1'] [data-auto-run-day]")).not.toBeNull();
  expect(container.querySelector("[data-auto-run-foot]")?.getAttribute("data-auto-run-foot")).toBe("unreported");
  await draw(head({ number: 1, outcome: "nothing" }));
  expect(container.querySelector("[data-auto-run-foot]")).toBeNull();
  expect(container.querySelectorAll("[data-auto-run-quiet]")).toHaveLength(1);
  expect(container.textContent).not.toContain("새 질문 1개");
});

// Review round 1 (3; the operator's 자동화 ⇄ 스레드 mockup, 9): a run pressed on the automation's screen opens its thread at its
// message, which a same-day run's thread does not draw: it goes to that run's reply instead of nowhere.
it("goes to a same-day run's reply when its own message is not drawn", async () => {
  const run = (id: number, at: number, number: number): DeskItem => ({ kind: "user", id, text: "질문 게시판을 확인해 줘", at_ms: at, mentions: [], author: { kind: "automation", id: "a1", name: "인프런 질문 확인", day: "", run: { number, outcome: "found" } } });
  const reply = (id: number, at: number, text: string): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms: at, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });
  const items: DeskItem[] = [run(3, 60_000, 2), reply(4, 61_000, "새 질문 1개")];
  const first = { item: 1, text: "질문 게시판을 확인해 줘", mentions: [], attachments: [], at_ms: 0, replies: 1, author: { kind: "automation" as const, id: "a1", name: "인프런 질문 확인", day: "", run: { number: 1, outcome: "found" as const } } };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const scrolled: Element[] = [];
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value(this: Element) { scrolled.push(this); } });
  const noted: string[] = [];
  const saved = useShellStore.getState().noteDiagnostic;
  useShellStore.setState({ noteDiagnostic: (line: string) => void noted.push(line) } as never);
  onTestFinished(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState({ noteDiagnostic: saved } as never);
    delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    vi.unstubAllGlobals();
  });
  const noop = () => undefined;
  await act(async () => root.render(
    <TooltipProvider>
      <DeskChat items={items} first={first} goTo={{ item: 3, press: 1 }} jobs={{}} agents={[]} onOpen={noop} onAnswer={noop} onCancel={noop} onRequeue={noop} onRetry={noop} onMission={noop} onApproval={noop} onAsk={async () => true} onNoticeAction={noop} onCopy={async () => true} onMention={noop} onHanded={noop} />
    </TooltipProvider>,
  ));
  expect(container.textContent, "the same-day run's own message is folded under its day").not.toContain("질문 게시판을 확인해 줘질문");
  expect(noted.filter((line) => line.startsWith("desk chat: no row draws"))).toEqual([]);
  expect(scrolled.some((one) => one.textContent?.includes("새 질문 1개")), "brought to its reply").toBe(true);
});
