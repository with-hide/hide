import { expect, test, type Page } from "@playwright/test";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { agentPane, reportedMarker } from "./agent-pane";
import { agentIn, sendKeys, tabOfPane, withControl } from "./daemon-actions";
import { startFixture, type AgentFixture } from "./engine-fixture";
import { seedLedger, startHided, type Daemon } from "./hided-fixture";
import { chord } from "./chords";
import { draftId, seedDraft, storedDrafts } from "./drafts";
import { nativeSessionId, prepareEngineWriter } from "./session-reader-fixture";
import { enterWorkspace, screenshot } from "./wire";
import { openBesideHideBot } from "./hide-bot-room";

// PRD desk-2-ui B2-B7, B19, B21, B28, B35, B36, B43, B44, B47 and PRD
// session-docs-and-assistant B41: Desk's room with a session opened beside it
// from ⌘K (a sidebar row goes to the session's tab, PRD Hide Bot 2 B22), ⌘J between that session and its Agent tab, a file of the
// desk saved without leaving a draft behind, the corner's notices above
// Desk's input boxes, a sleeping session woken from beside Desk, a child's
// ancestors in its head, Settings › 봇's switch, on in a new
// install, and the session's 뷰 N list (PRD desk-own-desk B21-B25). Each test
// starts one stack and asserts one contract.
//
// A Desk job is a spawn of Desk's own identity in the delivery ledger. Only
// Desk's agent makes one, and the stack runs none, so the fixture writes the
// spawn the core would have recorded (its shape is `coordination::started`'s
// `register` and `spawn`) for a real pane of the fixture's engine, while the
// daemon is down.

type Desk = { page: Page; engine: AgentFixture; daemon: Daemon; pane: string };

const digest = (value: string) => createHash("sha256").update(value).digest("hex");

/** The ledger with Desk registered and one completed spawn of Desk's whose child runs in `pane` on `session`. */
function deskLedger(node: string, pane: string, repo: string, session = "fixture-two"): unknown {
  const desk = { pane_id: "hide:desk", name: "hide:desk", kind: "hide", device_id: node, session: digest("hide:desk") };
  return {
    version: 1,
    next_id: 4,
    letters: [],
    watches: [],
    agents: [
      { id: "agent-1", name: "hide:desk", machine: node, host_scope: "hide", native_machine: "hide", session: "hide:desk", instance: "hide:desk", pane: "hide:desk", parent: null, origin: null, project: null, actor: desk, ended: false, forked: false },
      { id: "agent-3", name: "gallery-compare", machine: node, host_scope: "claude", native_machine: "claude", session, instance: pane, pane, parent: null, origin: "agent-1", project: repo, actor: { pane_id: pane, name: "gallery-compare", kind: "claude", device_id: node, session: digest(session) }, ended: false, forked: false },
    ],
    spawns: [
      { names: { workspace: "pending", tab: "pending" }, id: "spawn-2", parent: "agent-1", mode: "handoff", machine: null, intent: "desk-room-intent", name: "gallery-compare", kind: "claude", repo, branch: "main", requested_path: null, args: [], path: repo, pane, terminal: null, typed: 0, shell: null, child: "agent-3", completed: true, auto_watch_id: null, reserved_at_unix_ms: 1 },
    ],
    spawn_placement_revision: 1,
  };
}

/** Settings › 봇's switch, turned to `on` and closed again; every window follows the core without a restart. */
async function switchDesk(page: Page, on: boolean) {
  await page.locator("[data-open-settings]").click();
  await page.locator('[data-settings-tab="bots"]').click();
  const use = page.locator("[data-desk-use]");
  if ((await use.getAttribute("data-desk-use")) !== String(on)) await use.click();
  await expect(use).toHaveAttribute("data-desk-use", String(on));
  await page.locator("[data-settings-close]").click();
  await expect(page.locator("[data-settings]")).toHaveCount(0);
}

/**
 * A Workspace whose second pane is a session Desk started, Desk switched on,
 * and the page on Desk's room unless `open` is false. The sidebar lists an
 * agent's pane as its row, so a spec that presses a row runs the fixture's
 * stand-in agents (`agents`); its second agent resumes `fixture-two`, the
 * session the ledger names for Desk's spawn.
 */
async function startDesk(page: Page, name: string, open = true, agents = true): Promise<Desk> {
  const engine = await startFixture({ agents });
  const repo = path.join(engine.root, "fixture");
  let daemon = await startHided(engine, name);
  const pane = engine.panes[1];
  daemon = await daemon.restart((stateDir) => {
    seedLedger(stateDir, JSON.stringify(deskLedger(daemon.node, pane, repo)));
  });
  await page.goto("about:blank");
  await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
  await enterWorkspace(page, "fixture");
  if (!open) return { page, engine, daemon, pane };
  await switchDesk(page, true);
  await page.locator('[data-sidebar-bot="hide"]').click();
  await expect(page.locator("[data-desk-screen]")).toBeVisible();
  return { page, engine, daemon, pane };
}

const room = (page: Page) => page.locator("[data-desk-room]");
// An agent that needs a look is drawn in the sidebar's raised section and again in its project's tree (`projectRows`), so a
// row is the tree's, which stays whatever the agent needs; the raised copy comes and goes as the core says it does.
const row = (page: Page, pane: string) => page.locator(`[data-agent-open="${pane}"]:not([data-raised-group] *)`);

/** Opens `name` from the session's Explorer at the room's left, the desk taking the session's place, and gives its editor. */
async function openDeskFile(page: Page, desk: Desk, name: string) {
  await openBesideHideBot(page, desk.pane);
  await page.locator("[data-desk-session-files]").click();
  await page.locator(`[data-desk-tab-panel] [data-explorer-row$="/${name}"]`).dblclick();
  await expect(page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]')).toContainText(name);
  return page.locator("[data-desk-tab-panel] [data-editor-body] .cm-content");
}

test("a session opened in Hide Bot's room stands in its panel's 파일 tab, is marked on its sidebar row, Escape leaves it open, and the row's press goes to its own tab (PRD desk-2-ui B4, B6, B21; Hide Bot 2 B22; operator decisions 2026-12-09, 2026-12-18) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-beside");
  try {
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "overview");
    await openBesideHideBot(page, desk.pane);
    await expect(room(page)).toHaveAttribute("data-desk-room", "side");
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "files");
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    // It stands in the panel's 파일 tab, the conversation and the sidebar left uncovered (operator decision 2026-12-18; mission-168).
    await expect(page.locator(`[data-desk-session-panel] [data-desk-tab-panel="right"] [data-desk-left-session="${desk.pane}"] [data-desk-thread-panel="${desk.pane}"]`)).toBeVisible();
    await expect(page.locator("[data-desk-session-panel] [data-desk-glance]")).toHaveCount(0);
    await expect(page.locator("[data-desk-dim]")).toHaveCount(0);
    await expect(row(page, desk.pane)).toHaveAttribute("data-desk-beside", "true");

    await page.locator("[data-desk-chat-column] [data-desk-composer-input]").focus();
    await page.keyboard.press("Escape");
    await expect(room(page)).toHaveAttribute("data-desk-room", "side");
    await expect(row(page, desk.pane)).toHaveAttribute("data-desk-beside", "true");

    // Its ✕ closes it and gives the panel back to 개요, which it was opened over (design.md, Where a press opens).
    await page.locator("[data-desk-left-strip] [data-desk-panel-close]").click();
    await expect(page.locator("[data-room-panel]")).toHaveAttribute("data-room-panel", "overview");
    await expect(row(page, desk.pane)).not.toHaveAttribute("data-desk-beside", "true");

    await row(page, desk.pane).click();
    await expect(page.locator("[data-desk-screen]")).toHaveCount(0);
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();
    await expect(page.locator(`[data-pane-view="${desk.pane}"]`)).toHaveAttribute("data-focused", "true");
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("the session's 뷰 N list holds 볼 것 above 본 것, newest first, previews a row under the pointer, and a row opens on Desk's desk and turns seen (PRD desk-own-desk B21-B25)", async ({ page }) => {
  // e2e: the list is drawn from what the session's own `hide file open` made the core record, and the row's press opens it through the core.
  test.setTimeout(180_000);
  // The session runs the stand-in in a shell pane, so `hide file open` runs as that agent; Desk's spawn names its reported session.
  const engine = await startFixture({ agents: false });
  const repo = path.join(engine.root, "fixture");
  let daemon = await startHided(engine, "desk-room-views");
  try {
    fs.writeFileSync(path.join(repo, "notes.md"), "# Notes\n");
    fs.writeFileSync(path.join(repo, "plan.md"), "# Plan\n");
    const pane = engine.panes[0];
    const agent = await agentPane(engine, daemon.stateDir, pane);
    const session = fs.readFileSync(reportedMarker(engine.root, pane), "utf8");
    daemon = await daemon.restart((stateDir) => {
      seedLedger(stateDir, JSON.stringify(deskLedger(daemon.node, pane, repo, session)));
    });
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await switchDesk(page, true);
    await page.locator('[data-sidebar-bot="hide"]').click();
    // Opened while the operator is on Desk, away from the agent's pane, both wait to be looked at.
    for (const file of ["notes.md", "plan.md"]) {
      const answer = await agent(["file", "open", file]);
      expect(answer.status, answer.out).toBe(0);
    }
    await openBesideHideBot(page, pane);

    const chip = page.locator("[data-desk-views]");
    await expect(chip).toHaveAttribute("data-desk-views", "2");
    await expect(chip).toHaveAttribute("data-desk-views-unseen", "true");
    await chip.click();
    const list = page.locator("[data-desk-views-list]");
    const rows = list.locator("[data-desk-view-row]");
    await expect(list.locator("[data-desk-views-group]")).toHaveCount(1);
    await expect(rows).toHaveText([/plan\.md/, /notes\.md/]);
    await rows.nth(1).hover();
    await expect(page.locator("[data-desk-tile]")).toBeVisible();

    await rows.nth(1).click();
    await expect(list).toHaveCount(0);
    // The View takes the session's place at the left (operator decision 2026-12-09, thread #66).
    await expect(page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]')).toContainText("notes.md");
    await expect(page.locator("[data-desk-tab-panel] [data-desk-left]")).toHaveAttribute("data-desk-left", "views");

    await openBesideHideBot(page, pane);
    await chip.click();
    await expect(list.locator('[data-desk-views-group="to_look"]')).toContainText("1");
    await expect(list.locator('[data-desk-views-group="seen"]')).toContainText("1");
    await expect(rows).toHaveText([/plan\.md/, /notes\.md/]);
    await expect(rows.nth(0)).toHaveAttribute("data-desk-view-unseen", "true");
    await expect(rows.nth(1)).not.toHaveAttribute("data-desk-view-unseen", "true");
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("⌘J shows Desk's session's own terminal in place of its conversation, which keeps Escape and brings the conversation back, and its tab's ⌘J toggles the pane's conversation (operator decision 2026-12-01; pane-conversation-toggle B10) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-terminal");
  try {
    await openBesideHideBot(page, desk.pane);
    const panel = page.locator(`[data-desk-thread-panel="${desk.pane}"]`);

    // A file attached in the box stays through the terminal and back, as the words do (operator report 2026-12-02).
    await panel.locator("[data-desk-composer-input]").click();
    await page.keyboard.insertText("kept words");
    await panel.locator("[data-desk-composer-picker]").setInputFiles({ name: "shot.png", mimeType: "image/png", buffer: Buffer.from("png") });
    await expect(panel.locator('[data-desk-attachment="ready"]')).toHaveCount(1);

    // The pane's one terminal stands in the panel, Desk staying in front, and takes the keys typed there.
    await page.keyboard.press(chord("desk_terminal"));
    const terminal = page.locator(`[data-desk-session-terminal-view="${desk.pane}"]`);
    await expect(terminal.locator(".xterm-screen")).toBeVisible();
    await expect(page.locator("[data-workspace-screen]")).toHaveCount(0);
    // The head's switch is the pane head's conversation toggle, unpressed while the terminal shows.
    await expect(page.locator("[data-desk-session-terminal]")).toHaveAttribute("aria-pressed", "false");
    await page.keyboard.type("desk terminal keys");
    await expect(terminal.locator(".xterm-rows")).toContainText("desk terminal keys");
    await screenshot(page, "desk-session-terminal");
    // Escape is the agent's there, so the panel stays.
    await page.keyboard.press("Escape");
    await expect(terminal.locator(".xterm-screen")).toBeVisible();

    // ⌘J again: the conversation is back and its box has the keyboard.
    await page.keyboard.press(chord("desk_terminal"));
    await expect(panel).toBeVisible();
    await expect(terminal).toHaveCount(0);
    await expect(panel.locator("[data-desk-composer-input]")).toBeFocused();
    await screenshot(page, "desk-session-conversation");
    await expect(panel.locator("[data-desk-composer-input]")).toHaveValue("kept words");
    await expect(panel.locator('[data-desk-attachment="ready"]')).toHaveCount(1);
    await expect(panel.locator('[data-desk-attachment="ready"]')).toHaveAttribute("data-desk-attachment-kind", "image");

    // ↗ is the way to the session's own tab, where the same chord toggles the pane's conversation in place.
    await page.locator("[data-desk-session-own-tab]").click();
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();
    await expect(page.locator(`[data-pane-view="${desk.pane}"]`)).toHaveAttribute("data-focused", "true");

    await page.keyboard.press(chord("desk_terminal"));
    await expect(page.locator(`[data-pane-conversation="${desk.pane}"]`)).toBeVisible();
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();

    await page.keyboard.press(chord("desk_terminal"));
    await expect(page.locator(`[data-pane-conversation="${desk.pane}"]`)).toHaveCount(0);
    await expect(page.locator(`[data-pane-view="${desk.pane}"]`)).toHaveAttribute("data-focused", "true");
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("the session's Explorer opens a file on Desk's desk as its checkout's own document, ⌘S saves it, and no Workspace View takes it in (PRD desk-2-ui B19, B35, B36, desk-own-desk B2) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-file");
  try {
    const file = path.join(desk.engine.root, "fixture", "plan.md");
    fs.writeFileSync(file, "plan\n");
    const editor = await openDeskFile(page, desk, "plan.md");
    await expect(editor).toContainText("plan");
    await editor.click();
    await page.keyboard.press("ControlOrMeta+Home");
    await page.keyboard.press("End");
    await page.keyboard.type(" saved");
    await page.keyboard.press(chord("save_file"));
    await expect.poll(() => fs.readFileSync(file, "utf8")).toBe("plan saved\n");
    // Desk is still in front, and the Workspace's View never showed the file.
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    await expect(page.locator('[data-workspace-screen]:not([data-workspace-screen="hide:desk"]) [data-editor-path]')).toHaveCount(0);

    // A file the core cannot read is an unavailable tab, and Retry reads it once it can (PRD desk-own-desk B2).
    // A mode bit locks a file only for an account that is not root, on a system that has them.
    if (process.platform !== "win32" && process.getuid?.() !== 0) {
      const locked = path.join(path.dirname(file), "locked.md");
      fs.writeFileSync(locked, "unlocked\n");
      fs.chmodSync(locked, 0o000);
      await page.locator('[data-desk-tab-panel] [data-explorer-row$="/locked.md"]').dblclick();
      const retry = page.locator("[data-desk-tab-panel] [data-retry-unavailable]");
      await expect(retry).toBeVisible();
      fs.chmodSync(locked, 0o644);
      await retry.click();
      await expect(page.locator("[data-desk-tab-panel] [data-editor-body] .cm-content")).toContainText("unlocked");
    }

    // An HTML row opens as its page on Desk's desk, as the Workspace's Explorer opens it (mission-123 conv-marks).
    fs.writeFileSync(path.join(path.dirname(file), "mockup.html"), "<title>목업</title>");
    await page.locator('[data-desk-tab-panel] [data-explorer-row$="/mockup.html"]').dblclick();
    await expect(page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]')).toHaveAttribute("data-tab-kind", "browser");
    await withControl(desk.daemon, (control) => control.until((rest) => rest.browser_views?.some((view) => view.path === `hide:desk/thread/${2 ** 52}` && view.url?.endsWith("/mockup.html")) || undefined, "the file's page on Desk's desk"));
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("a file saved with ⌘S on Desk's desk leaves no unsaved draft in the browser, so a reload raises no draft notice (PRD desk-2-ui B36) @platform", async ({ page }) => {
  // e2e: the draft lives in the page's IndexedDB across a save through the core and a reload of the page.
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-saved-draft");
  try {
    const file = path.join(desk.engine.root, "fixture", "plan.md");
    fs.writeFileSync(file, "plan\n");
    const editor = await openDeskFile(page, desk, "plan.md");
    await expect(editor).toContainText("plan");
    await editor.click();
    await page.keyboard.press("ControlOrMeta+Home");
    await page.keyboard.press("End");
    await page.keyboard.type(" saved");
    // The edit is kept in the browser until it is saved, as a Workspace View keeps it. A draft names its file the
    // core's way, `/` between names on every system.
    const kept = async () => (await storedDrafts(page)).some((draft) => draft.path.endsWith("/plan.md"));
    await expect.poll(kept).toBe(true);
    await page.keyboard.press(chord("save_file"));
    await expect.poll(() => fs.readFileSync(file, "utf8")).toBe("plan saved\n");
    // The saved file's copy goes with the save that landed.
    await expect.poll(kept).toBe(false);

    await page.reload();
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();
    expect(await storedDrafts(page)).toEqual([]);
    await expect(page.locator("[data-draft-recovery]")).toHaveCount(0);
    await screenshot(page, "desk-room-saved-reload");
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("a draft notice stands above Desk's input boxes, never over them (PRD desk-2-ui B36, UI_BEHAVIOR Notices) @platform", async ({ page }) => {
  // e2e: whether the notice covers a box is the drawn layout of the real window, which jsdom does not lay out.
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-notice");
  try {
    // A draft of another host's document: kept for recovery, and its notice stays until the operator acts.
    const repo = path.join(desk.engine.root, "fixture");
    const elsewhere = `${repo}/plan.md`;
    await seedDraft(page, { id: draftId("host-another", repo, elsewhere, "local"), host: "host-another", device: "local", root: repo, path: elsewhere, contents: "other host\n", updated_at: 1 });
    await page.reload();
    await page.locator('[data-sidebar-bot="hide"]').click();
    await openBesideHideBot(page, desk.pane);
    const notice = page.locator("[data-draft-recovery]");
    await expect(notice).toBeVisible({ timeout: 20_000 }); // wait-ok: the stored drafts read once the reloaded page is live
    await screenshot(page, "desk-room-notice");

    // Desk's own box and the session's beside it are both drawn, and the notice covers neither.
    const boxes = page.locator("[data-desk-composer]");
    await expect(boxes).toHaveCount(2);
    const over = (a: Box, b: Box) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
    await expect.poll(async () => {
      const shown = (await notice.boundingBox())!;
      const drawn = await Promise.all((await boxes.all()).map(async (box) => (await box.boundingBox())!));
      return drawn.filter((box) => over(shown, box)).length;
    }).toBe(0);
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("Desk's box and the session's grow with their lines, stop at the composer's cap and scroll past it, their files on a row of their own above the words (mission-109) @platform", async ({ page }) => {
  // e2e: a box's height is the drawn layout of the real window (its text sizing), which jsdom does not lay out.
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-grow");
  try {
    const panel = page.locator(`[data-desk-thread-panel="${desk.pane}"]`);
    // Desk's box first; the session then opens at the room's left, over Desk's chat (operator decision 2026-12-09).
    const scopes = [async () => page.locator("[data-desk-chat-column]"), async () => { await openBesideHideBot(page, desk.pane); return panel; }];
    const height = async (input: ReturnType<Page["locator"]>) => (await input.boundingBox())!.height;
    const lines = async (count: number) => {
      for (let line = 0; line < count; line += 1) {
        await page.keyboard.press("Shift+Enter");
        await page.keyboard.insertText(`line ${line}`);
      }
    };
    for (const open of scopes) {
      const scope = await open();
      const input = scope.locator("[data-desk-composer-input]");
      await input.click();
      await page.keyboard.insertText("first");
      const one = await height(input);
      await lines(3);
      await expect.poll(() => height(input)).toBeGreaterThan(one);
      // Past the cap the box stands still and its words scroll inside it.
      await lines(12);
      await expect.poll(() => input.evaluate((box) => box.scrollHeight > box.clientHeight)).toBe(true);
      const capped = await height(input);
      await lines(2);
      expect(await height(input)).toBe(capped);

      await scope.locator("[data-desk-composer-picker]").setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from("# notes\n") });
      const file = scope.locator("[data-desk-attachment]").first();
      await expect(file).toBeVisible();
      await expect.poll(async () => {
        const [tile, words] = [(await file.boundingBox())!, (await input.boundingBox())!];
        return tile.y + tile.height <= words.y;
      }).toBe(true);
    }
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("past the composer's cap the caret's line stays in view after Shift+Enter, a paste and an @ pick, and a line written inside the view scrolls nothing, in Desk's box and the session's (mission-130 composer-caret) @platform", async ({ page }) => {
  // e2e: whether a line is in view is the real window's layout and scrolling, which jsdom does not have.
  // The budget is for `startDesk`, an engine, a daemon started twice and two stand-in agents, whose own waits can
  // together pass the default 30 s on a loaded runner; the steps after it only read the page.
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-caret");
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  try {
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: desk.daemon.origin });
    const panel = page.locator(`[data-desk-thread-panel="${desk.pane}"]`);
    // Desk's box draws a picked session as a chip; the session's text box holds its words. Desk's box first; the session
    // then opens at the room's left, over Desk's chat (operator decision 2026-12-09).
    const scopes = [[async () => page.locator("[data-desk-chat-column]"), 1], [async () => { await openBesideHideBot(page, desk.pane); return panel; }, 0]] as const;
    for (const [open, chips] of scopes) {
      const scope = await open();
      const input = scope.locator("[data-desk-composer-input]");
      // The words end where the caret stands, so its line shows when less than half a line is left under the view.
      const endShows = () => expect.poll(() => input.evaluate((box) => box.scrollHeight - box.clientHeight - box.scrollTop < parseFloat(getComputedStyle(box).lineHeight) / 2)).toBe(true);
      await input.click();
      for (let line = 0; line < 12; line += 1) {
        await page.keyboard.insertText(`line ${line}`);
        await page.keyboard.press("Shift+Enter");
      }
      await expect.poll(() => input.evaluate((box) => box.scrollTop)).toBeGreaterThan(0);
      await endShows();

      // The paste the operator makes: Desk's box inserts it from code, the session's text box by the browser itself.
      await page.evaluate(() => navigator.clipboard.writeText("pasted one\npasted two\npasted three\n"));
      await input.evaluate((box) => { box.scrollTop = 0; });
      await page.keyboard.press("ControlOrMeta+KeyV");
      await expect.poll(() => input.evaluate((box) => (box instanceof HTMLTextAreaElement ? box.value : box.textContent))).toContain("pasted three");
      await endShows();

      // A pick while the operator has scrolled up to read: its words land at the caret, out of view until shown.
      await page.keyboard.insertText("see @");
      await expect(page.locator("[data-desk-mention-popover] [role=option]").first()).toBeVisible();
      await input.evaluate((box) => { box.scrollTop = 0; });
      await page.keyboard.press("Enter");
      await expect(page.locator("[data-desk-mention-popover]")).toHaveCount(0);
      await endShows();

      // Stepping over a picked chip places the caret from code beside it: back over the space after it, then over
      // the chip and forward over it again.
      await expect(input.locator("[data-desk-token]")).toHaveCount(chips);
      await page.keyboard.press("ArrowLeft");
      for (const key of ["ArrowLeft", "ArrowRight"]) {
        await input.evaluate((box) => { box.scrollTop = 0; });
        await page.keyboard.press(key);
        await endShows();
      }
      await page.keyboard.press("ArrowRight");

      // A line started inside the view moves nothing.
      for (let line = 0; line < 4; line += 1) await page.keyboard.press("ArrowUp");
      const still = await input.evaluate((box) => box.scrollTop);
      await page.keyboard.press("Shift+Enter");
      expect(await input.evaluate((box) => box.scrollTop)).toBe(still);
    }
    expect(errors).toEqual([]);
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

type Box = { x: number; y: number; width: number; height: number };

test("a session beside Desk that sleeps in its own pane dims its conversation under 에이전트 깨우기 with no box, which wakes it in that pane (PRD desk-2-ui B43) @platform", async ({ page }) => {
  // e2e: the sleep and the wake are the engine ending and restarting the agent in its pane.
  test.setTimeout(150_000);
  const desk = await startDesk(page, "desk-room-sleep");
  try {
    await openBesideHideBot(page, desk.pane);
    const panel = page.locator(`[data-desk-thread-panel="${desk.pane}"]`);
    await expect(panel.locator("[data-desk-composer]")).toHaveCount(1);
    // Sleep agent from the session head's own pane menu: the agent ends and its pane stays.
    await page.locator(`[data-desk-session-menu="${desk.pane}"]`).click();
    const item = page.locator('[data-menu-item="sleep_agent"]');
    await expect(item).toBeEnabled({ timeout: 20_000 }); // wait-ok: the stand-in's session report, which makes it sleepable
    await item.click();

    await expect(panel.locator("[data-pane-sleep]")).toHaveAttribute("data-pane-sleep", /.+/, { timeout: 30_000 }); // wait-ok: the engine ending the agent
    await screenshot(page, "desk-room-sleep");
    const wake = panel.locator(`[data-agent-wake="${desk.pane}"]`);
    await expect(wake).toBeVisible();
    await expect(panel.locator("[data-pane-sleep]")).toHaveAttribute("data-pane-sleep", "sleeping");
    await expect(panel.locator("[data-thread-asleep]")).toHaveCount(1);
    await expect(panel.locator("[data-desk-composer]")).toHaveCount(0);
    await expect(page.locator("[data-desk-session-terminal]")).toHaveCount(0);

    await wake.click();
    await expect(page.locator("[data-desk-session-terminal]")).toBeVisible({ timeout: 40_000 }); // wait-ok: the agent started again in its pane
    await expect(panel.locator("[data-pane-sleep]")).toHaveCount(0);
    await expect(panel.locator("[data-desk-composer]")).toHaveCount(1);
    await screenshot(page, "desk-room-woke");
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});

test("a session beside Desk whose sleep closes its pane keeps its conversation under 에이전트 깨우기, which wakes it in a new pane beside Desk (PRD desk-2-ui B43)", async ({ page }) => {
  // e2e: the pane closes, the core keeps the sleeping session and the read conversation, and the wake starts a new pane.
  test.setTimeout(180_000);
  // Pi's sleep closes its pane and keeps a sleeping session to wake in a new one (`session-readers.spec.ts`). Its
  // stand-in reports its session for a Unix shell, so no Windows lane runs this.
  const engine = await startFixture({ agents: false });
  const daemon = await startHided(engine, "desk-room-pi-sleep", path.join(engine.root, "home"));
  try {
    const pane = engine.panes[0]!;
    const session = prepareEngineWriter(engine, "pi");
    await withControl(daemon, (control) => sendKeys(control, pane, "pi\r"));
    await expect.poll(() => fs.existsSync(session)).toBe(true);
    await withControl(daemon, (control) => control.until((rest) => (agentIn(rest, pane)?.session_id === nativeSessionId("pi") ? true : undefined), `${pane} on its pi session`, 30_000));
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await switchDesk(page, true);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await openBesideHideBot(page, pane);
    const panel = page.locator(`[data-desk-thread-panel="${pane}"]`);
    await expect(panel.locator("[data-desk-thread-lines]")).toBeVisible({ timeout: 30_000 }); // wait-ok: the core's first read of the Pi session file

    await page.locator(`[data-desk-session-menu="${pane}"]`).click();
    await expect(page.locator('[data-menu-item="sleep_agent"]')).toBeEnabled({ timeout: 20_000 }); // wait-ok: the agent row the pane menu reads
    await page.locator('[data-menu-item="sleep_agent"]').click();
    await withControl(daemon, (control) => control.until((rest) => (tabOfPane(rest, pane) === undefined ? true : undefined), `${pane} closed`, 30_000));
    const wake = panel.locator("[data-agent-wake]");
    await expect(wake).toBeVisible();
    await screenshot(page, "desk-room-pi-asleep");
    await expect(panel.locator("[data-desk-thread-lines]")).toBeVisible();
    await expect(page.locator("[data-desk-session-terminal]")).toHaveCount(0);

    await wake.click();
    const fresh = await withControl(daemon, (control) => control.until((rest) => ((rest.navigator as { agents?: { pane_id: string; agent_kind: string | null }[] } | undefined)?.agents ?? []).find((agent) => agent.agent_kind === "pi" && agent.pane_id !== pane)?.pane_id, "a fresh pi agent", 30_000));
    await expect(page.locator(`[data-desk-thread-panel="${fresh}"]`)).toBeVisible();
    await expect(page.locator("[data-desk-session-terminal]")).toBeVisible();
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("a child session beside Desk names its ancestors before its name, as its pane head does, and an ancestor's name opens it beside Desk (PRD desk-2-ui B47) @platform", async ({ page }) => {
  // e2e: the names hide by a container query, which only a laid-out page answers; the lineage is the core's from a real spawn.
  test.setTimeout(120_000);
  const engine = await startFixture({ family: true });
  const daemon = await startHided(engine, "desk-room-ancestors");
  try {
    const [parent, child] = engine.panes;
    await page.goto("about:blank");
    await page.goto(`${daemon.origin}/?probe=1#token=${daemon.token}`);
    await enterWorkspace(page, "fixture");
    await switchDesk(page, true);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await openBesideHideBot(page, child!);

    const head = page.locator("[data-desk-session-head]");
    const ancestor = head.locator(`[data-pane-return="${parent}"]`);
    await expect(head.locator("[data-desk-session-title]")).toHaveText("Agent two");
    // It stands in 파일 at the panel's width, where the head keeps only the ancestor's mark; the panel's `⤢` gives it the
    // room (operator decision 2026-12-18, mockup views-unify; mission-168).
    await page.locator("[data-room-panel-wide]").click();
    await screenshot(page, "desk-room-ancestors");
    await expect(ancestor.getByText("Agent one", { exact: true })).toBeVisible();
    // The parent opens on its terminal, as every way in opens a session (operator, thread #94, 2026-12-11).
    await ancestor.click();
    await expect(page.locator(`[data-desk-left-session="${parent}"] [data-desk-session-terminal-view="${parent}"]`)).toBeVisible();
    await expect(head.locator("[data-pane-return]")).toHaveCount(0);
  } finally {
    daemon.stop();
    engine.stop();
  }
});

test("Hide Bot is on in a new install, switching it off in the room goes back to the tab before it with Desk's session kept, and its switch shows it again without a restart (PRD external-connections B43, PRD session-docs-and-assistant B41) @platform", async ({ page }) => {
  test.setTimeout(120_000);
  const desk = await startDesk(page, "desk-room-switch", false, false);
  try {
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();
    await expect(page.locator('[data-sidebar-bot="hide"]')).toBeVisible();
    const front = await page.locator('[data-pane-view][data-focused="true"]').getAttribute("data-pane-view");
    // Desk's own session names no Hide Bot thread, so its head has no `#n` back to one (final.html ⑤).
    await expect(page.locator(`[data-pane-view="${desk.pane}"]`)).toBeVisible();
    await expect(page.locator(`[data-pane-view="${desk.pane}"] [data-pane-thread]`)).toHaveCount(0);
    await page.locator('[data-sidebar-bot="hide"]').click();
    await expect(page.locator("[data-desk-screen]")).toBeVisible();

    await switchDesk(page, false);
    await expect(page.locator("[data-desk-screen]")).toHaveCount(0);
    await expect(page.locator("[data-workspace-screen]")).toBeVisible();
    await expect(page.locator(`[data-pane-view="${front}"]`)).toHaveAttribute("data-focused", "true");
    await expect(page.locator('[data-sidebar-bot="hide"]')).toHaveCount(0);
    // The session Desk started stays, an ordinary session.
    await expect(page.locator(`[data-pane-view="${desk.pane}"]`)).toBeVisible();

    await switchDesk(page, true);
    await expect(page.locator('[data-sidebar-bot="hide"]')).toBeVisible();
  } finally {
    desk.daemon.stop();
    desk.engine.stop();
  }
});
