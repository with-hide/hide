// The practice window (UI_BEHAVIOR.md, Practice window) on an isolated
// engine and hided: opened from the shell's Help menu, each chapter played once
// to its end with Enter alone, after which the chapter list reads it as seen
// from the progress the core kept, without a call to the system clipboard. The
// chapters run the shell's own components, so a change that moves what a step
// points at, presses or waits for stops that chapter's journey at that step and
// names it. A chapter started over from any step is the practice model's own
// test (`web/src/practice/restart.test.ts`), which replays every step of every
// chapter from a fresh world; the browser keeps what only a page can show: the
// button that starts a chapter over, the guide's button on one chapter, and the
// shell's screen coming back as it began.

import fs from "node:fs";
import path from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { clickClosingItsPage } from "./closing-click";
import { startFixture } from "./engine-fixture";
import { startHided, type Daemon } from "./hided-fixture";

test.describe.configure({ timeout: 180_000 });

/**
 * More presses than any chapter needs: its steps, the press that starts it, one that brings in a step's scene, one
 * past each waiting step once its beat came, and, where the clock is run ahead, one per beat; a practice that needs
 * more has stopped moving.
 */
const PRESSES_PER_CHAPTER = 40;

/**
 * Records each call a page makes to the system clipboard in `window.clipboardCalls`; the practice window makes none.
 * A call never reaches the real clipboard, so one the check catches has not already changed the operator's.
 */
function watchClipboard() {
  const calls: string[] = [];
  Object.assign(window, { clipboardCalls: calls });
  const board = navigator.clipboard;
  if (!board) return;
  for (const name of ["read", "readText", "write", "writeText"] as const) {
    if (!board[name]) continue;
    Object.defineProperty(board, name, { configurable: true, value: () => (calls.push(name), Promise.reject(new DOMException("The practice journey holds the clipboard", "NotAllowedError"))) });
  }
}

/** Where the practice window stands: the chapter list, or a chapter's step (or its end card) and how many events its world has answered. */
function practiceState(page: Page): Promise<string> {
  return page.evaluate(() => {
    const root = document.querySelector("[data-practice-chapter]");
    // A card pressed on the list opens what its chapter has the learner do, and its start plays it.
    const detail = document.querySelector("[data-practice-detail]")?.getAttribute("data-practice-detail");
    if (!root) return document.querySelector("[data-practice-hub]") ? (detail ? `hub~${detail}` : "hub") : "none";
    const layer = document.querySelector("[data-practice-layer]");
    // A step that opens on its scene reads as its own state until the guide comes in, which a press does.
    const step = layer?.hasAttribute("data-practice-ended") ? "ended" : `${layer?.getAttribute("data-practice-step")}${layer?.hasAttribute("data-practice-scene") ? "~scene" : ""}`;
    return `${root.getAttribute("data-practice-chapter")}:${step}:${root.getAttribute("data-practice-moves")}`;
  });
}

/**
 * Ends the moment a step ⏎ performed stays while its result is shown, the way the learner's ⏎ there does, so the
 * journey does not wait out the learner's pace; the press is made in the page only while the moment lasts, so it can
 * never land on the next step. Where the bubble shows no button (a palette is up), the moment is waited out.
 */
async function settled(practice: Page): Promise<void> {
  await practice.evaluate(() => document.querySelector<HTMLButtonElement>("[data-practice-layer][data-practice-settling] [data-practice-go]")?.click());
  await expect(practice.locator("[data-practice-settling]")).toHaveCount(0);
}

/**
 * Waits for the page to draw what the last change opened, two frames, before the next press: a person's next key
 * never lands in the frame a palette opened in, and a press there finds the palette's field not yet drawn.
 */
async function drawn(practice: Page): Promise<void> {
  await practice.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
}

/** One press of the guide: ⏎, or its bubble's button where the bubble shows one. */
type GuidePress = (practice: Page) => Promise<void>;
const pressEnter: GuidePress = (practice) => practice.keyboard.press("Enter");
/**
 * The bubble's button, as a mouse presses it, on every step that shows one: all but the chapter list, where ⏎ opens
 * the chosen chapter's card and then starts it, and an open palette, which hides the bubble's button and keeps ⏎ for itself.
 */
const pressButton: GuidePress = async (practice) => {
  const guiding = await practice.locator("[data-practice-layer]").count();
  // Before a step's scene is over there is no bubble yet, and ⏎ brings it in.
  if (!guiding || (await practice.locator("[data-palette], [data-practice-scene]").count())) return practice.keyboard.press("Enter");
  await practice.locator("[data-practice-layer] [data-practice-go]").click();
};

/** Opens the practice window from the shell's Help menu of an isolated stack, runs `journey` on it, and stops the stack. */
async function withPractice(page: Page, journey: (practice: Page, chapters: Locator) => Promise<void>): Promise<void> {
  await page.setViewportSize({ width: 1280, height: 800 });
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "practice");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await expect(page.locator("nav[data-sidebar]")).toHaveAttribute("data-sidebar", "projects", { timeout: 20_000 });

    await page.context().addInitScript(watchClipboard);
    await page.locator("[data-help-menu-trigger]").click();
    const opened = page.context().waitForEvent("page");
    await page.locator('[data-help-item="practice"]').click();
    const practice = await opened;
    await practice.setViewportSize({ width: 1280, height: 800 });
    // The window is the shell's own origin with no token: it holds no daemon connection.
    expect(new URL(practice.url()).origin).toBe(daemon.origin);
    expect(new URL(practice.url()).hash).toBe("");

    const chapters = practice.locator("[data-practice-hub] [data-practice-hub-chapter]");
    await expect(chapters.first()).toBeVisible({ timeout: 20_000 });
    expect(await chapters.count()).toBeGreaterThan(1);
    // The bot chapters stand under their section's heading, after the others, from 봇 기본 to 외부 도구 연결.
    const bots = await practice.locator('[data-practice-hub-section="bots"] [data-practice-hub-chapter]').evaluateAll((cards) => cards.map((card) => card.getAttribute("data-practice-hub-chapter")));
    expect([bots[0], bots.at(-1)]).toEqual(["hide-bots", "bots"]);
    expect(await chapters.evaluateAll((cards, count) => cards.slice(-count).map((card) => card.getAttribute("data-practice-hub-chapter")), bots.length)).toEqual(bots);
    await journey(practice, chapters);
    // A journey that went back to Hide closed the window, and with it what is left to read.
    if (practice.isClosed()) return;
    // The shell answered, so the line that says progress is not being kept never showed.
    await expect(practice.locator("[data-practice-unsaved]")).toHaveCount(0);
    // Every copy the chapters made went to their worlds, and no paste read the operator's clipboard.
    expect(await practice.evaluate(() => (window as unknown as { clipboardCalls: string[] }).clipboardCalls)).toEqual([]);
  } finally {
    daemon?.stop();
    engine.stop();
  }
}

// B23: a fresh practice page has no daemon socket; replies stay in its world.
test("the pane conversation practice accepts a reply through the production composer", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "conversation");
    await pressTo(practice, "conversation", 2);
    const composer = practice.locator("[data-pane-conversation] [data-desk-composer-input]");
    await composer.fill("로그인 흐름을 확인해 주세요");
    await composer.press("Enter");
    await expect(practice.locator("[data-pane-conversation]")).toContainText("로그인 흐름을 확인해 주세요");
    await expect(composer).toHaveValue("");
  });
});

/**
 * Presses the guide (Enter, or `press`) in chapter `id` until its step `at` shows, each press waiting for the practice to move; null presses on until the chapter is left.
 * A step that waits on the world's own beat takes no Enter; `hurry`, given by a journey that faked the page's clock, runs it ahead there so the beat comes at once.
 */
async function pressTo(practice: Page, id: string, at: number | null, hurry: (() => Promise<void>) | null = null, press: GuidePress = pressEnter): Promise<void> {
  const layer = practice.locator(`[data-practice-chapter="${id}"] [data-practice-layer]`);
  for (let presses = 0; ; presses += 1) {
    const now = await practiceState(practice);
    if (!now.startsWith(`${id}:`)) return expect(at, `chapter ${id} was left before step ${at}`).toBeNull();
    if (at !== null && Number(await layer.getAttribute("data-practice-index")) >= at) return;
    if (presses >= PRESSES_PER_CHAPTER) await keepStall(practice);
    expect(presses, `the practice stopped moving at ${now}`).toBeLessThan(PRESSES_PER_CHAPTER);
    const waiting = (await layer.getAttribute("data-practice-waiting")) !== null;
    await drawn(practice);
    if (waiting && hurry) await hurry();
    else if (!waiting) await press(practice);
    try {
      await expect.poll(() => practiceState(practice), { message: `Enter at ${now} moved nothing`, timeout: 10_000 }).not.toBe(now);
    } catch (error) {
      await keepStall(practice);
      throw error;
    }
    await settled(practice);
  }
}

/** Keeps what the practice window showed where it stopped moving: its screen, and whether the step's target was there to press. */
async function keepStall(practice: Page): Promise<void> {
  const info = test.info();
  // Written under the test's own output folder, which CI keeps with the run's logs.
  await practice.screenshot({ path: info.outputPath("practice-stall.png") });
  const facts = await practice.evaluate(() => {
    const layer = document.querySelector("[data-practice-layer]");
    return {
      step: layer?.getAttribute("data-practice-step"),
      settling: layer?.hasAttribute("data-practice-settling"),
      waiting: layer?.hasAttribute("data-practice-waiting"),
      children: [...document.querySelectorAll("[data-agent-child]")].map((row) => row.getAttribute("data-agent-child")),
      trees: [...document.querySelectorAll("[data-pane-tree]")].map((tree) => `${tree.getAttribute("data-pane-tree")}:${tree.getAttribute("aria-expanded")}`),
      focused: document.querySelector("[data-pane-view][data-focused='true']")?.getAttribute("data-pane-view") ?? null,
    };
  });
  fs.writeFileSync(info.outputPath("practice-stall.json"), JSON.stringify(facts, null, 2));
}

/** Every chapter's id, one per file in `src/practice/chapters/`, as the practice lists them; each gets a journey of its own below. */
const CHAPTER_IDS = fs.readdirSync(path.resolve("src/practice/chapters")).filter((file) => file.endsWith(".ts")).map((file) => file.slice(0, -".ts".length));

/** Opens chapter `id`'s card on the list and presses its start, or its From the start where the card offers one and `fromStart` asks for it. */
async function playFromList(practice: Page, id: string, fromStart = false): Promise<void> {
  await practice.locator(`[data-practice-hub-chapter="${id}"]`).click();
  const detail = practice.locator(`[data-practice-detail="${id}"]`);
  await expect(detail).toBeVisible();
  const again = detail.locator("[data-practice-from-start]");
  await (fromStart && (await again.count()) ? again : detail.locator("[data-practice-play]")).click();
}

// One test per chapter, so a chapter whose steps grow takes its own time budget and shard rather than every chapter's.
// Each plays once: starting it over from any step is `restart.test.ts`, which replays every step of every chapter.
for (const id of CHAPTER_IDS) {
  test(`chapter ${id} plays to its end with Enter alone and the list then reads it as done`, async ({ page }) => {
    test.setTimeout(600_000);
    await withPractice(page, async (practice) => {
      // Chapter 0 waits seconds at a time for its Conductor, so its clock runs ahead on those steps.
      await practice.clock.install();
      const hurry = () => practice.clock.fastForward(5_000);
      const row = practice.locator(`[data-practice-hub-chapter="${id}"]`);
      await expect(row).toHaveAttribute("data-status", "new");
      await playFromList(practice, id);
      if (id === "bots") {
        const outside = practice.locator('[data-desk-glance-part="outside"]');
        await expect(outside).toBeVisible();
        const steps = await practice.locator("[data-practice-layer]").getAttribute("data-practice-steps");
        await pressTo(practice, id, Number(steps) - 1, hurry);
        await expect(outside.locator("[data-desk-outside-connection]")).toContainText("nightly");
        await expect(outside.locator("[data-access-invite]")).toHaveCount(0);
      }
      await pressTo(practice, id, null, hurry);
      if ((await practiceState(practice)) !== "hub") await practice.locator("[data-practice-hub-open]").click();
      await expect(row).toHaveAttribute("data-status", "done");
    });
  });
}

// The list is used by keyboard alone too: ⏎ opens the chosen chapter's card and the card's focused start button starts it.
// Every other journey here clicks both, so this is the one place a card that stops taking focus is caught.
test("Enter alone opens the chosen chapter's card on the list and starts it", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await expect.poll(() => practiceState(practice)).toBe("hub");
    await drawn(practice);
    await practice.keyboard.press("Enter");
    await expect.poll(() => practiceState(practice)).toMatch(/^hub~/);
    await drawn(practice);
    await practice.keyboard.press("Enter");
    await expect.poll(() => practiceState(practice)).toMatch(/^[a-z]+:/);
    await expect(practice.locator("[data-practice-layer]")).toBeVisible();
  });
});

// The guide is not part of the screen it teaches: a press on its button leaves the keyboard in the pane that held it,
// so a step whose chord acts where the keyboard is (⌘W closes that pane, ⌃⇥ starts from it) plays as ⏎ plays it.
// The agents chapter is the one that closes a tab and goes back to the one before.
test("the guide's button plays the agents chapter to its end as Enter does", async ({ page }) => {
  await withPractice(page, async (practice) => {
    const clock = practice.clock;
    await clock.install();
    await playFromList(practice, "agents");
    await pressTo(practice, "agents", null, () => clock.fastForward(5_000), pressButton);
    if ((await practiceState(practice)) !== "hub") await practice.locator("[data-practice-hub-open]").click();
    await expect(practice.locator('[data-practice-hub-chapter="agents"]')).toHaveAttribute("data-status", "done");
  });
});

// The chapter list's From the start: a chapter left part way is offered again from its first step, and the shell's
// screen is the one it began with, not the one the run before left.
test("a chapter started over from the list begins at its first step with the screen as it began", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "agents");
    const layer = practice.locator('[data-practice-chapter="agents"] [data-practice-layer]');
    await pressTo(practice, "agents", 1);
    await expect(practice.locator("[data-pane-view]")).toHaveCount(2);
    await practice.locator("[data-practice-hub-open]").click();
    await expect(practice.locator('[data-practice-hub-chapter="agents"]')).toHaveAttribute("data-status", "paused");
    await playFromList(practice, "agents", true);
    await expect(layer).toHaveAttribute("data-practice-index", "0");
    await expect(practice.locator("[data-pane-view]")).toHaveCount(1);
  });
});

test("Back over a step that changed the screen plays the chapter again up to that step as it began", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "agents");
    const layer = practice.locator('[data-practice-chapter="agents"] [data-practice-layer]');
    // The split is the step that changed the screen: a second terminal stands beside the agent.
    await pressTo(practice, "agents", 1);
    await expect(practice.locator("[data-pane-view]")).toHaveCount(2);
    // Back to the split: one pane, before anything was split.
    await layer.locator("[data-practice-back]").click();
    await expect(layer).toHaveAttribute("data-practice-index", "0");
    await expect(practice.locator("[data-pane-view]")).toHaveCount(1);
    await expect(layer.locator("[data-practice-back]")).toHaveCount(0);
  });
});

test("the bubble's Exit closes the practice from any step, keeping where the chapter stopped", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "overview");
    await pressTo(practice, "overview", 1);
    await clickClosingItsPage(practice.locator('[data-practice-chapter="overview"] [data-practice-exit]'));
    // The step reached went to the shell before the window went, so the list opened again offers to continue there.
    await page.locator("[data-help-menu-trigger]").click();
    const reopened = page.context().waitForEvent("page");
    await page.locator('[data-help-item="practice"]').click();
    const again = await reopened;
    await expect(again.locator('[data-practice-hub-chapter="overview"]')).toHaveAttribute("data-status", "paused", { timeout: 20_000 });
  });
});

test("the first chapter ends by asking what next, and Use Hide now closes the practice", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "mission");
    const layer = practice.locator('[data-practice-chapter="mission"] [data-practice-layer]');
    await pressTo(practice, "mission", Number(await layer.getAttribute("data-practice-steps")) - 1);
    await practice.keyboard.press("Enter");
    const choice = practice.locator('[data-practice-chapter="mission"] [data-practice-choice]');
    await expect(choice.locator("[data-practice-choice-way]")).toHaveCount(3);
    await clickClosingItsPage(choice.locator('[data-practice-choice-way="leave"]'));
  });
});

// The ⌘K step is done by what the palette showed, but the guide waits for it to close: opening it explains nothing of
// the next step over the open search.
test("the search step stays while the palette is open and moves on when it closes", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "overview");
    await pressTo(practice, "overview", 3);
    const layer = practice.locator('[data-practice-chapter="overview"] [data-practice-layer]');
    await expect(layer).toHaveAttribute("data-practice-step", "search");
    await drawn(practice);
    await practice.keyboard.press("Enter");
    await expect(practice.locator("[data-palette]")).toBeVisible();
    // The palette asked the core for sessions, which finished the step's work; the guide still names this step.
    await practice.waitForTimeout(1500);
    await expect(layer).toHaveAttribute("data-practice-step", "search");
    await expect(layer.locator(".pc-bubble")).toContainText(/Esc/);
    await practice.keyboard.press("Escape");
    await expect(practice.locator("[data-palette]")).toHaveCount(0);
    await expect(layer).toHaveAttribute("data-practice-step", "center");
  });
});

// docs/UI_BEHAVIOR.md, Code hosts: a gitlab.com project's merge request is drawn by its host on the real screens, in
// the list beside a GitHub pull request, on its card with no button gitlab.com does not offer, and in Settings' own row.
test("the GitLab chapter draws a gitlab.com merge request by its host beside a GitHub pull request", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "gitlab");
    const layer = practice.locator('[data-practice-chapter="gitlab"] [data-practice-layer]');
    await pressTo(practice, "gitlab", 1);
    await expect(layer).toHaveAttribute("data-practice-step", "mark");
    const merge = practice.locator('[data-pr="12"][data-pr-project="shop-api"]');
    await expect(merge.locator("[data-pr-mark]")).toHaveText("!12");
    await expect(practice.locator('[data-pr="41"][data-pr-project="web"] [data-pr-mark]')).toHaveText("#41");
    await pressTo(practice, "gitlab", 3);
    await expect(layer).toHaveAttribute("data-practice-step", "card");
    const card = practice.locator('[data-pr-card="12"][data-pr-card-project="shop-api"]');
    await expect(card.locator("[data-pr-card-number] [data-pr-mark]")).toHaveText("!12");
    await expect(card.locator("[data-pr-card-github]")).toHaveText("View on GitLab");
    await expect(card.locator("[data-pr-card-merge]")).toHaveCount(0);
    await expect(card).not.toContainText("GitHub");
    await pressTo(practice, "gitlab", 7);
    await expect(layer).toHaveAttribute("data-practice-step", "hosts");
    await expect(practice.locator("[data-settings-host]")).toHaveText([/^GitHub/, /^GitLab/]);
  });
});

test("the chapter list leads back to Hide, and a finished chapter stops on its end card", async ({ page }) => {
  await withPractice(page, async (practice) => {
    await playFromList(practice, "overview");
    await practice.locator('[data-practice-chapter="overview"] [data-practice-hub-open]').click();
    await expect(practice.locator("[data-practice-hub]")).toBeVisible();
    await expect(practice.locator("[data-practice-hub] [data-practice-leave]")).toBeVisible();
    await expect(practice).toHaveTitle(/Practice Hide|Hide 연습/);
    // The last step's button finishes the chapter on its end card, which lists the tasks and leads back to the list.
    await playFromList(practice, "overview");
    await pressTo(practice, "overview", 8);
    await practice.keyboard.press("Enter");
    const end = practice.locator('[data-practice-chapter="overview"] [data-practice-end]');
    await expect(end).toBeVisible();
    await expect(end.locator("li")).toHaveCount(3);
    await end.locator("[data-practice-end-hub]").click();
    await expect(practice.locator('[data-practice-hub-chapter="overview"]')).toHaveAttribute("data-status", "done");
  });
});

/** An isolated stack's shell, signed in, for `journey`; the stack stops after it. */
async function withShell(page: Page, journey: (origin: string) => Promise<void>): Promise<void> {
  await page.setViewportSize({ width: 1280, height: 800 });
  const engine = await startFixture();
  let daemon: Daemon | null = null;
  try {
    daemon = await startHided(engine, "practice-invite");
    await page.goto(`${daemon.origin}/#token=${daemon.token}`);
    await expect(page.locator("nav[data-sidebar]")).toHaveAttribute("data-sidebar", "projects", { timeout: 20_000 });
    await journey(daemon.origin);
  } finally {
    daemon?.stop();
    engine.stop();
  }
}

test("the sidebar's invitation brings the open practice window forward on the mission flow and goes once a chapter is opened", async ({ page }) => {
  await withShell(page, async () => {
    const invite = page.locator("[data-practice-invite]");
    await expect(invite).toBeVisible();
    // A practice window already open on its chapter list: the invitation plays the mission flow there, in the same window.
    await page.locator("[data-help-menu-trigger]").click();
    const opened = page.context().waitForEvent("page");
    await page.locator('[data-help-item="practice"]').click();
    const practice = await opened;
    await expect(practice.locator("[data-practice-hub]")).toBeVisible({ timeout: 20_000 });
    // Only opening the window is not practicing: the invitation stays until a chapter opens.
    await expect(invite).toBeVisible();
    await page.bringToFront();
    await page.locator("[data-practice-invite-open]").click();
    await expect(practice.locator('[data-practice-chapter="mission"]')).toBeVisible({ timeout: 20_000 });
    expect(page.context().pages()).toHaveLength(2);
    await expect(invite).toHaveCount(0);
    await page.reload();
    await expect(page.locator("nav[data-sidebar]")).toBeVisible({ timeout: 20_000 });
    await expect(invite).toHaveCount(0);
  });
});

test("the sidebar's invitation closed with its × stays closed after a reload", async ({ page }) => {
  await withShell(page, async () => {
    const invite = page.locator("[data-practice-invite]");
    await expect(invite).toBeVisible();
    await page.locator("[data-practice-invite-close]").click();
    await expect(invite).toHaveCount(0);
    await page.reload();
    await expect(page.locator("nav[data-sidebar]")).toBeVisible({ timeout: 20_000 });
    await expect(invite).toHaveCount(0);
    // The ways in that were there stay: the Help menu still opens the practice window.
    await page.locator("[data-help-menu-trigger]").click();
    await expect(page.locator('[data-help-item="practice"]')).toBeVisible();
  });
});
