// Another computer's Settings copy this window's computer's settings there,
// once (docs/ui-behavior/settings.md, Copying settings from the window's
// computer; mission-121): two candidates paired by link on this Mac, the
// window's computer showing the server's screen. The header's button asks the
// window's computer, the preview dims what is already the same, the copy
// writes the chosen items into the server's own settings, and the result
// says how it ended. The window's own Settings have no such button.
// An e2e because the flow crosses the screen, the server's core, the two
// cores' own stream and the window's computer's core, which no unit test
// sees together.
import { expect, type ElectronApplication } from "@playwright/test";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { connectControl, useControl } from "../../web/e2e/hided-control.mjs";
import { fixtureExecutable } from "../../web/e2e/platform-fixture";
import { copyFixtureShim } from "../../web/e2e/shims/build";
import { pairCandidates } from "./device-lan-fixture";
import { connectHome, HIDE_CLI, isolate, launch, nodeOf, screenshot, test, type Isolated } from "./fixture";
import { finishNative } from "./native-teardown";

test.describe.configure({ timeout: 120_000 }); // wait-ok: two candidates start, pair and load a screen

/** A candidate that pairs by link on loopback only. */
function candidate(label: string, machine: string): Isolated {
  const run = isolate({}, label);
  run.env.HIDE_MACHINE_ID = machine;
  run.env.HIDE_PEER_DIRECT = "127.0.0.1:0";
  run.env.HIDE_RELAY_URL = "ws://127.0.0.1:9/ws";
  return run;
}

/** Both candidates run on this Mac; each names the other as an operator would. */
function rename(run: Isolated, device: string, name: string): void {
  const renamed = spawnSync(HIDE_CLI, ["device", "rename", device, name], { env: run.env, encoding: "utf8", timeout: 20_000 }); // wait-ok: a local rename answers at once
  expect(renamed.status, renamed.stderr).toBe(0);
}

type Mission = { ui_state?: { conductor_settings?: { concurrency?: number; default_strength?: string }; agent_sleep_after_hours?: number | null } };

test("the window's computer copies its settings onto the server whose Settings it shows", async () => {
  const server = candidate("copy-server", "copy-server");
  const window = candidate("copy-window", "copy-window");
  window.env.HIDE_DESKTOP_SYSTEM_LANGUAGE = "ko-KR";
  let app: ElectronApplication | null = null;
  const failures: unknown[] = [];
  try {
    const serverDaemon = await connectHome(server);
    const windowDaemon = await connectHome(window);
    await pairCandidates(serverDaemon, window);
    rename(window, "copy-server", "Mac mini");
    rename(server, "copy-window", "MacBook Pro");
    // The window's computer starts missions differently from the server's defaults.
    await useControl(await connectControl(windowDaemon), async (control) => {
      control.send("conductor_settings_set", { concurrency: 4, default_strength: "thorough" });
      control.send("agent_sleep_set", { after_hours: 2 });
      await control.until((rest) => (rest as Mission).ui_state?.conductor_settings?.concurrency === 4 && (rest as Mission).ui_state?.agent_sleep_after_hours === 2, "the window's computer's mission and sleep settings");
    });
    const launched = await launch(window.env);
    app = launched.app;

    // The window's own Settings copy nothing.
    await launched.page.locator("[data-open-settings]").click();
    await expect(launched.page.locator("[data-settings-page]")).toBeVisible();
    await expect(launched.page.locator("[data-settings-copy-open]")).toHaveCount(0);
    await launched.page.keyboard.press("Escape");

    const tile = launched.page.locator('[data-rail-tile="copy-server"]');
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://copy-server/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://copy-server/")!;
    await expect(screen.locator("[data-sidebar]").first()).toBeVisible();

    await screen.locator("[data-open-settings]").click();
    await screen.locator('[data-settings-tab="conductor"]').click();
    const button = screen.locator("[data-settings-copy-open]");
    await expect(button).toHaveText("MacBook Pro에서 설정 복사");
    await screenshot(screen, "settings-copy-button");
    await button.click();

    // The preview: the mission differs, the appearance is the same on two fresh candidates.
    const dialog = screen.locator('[data-settings-copy="preview"]');
    await expect(dialog.locator('[data-settings-copy-row="mission"]')).toContainText("동시 4개");
    await expect(dialog.locator('[data-settings-copy-row="sleep_after"]')).toHaveAttribute("data-settings-copy-same", "false");
    await expect(dialog.locator('[data-settings-copy-row="appearance"]')).toHaveAttribute("data-settings-copy-same", "true");
    await expect(dialog.locator('[data-settings-copy-group="not_copied"]')).toContainText("에이전트 로그인");
    const apply = dialog.locator("[data-settings-copy-apply]");
    await expect(apply).not.toHaveAttribute("data-settings-copy-apply", "0");
    await screenshot(screen, "settings-copy-preview");
    await apply.click();

    // The result: one success line, and the server's own settings now read as the window's computer's.
    const result = screen.locator('[data-settings-copy="result"][data-settings-copy-state="applied"]');
    await expect(result.locator("[data-settings-copy-copied]")).toContainText("복사됨");
    await expect(result.locator("[data-settings-copy-failed-item]")).toHaveCount(0);
    await screenshot(screen, "settings-copy-result");
    await useControl(await connectControl(serverDaemon), async (control) => {
      const copied = await control.until((rest) => ((rest as Mission).ui_state?.conductor_settings?.concurrency === 4 ? (rest as Mission) : false), "the server's mission settings after the copy");
      expect(copied.ui_state?.conductor_settings?.default_strength).toBe("thorough");
      expect(copied.ui_state?.agent_sleep_after_hours).toBe(2);
    });
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the window", async () => { await app?.close(); }],
    ["clean the window's computer", () => window.cleanup()],
    ["clean the server", () => server.cleanup()],
  ]);
});

/** Claude Code installed where the kit looks for it, the fixture's shim, so the store has a column to write into. */
function withClaude(run: Isolated): void {
  const bin = path.join(run.env.HOME!, ".local", "bin");
  fs.mkdirSync(bin, { recursive: true });
  copyFixtureShim("claude-shim", path.join(bin, fixtureExecutable("claude")));
  // The folder Claude Code makes on its first run, which the store writes into.
  fs.mkdirSync(path.join(run.env.HOME!, ".claude"), { recursive: true });
}

type StoreItem = { id: string; kind: string; name: string; source: { kind: string; url?: string }; empty_keys?: string[]; cells: { column: string; state: string; failure?: string | null }[] };
type StoreRest = { navigator?: { devices?: { id: string; kind: string; kit?: { store?: { items: StoreItem[]; previews: { id: string; at_unix_ms: number }[] } | null } }[] }; status?: { store_answers?: { request_id: string; state: string; outcomes: { refused?: unknown }[] }[] } };
const storeOf = (rest: unknown, node: string) => (rest as StoreRest).navigator?.devices?.find((device) => device.id === node && device.kind !== "remote")?.kit?.store ?? null;

/** One store request on the candidate's own machine, answered with nothing refused. */
async function changeStore(daemon: { origin: string; token: string }, node: string, changes: Record<string, unknown>[]) {
  const id = `copy-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
  return useControl(await connectControl(daemon), async (control) => {
    control.send("kit_store", { device_id: node, request_id: id, changes });
    return control.until((rest) => {
      const answer = (rest as StoreRest).status?.store_answers?.find((row) => row.request_id === id);
      if (!answer || answer.state === "pending") return false;
      if (answer.state !== "done" || answer.outcomes.some((outcome) => outcome.refused)) throw new Error(`store request refused: ${JSON.stringify(answer)}`);
      return storeOf(rest, node) ?? false;
    }, `store answer ${id}`, 90_000); // wait-ok: the kit's real pass, a git clone included
  });
}

/** A skill source read, then its one skill installed. */
async function installSkill(daemon: { origin: string; token: string }, node: string, source: Record<string, string>, name: string) {
  const read = await changeStore(daemon, node, [{ op: "inspect", source }]);
  const preview = [...read.previews].sort((a, b) => b.at_unix_ms - a.at_unix_ms)[0]!;
  await changeStore(daemon, node, [{ op: "install", preview: preview.id, names: [name] }]);
}

const GIT = ["-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"];
const KEY_VALUE = "copy-e2e-key-value-7c1d";

/** Every file under `dir` whose bytes hold `needle`. */
function holding(dir: string, needle: string): string[] {
  const hits: string[] = [];
  const walk = (folder: string) => {
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
      const file = path.join(folder, entry.name);
      if (entry.isDirectory()) walk(file);
      else if (entry.isFile() && fs.readFileSync(file).includes(needle)) hits.push(file);
    }
  };
  walk(dir);
  return hits;
}

// Skills & MCP is one item of the copy (mission-121): a git skill arrives by
// its address and the server's own git fetches it, a folder skill by its
// files, an MCP server without its key value, which the result leaves as a
// follow-up that opens the server's keys. The value never reaches the server.
test("the window's computer's skills and MCP servers arrive on the server as one item of the copy, with no key value", async () => {
  const server = candidate("store-server", "store-server");
  const window = candidate("store-window", "store-window");
  window.env.HIDE_DESKTOP_SYSTEM_LANGUAGE = "ko-KR";
  withClaude(server);
  withClaude(window);
  // A git skill in a bare repository both machines reach over file://, and a folder skill with a script.
  const sources = path.join(window.env.HOME!, "sources");
  const work = path.join(sources, "archify-work");
  fs.mkdirSync(path.join(work, "archify"), { recursive: true });
  fs.writeFileSync(path.join(work, "archify", "SKILL.md"), "---\nname: archify\ndescription: Draws architecture diagrams\n---\n");
  execFileSync("git", [...GIT, "init", "-q", "."], { cwd: work });
  execFileSync("git", [...GIT, "add", "."], { cwd: work });
  execFileSync("git", [...GIT, "commit", "-q", "-m", "first"], { cwd: work });
  execFileSync("git", [...GIT, "clone", "-q", "--bare", work, path.join(sources, "archify.git")], { cwd: sources });
  const folder = path.join(sources, "mine", "notes");
  fs.mkdirSync(path.join(folder, "scripts"), { recursive: true });
  fs.writeFileSync(path.join(folder, "SKILL.md"), "---\nname: notes\ndescription: Keeps notes\n---\n");
  fs.writeFileSync(path.join(folder, "scripts", "run.sh"), "#!/bin/sh\necho notes\n", { mode: 0o755 });
  let app: ElectronApplication | null = null;
  const failures: unknown[] = [];
  try {
    const serverDaemon = await connectHome(server);
    const windowDaemon = await connectHome(window);
    const serverNode = nodeOf(server.env);
    const windowNode = nodeOf(window.env);
    await pairCandidates(serverDaemon, window);
    rename(window, "store-server", "Mac mini");
    rename(server, "store-window", "MacBook Pro");
    for (const [daemon, node] of [[serverDaemon, serverNode], [windowDaemon, windowNode]] as const) {
      await useControl(await connectControl(daemon), async (control) => {
        control.send("kit_agent_set", { device_id: node, agent: "claude-code", enabled: true });
        await control.until((rest) => storeOf(rest, node) ?? false, "a store report with Claude Code on", 90_000); // wait-ok: the kit's first pass
      });
    }
    await installSkill(windowDaemon, windowNode, { kind: "git", url: `file://${path.join(sources, "archify.git")}` }, "archify");
    await installSkill(windowDaemon, windowNode, { kind: "folder", path: folder }, "notes");
    await changeStore(windowDaemon, windowNode, [{ op: "add_mcp", server: { name: "github", reach: { kind: "local", command: "npx", args: ["-y", "@modelcontextprotocol/server-github"], env: ["GITHUB_TOKEN"] } }, keys: { GITHUB_TOKEN: KEY_VALUE } }]);

    const launched = await launch(window.env);
    app = launched.app;
    const tile = launched.page.locator('[data-rail-tile="store-server"]');
    await expect(tile).toHaveAttribute("data-rail-connected", "true");
    await tile.click();
    await expect.poll(() => app!.context().pages().some((page) => page.url() === "hide-remote://store-server/")).toBe(true);
    const screen = app.context().pages().find((page) => page.url() === "hide-remote://store-server/")!;
    await expect(screen.locator("[data-sidebar]").first()).toBeVisible();
    await screen.locator("[data-open-settings]").click();
    await screen.locator("[data-settings-copy-open]").click();

    // The preview: one row finished on the server, counted, with its key line.
    const dialog = screen.locator('[data-settings-copy="preview"]');
    const row = dialog.locator('[data-settings-copy-group="finish"] [data-settings-copy-row="skills"]');
    await expect(row).toContainText("스킬 2개 · MCP 1개");
    await expect(row).toHaveAttribute("data-settings-copy-same", "false");
    await expect(dialog.locator('[data-settings-copy-follow-up="skills"]')).toHaveText("MCP 키 값은 빼고 복사 · Mac mini에서 다시 넣어요");
    await screenshot(screen, "settings-copy-store-preview");
    await dialog.locator("[data-settings-copy-apply]").click();

    // The result: the store copied, and the key left to type there.
    const result = screen.locator('[data-settings-copy="result"][data-settings-copy-state="applied"]');
    await expect(result.locator("[data-settings-copy-copied]")).toContainText("스킬·MCP", { timeout: 120_000 }); // wait-ok: the server's git clone and its kit pass
    await expect(result.locator("[data-settings-copy-failed-item]")).toHaveCount(0);
    await expect(result.locator('[data-settings-copy-todo="mcp_key"]')).toContainText("GITHUB_TOKEN");
    await screenshot(screen, "settings-copy-store-result");

    // The server holds each item as a copy leaves it: git by its address, the folder as a copy, the server with an empty key.
    await useControl(await connectControl(serverDaemon), async (control) => {
      const items = await control.until((rest) => {
        const held = storeOf(rest, serverNode)?.items ?? [];
        return held.length === 3 ? held : false;
      }, "the server's store after the copy", 60_000);
      expect(items.find((item) => item.name === "archify")?.source).toMatchObject({ kind: "git", url: `file://${path.join(sources, "archify.git")}` });
      expect(items.find((item) => item.name === "notes")?.source.kind).toBe("copy");
      expect(items.find((item) => item.name === "github")?.empty_keys).toEqual(["GITHUB_TOKEN"]);
      // Written into no agent until its key is typed there: Claude Code's cell says it failed, and none is on.
      const github = items.find((item) => item.name === "github")!;
      expect(github.cells.find((cell) => cell.column === "claude-code")?.state).toBe("failed");
      expect(github.cells.filter((cell) => cell.state === "on")).toEqual([]);
    });
    // Nor its files, its logs or its state: the value never crossed.
    expect([...holding(server.env.HOME!, KEY_VALUE), ...holding(server.env.HIDE_STATE_DIR!, KEY_VALUE)]).toEqual([]);

    // MCP 열기 opens that server's keys on the server's Skills & MCP page, which has no copy button.
    await result.locator('[data-settings-copy-open-mcp="github"]').click();
    await expect(screen.locator('[data-store-dialog="keys"]')).toBeVisible();
    await screenshot(screen, "settings-copy-store-keys");
    await screen.keyboard.press("Escape");
    await expect(screen.locator('[data-store-machine]')).toBeVisible();
    await expect(screen.locator("[data-store-copy]")).toHaveCount(0);
  } catch (error) {
    failures.push(error);
  }
  await finishNative(failures, [
    ["close the window", async () => { await app?.close(); }],
    ["clean the window's computer", () => window.cleanup()],
    ["clean the server", () => server.cleanup()],
  ]);
});
