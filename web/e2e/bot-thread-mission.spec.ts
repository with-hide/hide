import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { toPage } from "../../desktop/src/main/wirePath";
import { listedWorkspaces, type DeskMentions, type DeskSection, type DeskThreadsSection, type Workspace } from "../src/snapshot";
import { installAgentRunner } from "./agent-pane";
import { bundledExecutable } from "./bundled-app";
import { startFixture } from "./engine-fixture";
import { deskStore } from "./hide-bot-stack";
import { connectControl, useControl } from "./hided-control.mjs";
import { startHided } from "./hided-fixture";
import { fixtureExecutable } from "./platform-fixture";
import { git } from "./work-prs-fixture";

// Only a real seat, daemon and child pane together prove that a worker
// receives the thread's authority and writes relative to the chosen folder.
test("a bot thread runs hide mission in its own folder unless a project is selected @platform", async () => {
  test.setTimeout(150_000);
  const engine = await startFixture({ agents: false });
  const project = path.join(engine.root, "fixture");
  git(project, ["init"]);
  git(project, ["commit", "--allow-empty", "-m", "fixture"]);
  const repo = toPage(fs.realpathSync.native(project));
  let daemon = await startHided(engine, "bot-mission", undefined, {}, true);
  try {
    const name = "@agentclientprotocol/claude-agent-acp";
    const version = JSON.parse(fs.readFileSync("../contracts/desk-adapters/claude/package.json", "utf8")).dependencies[name];
    const dir = path.join(daemon.home, ".hide", "desk-adapters", "claude-" + version);
    const pkg = path.join(dir, "node_modules", name);
    // Desk starts the seat with the account environment. On Windows its
    // USERPROFILE can differ from daemon.home. Exchange files beside the
    // temporary adapter so neither process has to guess the other's home.
    const seat = path.join(pkg, "dist");
    fs.mkdirSync(seat, { recursive: true });
    fs.copyFileSync("../web/e2e/bot-mission-seat.cjs", path.join(seat, "index.js"));
    fs.writeFileSync(path.join(seat, "fixture.json"), JSON.stringify({ cli: bundledExecutable("hide"), repo }));
    fs.writeFileSync(path.join(pkg, "package.json"), JSON.stringify({ name, version }));
    fs.writeFileSync(path.join(dir, ".hide-installed"), "");
    fs.copyFileSync(process.execPath, path.join(engine.root, "bin", fixtureExecutable("node")));
    daemon = await daemon.restart((stateDir) => {
      fs.mkdirSync(path.join(stateDir, "desk", "threads"), { recursive: true });
      fs.writeFileSync(path.join(stateDir, "desk", "desk.json"), deskStore());
    });
    await useControl(await connectControl({ ...daemon, clientKind: "web" }), async (control) => {
      let sequence = 0;
      const call = (call: object) => control.send("desk_thread_call", { request_id: "test-" + ++sequence, call });
      const onboarding = (rest: Record<string, unknown>) => (rest.ui_state as { agent_onboarding?: string })?.agent_onboarding;
      await control.until((rest) => onboarding(rest) === "pending", "kit installed");
      control.send("agent_onboarding_apply", { agents: ["claude-code"], finish: true });
      await control.until((rest) => onboarding(rest) === "done", "onboarding");
      call({ bot_create: { name: "Reports", agent: "claude" } });
      await control.until((_, { desk: section }) => {
        const desk = section as DeskSection | null;
        return desk?.bots?.some((bot) => bot.id === "b1")
          && desk.agents.some((agent) => agent.id === "claude" && agent.state === "ready");
      }, "bot seat ready");
      // An empty catalog only means "no project" once the initial read has finished.
      await control.until((rest) => rest.git_worktrees_loading === false, "the project catalog read");
      const folder = path.join(daemon.stateDir, "desk", "bots", "b1");
      const run = async (step: string, mentions: object[] = []) => {
        const file = path.join(seat, step + ".json");
        call({ send: { bot: "b1", text: "exercise " + step, intent: "test-" + step, mentions } });
        await expect.poll(() => fs.existsSync(file), { timeout: 60_000 }).toBe(true); // wait-ok: seat starts a real worker and returns the CLI answers
        const answer = JSON.parse(fs.readFileSync(file, "utf8"));
        expect(answer.failure).toBeUndefined();
        expect(answer.created.ok, answer.created.error?.code).toBe(true);
        return answer;
      };
      const asWorker = installAgentRunner(engine, daemon.stateDir);
      const result = await run("folder");
      const target = toPage(fs.realpathSync.native(folder));
      expect(result.created).toMatchObject({ ok: true, value: { mission: { project: target } } });
      for (const refusal of [result.code, result.wait, result.destination]) {
        expect(refusal).toMatchObject({ ok: false, error: { code: "mission_needs_git" } });
      }
      expect(result.general).toMatchObject({ ok: true });
      expect(result.started).toMatchObject({ ok: true });
      expect(result.worker).toMatchObject({ ok: true, value: { project: target } });
      // A real child pane must write relative to the bot's folder and still
      // belong to the thread even though its workspace is absent from lists.
      const pane = result.worker.value.pane;
      const saved = await asWorker(pane)(["-e", "require('fs').writeFileSync('report.txt', 'done')"], { program: process.execPath });
      expect(saved.status).toBe(0);
      expect(fs.readFileSync(path.join(folder, "report.txt"), "utf8")).toBe("done");
      const navigator = await control.until((rest) => {
        const nav = rest.navigator as { workspaces: Workspace[]; agents: { pane_id: string; bot_owner?: { bot: string; thread: number } }[] };
        return nav.agents.some((row) => row.pane_id === pane && row.bot_owner) && nav;
      }, "worker in the bot thread");
      expect(navigator.agents.find((row) => row.pane_id === pane)?.bot_owner).toEqual({ bot: "b1", thread: 1 });
      expect(navigator.workspaces.find((row) => row.path === target)).toMatchObject({ registered: false, unlisted: true });
      expect(listedWorkspaces(navigator.workspaces).some((row) => row.path === target)).toBe(false);
      const projected = await control.until((_, sections) => {
        const mentions = sections.desk_mentions as DeskMentions | undefined;
        const thread = (sections.desk_threads as DeskThreadsSection | undefined)?.rows.find((row) => row.number === 1);
        const session = mentions?.sessions.find((row) => row.id === pane);
        return mentions && session && thread?.sessions && { mentions, session, thread };
      }, "the worker in mentions and its thread");
      expect(projected.mentions.projects.map((row) => row.id)).toContain(repo);
      expect(projected.mentions.projects.map((row) => row.id)).not.toContain(target);
      expect(projected.session.project).toBe("");
      expect(projected.thread.projects ?? []).toEqual([]);
      expect(result.created.value.mission.bot_folder_name).toBe("Reports");
      // The home stays plain. Only this change node names a Git repository.
      const nested = path.join(folder, "nested");
      fs.mkdirSync(nested);
      git(nested, ["init"]);
      git(nested, ["commit", "--allow-empty", "-m", "inside Desk"]);
      const scoped = await run("scoped");
      expect(scoped.created.value.mission.project).toBe(target);
      expect(scoped.nested).toMatchObject({ ok: false, error: { code: "mission_repo_unknown" } });
      expect(scoped.code).toMatchObject({ ok: true });
      const mentioned = await run("mentioned", [{ kind: "project", id: repo, name: "fixture" }]);
      expect(mentioned.created.value.mission.project).toBe(repo);
      expect(mentioned.code).toMatchObject({ ok: true });
      const id = mentioned.created.value.mission.workspace_id;
      call({ bot_edit: { id: "b1", project: id } });
      await control.until((_, { desk: section }) => (section as DeskSection | null)?.bots?.some((bot) => bot.id === "b1" && bot.project?.id === id), "default project");
      const fallback = await run("default");
      expect(fallback.created.value.mission.project).toBe(repo);
      expect(fallback.code).toMatchObject({ ok: true });
    });
  } finally {
    daemon.stop();
    engine.stop();
  }
});
