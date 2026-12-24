// A page an agent opened by a file path (`hide browser open out/mockup.html`) is that file in the session's
// conversation: its tile shows the file's title and first words, and a press goes to the page View while it is open,
// else opens the file as a page as a terminal's click on it does; a page opened by a web address keeps its page tile.
// On Desk the same file opens as its page on Desk's desk, from the tile or from its path in the agent's words.
// The open, the View and the page are the desktop host's, so only the native shell over a real pane proves them.
import { expect, type ElectronApplication, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { agentIn, withControl } from "../../web/e2e/daemon-actions";
import { claudeProjects, type FixtureRoot } from "../../web/e2e/pane-fixture";
import { compositorPresents } from "../../web/e2e/wait";
import { enterWorkspace } from "../../web/e2e/wire";
import { captureElectronWindow } from "./electron-window";
import { fitWindow, launchShell, startStack, test } from "./fixture";
import { finishNative } from "./native-teardown";
import { openBesideHideBot } from "../../web/e2e/hide-bot-room";

const TITLE = "대화 목업";
const PAGE = `<!doctype html><meta charset="utf-8"><title>${TITLE}</title><h1>선택지 A</h1><p>점이 글자 가운데에</p>`;
const ADDRESS = "https://example.com/report";

/** One finished turn of the fixture's Claude session whose shell calls ran `hide browser open`, each with the answer it printed. */
function appendOpens(fixture: FixtureRoot, sessionId: string, opens: { target: string; answer: string }[]): void {
  const at = (ms: number) => new Date(Date.parse("2026-10-01T09:05:00Z") + ms).toISOString();
  const records = [
    { type: "user", sessionId, timestamp: at(0), origin: { kind: "human" }, message: { role: "user", content: "목업 열어줘" } },
    ...opens.flatMap(({ target, answer }, index) => [
      { type: "assistant", sessionId, timestamp: at(100 + index * 10), message: { role: "assistant", content: [{ type: "tool_use", id: `open-${index}`, name: "Bash", input: { command: `hide browser open ${target}` } }] } },
      { type: "user", sessionId, timestamp: at(105 + index * 10), message: { role: "user", content: [{ type: "tool_result", tool_use_id: `open-${index}`, content: answer }] } },
    ]),
    { type: "assistant", sessionId, timestamp: at(900), message: { role: "assistant", content: [{ type: "text", text: "목업을 열었어요. `out/mockup.html`" }] } },
    { type: "system", subtype: "turn_duration", isSidechain: false, isMeta: false, sessionId, timestamp: at(901) },
  ];
  fs.appendFileSync(path.join(claudeProjects(fixture), "e2e", `${sessionId}.jsonl`), records.map((record) => `${JSON.stringify(record)}\n`).join(""));
}

/** What the core says of the window's focus mode. */
type FocusRest = { workspace_view?: { pair_mode?: { on?: boolean } } | null };

/** A View layout as the core holds it: areas of displays under splits. */
type AreaNode = { area: { displays: { id: string; title?: string | null }[] } } | { split: { first: AreaNode; second: AreaNode } };
/** The View layouts the core holds: the Workspace's in front and Desk's desk's. */
type LayoutRest = { workspace_view?: { layout?: { root: AreaNode } } | null; desk_view?: { layout: { root: AreaNode } } | null };

const displays = (node: AreaNode): { id: string; title?: string | null }[] => ("area" in node ? node.area.displays : [...displays(node.split.first), ...displays(node.split.second)]);

/** Whether page `id` of `layout` loaded: the host reported its title and the core recorded it, which its tab shows. */
const loaded = (layout: { root: AreaNode } | undefined, id: string) => (layout && displays(layout.root).some((display) => display.id === id && display.title === TITLE)) || undefined;

type PageRows = { browser_views?: { view_id: string; path: string; url?: string | null }[] };

/** The ids of the page Views the core holds. */
const pages = (rest: PageRows) => (rest.browser_views ?? []).map((view) => view.view_id);

/** The ids of the pages on Desk's desk that show the fixture's file. */
const deskPages = (rest: PageRows) => (rest.browser_views ?? []).filter((view) => view.path === `hide:desk/thread/${2 ** 52}` && view.url?.endsWith("/out/mockup.html")).map((view) => view.view_id);

test("a page opened by a file path is that file's tile in the conversation, opening its View while open and its file as a page once closed", async () => {
  // The family fixture's agent runs `hide` from inside its pane, as a real agent's call does.
  const stack = await startStack("conversation-file-page", { family: true });
  let app: ElectronApplication | undefined;
  const failures: unknown[] = [];
  try {
    const { fixture, run, daemon } = stack;
    const paneId = fixture.panes[0]!;
    const checkout = path.join(fs.realpathSync(fixture.root), "fixture");
    fs.mkdirSync(path.join(checkout, "out"), { recursive: true });
    fs.writeFileSync(path.join(checkout, "out", "mockup.html"), PAGE);
    await withControl(daemon, (control) => control.until((rest) => agentIn(rest, paneId)?.session_id === "fixture-one" || undefined, "a ready thread reader"));
    const shell = await launchShell(run.env);
    app = shell.app;
    const page: Page = shell.page;
    await fitWindow(app, { width: 1440, height: 1000 });
    await enterWorkspace(page, "fixture");

    // The agent opens the file as a page from its pane, as `hide browser open` does; its answer names the View.
    const hide = (...args: string[]) => fixture.runAs!(paneId)(args);
    const opened = await hide("browser", "open", "out/mockup.html");
    expect(opened.status, opened.out).toBe(0);
    const answer = opened.out.trim().split("\n").at(-1)!;
    const viewId = (JSON.parse(answer) as { value: { view_id: string } }).value.view_id;
    appendOpens(fixture, "fixture-one", [
      { target: "out/mockup.html", answer },
      { target: ADDRESS, answer: JSON.stringify({ ok: true, value: { view_id: "gone-page" } }) },
    ]);

    await page.locator(`[data-pane-conversation-toggle="${paneId}"]`).click();
    const cover = page.locator(`[data-pane-conversation="${paneId}"]`);
    await expect(cover).toContainText("목업을 열었어요.");
    const fileTile = cover.locator(`[data-desk-output="${viewId}"]`);
    const pageTile = cover.locator('[data-desk-output="gone-page"]');
    // The file's tile is a document's: its title and first words.
    await expect(fileTile.locator("[data-desk-tile-text]")).toContainText(TITLE);
    await expect(fileTile.locator("[data-desk-tile-text]")).toContainText("선택지 A");
    // A web address keeps its page tile: no file to read, its address as its name.
    await expect(pageTile.locator('[data-desk-tile-reason="none"]')).toBeVisible();
    await expect(pageTile).toContainText("example.com/report");
    await compositorPresents(page);
    const facts = { paneId, viewId, home: run.env.HOME, state: run.env.HIDE_STATE_DIR, provider: "synthetic Claude record, real hide browser open" };
    await captureElectronWindow(app, "conversation-file-page-tiles", facts);

    // While the View is open, the press goes to it beside the pane (focus mode), and opens no other page.
    await fileTile.locator("[data-desk-tile-open]").click();
    await withControl(daemon, (control) => control.until((rest) => ((rest as FocusRest).workspace_view?.pair_mode?.on === true && pages(rest).join() === viewId) || undefined, "the open View in focus mode beside its pane"));
    await expect(page.locator(`[data-view-tab-bar] [aria-selected=true][data-display="${viewId}"]`)).toBeVisible();

    // Once it closed, the press opens the file as a page, as a terminal's click on the path does.
    const closed = await hide("view", "close", viewId);
    expect(closed.status, closed.out).toBe(0);
    await withControl(daemon, (control) => control.until((rest) => pages(rest).length === 0 || undefined, "the page View closed"));
    // Focus mode ends with its View; the pane keeps its conversation in front.
    await expect(cover).toBeVisible();
    await fileTile.locator("[data-desk-tile-open]").click();
    const reopened = await withControl(daemon, (control) => control.until((rest) => pages(rest)[0], "the file opened again as a page"));
    expect(reopened).not.toBe(viewId);
    await withControl(daemon, (control) => control.until((rest) => loaded((rest as LayoutRest).workspace_view?.layout, reopened), "the reopened page's title"));
    await expect(page.locator(`[data-view-tab-bar] [data-display="${reopened}"]`)).toContainText(TITLE);
    await compositorPresents(page);
    await captureElectronWindow(app, "conversation-file-page-reopened", facts);

    // Desk's session panel draws the same tile; its View closed, the press opens the file as its page on Desk's desk, as a
    // terminal's click on it does.
    await page.locator("[data-open-settings]").click();
    await page.locator('[data-settings-tab="bots"]').click();
    const use = page.locator("[data-desk-use]");
    if ((await use.getAttribute("data-desk-use")) !== "true") await use.click();
    await expect(use).toHaveAttribute("data-desk-use", "true");
    await page.locator("[data-settings-close]").click();
    await page.locator('[data-sidebar-bot="hide"]').click();
    await openBesideHideBot(page, paneId, "electron");
    const panel = page.locator(`[data-desk-thread-panel="${paneId}"]`);
    const deskTile = panel.locator(`[data-desk-output="${viewId}"]`);
    await expect(deskTile.locator("[data-desk-tile-text]")).toContainText(TITLE);
    await deskTile.locator("[data-desk-tile-open]").click();
    const fromTile = await withControl(daemon, (control) => control.until((rest) => deskPages(rest)[0], "the file's page on Desk's desk"));
    await withControl(daemon, (control) => control.until((rest) => loaded((rest as LayoutRest).desk_view?.layout, fromTile), "the Desk page's title"));
    const deskTab = page.locator('[data-desk-tab-panel] [role="tab"][aria-selected="true"]');
    await expect(deskTab).toContainText(TITLE);
    await compositorPresents(page);
    await captureElectronWindow(app, "conversation-file-page-desk", facts);

    // Once that page closed, the file's path in the agent's words is a chip whose press opens the page there again.
    await deskTab.hover();
    await deskTab.getByRole("button", { name: `Close view ${TITLE}` }).click();
    await withControl(daemon, (control) => control.until((rest) => !deskPages(rest).includes(fromTile) || undefined, "the Desk page closed"));
    // The page took the session's place at the room's left (operator decision 2026-12-09, thread #66): it opens there again.
    await openBesideHideBot(page, paneId, "electron");
    await panel.locator('[data-desk-file-chip="project"]', { hasText: "mockup.html" }).click();
    const fromWords = await withControl(daemon, (control) => control.until((rest) => deskPages(rest)[0], "the file's page on Desk's desk again"));
    await withControl(daemon, (control) => control.until((rest) => loaded((rest as LayoutRest).desk_view?.layout, fromWords), "the Desk page's title again"));
    await expect(deskTab).toContainText(TITLE);
    await compositorPresents(page);
    await captureElectronWindow(app, "conversation-file-page-desk-words", facts);
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the app", () => app?.close()],
    ["stop the stack", () => stack.stop()],
  ]);
});
