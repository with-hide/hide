// What's new scene for a mission across several repositories (1.4.3): one
// mission fixes a payment screen and its API, which live in two repositories of
// one folder, the front end `fe-a` and the back end `be-a`. The map's head
// names where each repository's results go (`be-a · main`, `fe-a · main`);
// each step's card leads its line with its own repository. Both steps start at
// once, each in its own repository; then each opens a pull request, and both
// are `#12`, told apart by the repository before the number (`be-a #12`,
// `fe-a #12`). Both merge, the check that waits on both runs, and the report
// closes the map. Drawn from the map's
// own parts and words (`MissionGraph`, `MissionNodeCard` with its branch line,
// `MissionDestinationTag`, `MissionGraphReport`); the work is an example, never
// the operator's, and nothing in it is pressed for real.

import { useMemo } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { MissionGraph } from "../../MissionGraph";
import { lookWord } from "../../missionParts";
import type { BranchLine } from "../../missionLine";
import type { NodeLook, StepTone } from "../../missions";
import type { MissionNodeKind, MissionNodeStatus, PrState } from "../../snapshot";
import { KindIcon } from "../kind-mark";
import { MissionGraphReport } from "../mission-graph-card";
import { MissionNodeBox, MissionNodeCard, type NodeCardFacts } from "../mission-node-card";
import { MissionDestinationTag } from "../mission-options";
import { SCENE_CSS, STAGE_SHAPE, type SceneProps } from "./scene";

/** One loop, in ms: the beats below fall inside it. */
export const MISSION_REPOS_LOOP_MS = 11_000;
/** Both steps start, each in its own repository. */
const STARTED = 1_000;
/** The back end's step opens its pull request, `be-a #12`. */
const BACK_PR = 3_000;
/** The front end's step opens its own `#12`, in `fe-a`. */
const FRONT_PR = 4_000;
/** The moment a still picture shows: both steps at work, two `#12`s told apart by their repositories. */
export const MISSION_REPOS_STILL_MS = 4_800;
/** Both pull requests merge; the check in the real app, which waits on both, starts. */
const MERGED = 6_200;
/** The check is done, and the report closes the map. */
const CHECKED = 8_400;

const STEPS = 3;
/** The pull request each repository opens: the same number, in two repositories. */
const PR = 12;
const DESTINATION = "main";

type Repo = "be-a" | "fe-a";
/** One step of the mission as the map reads it: the graph's fields and the card's. */
type SceneNode = {
  key: string;
  title: string;
  kind: MissionNodeKind;
  status: MissionNodeStatus;
  blocked: null;
  depends_on: string[];
  base_pr: number | null;
  repos: { key: Repo }[];
  prs: { number: number; repo: Repo }[];
};
/** The steps that change code, each in its own repository. */
type CodeStep = { repo: Repo; key: string; title: string; branch: string; now: string; agent: string };

/** Which beat `at` falls in, as the test and the gallery read it. */
function beatOf(at: number): string {
  if (at >= CHECKED) return "checked";
  if (at >= MERGED) return "merged";
  if (at >= FRONT_PR) return "both-pulls";
  if (at >= BACK_PR) return "back-pull";
  if (at >= STARTED) return "working";
  return "planned";
}

/** When the step in `repo` opened its pull request. */
const pulledAt = (repo: Repo) => (repo === "be-a" ? BACK_PR : FRONT_PR);

/** The step's state by `at`: planned, at work from the start, done once its pull request merged. */
function statusAt(at: number): MissionNodeStatus {
  if (at >= MERGED) return "done";
  return at >= STARTED ? "working" : "planned";
}

/** Its step cells by `at`: one more done each second of work, the step being worked lit, all done once merged. */
function tonesAt(at: number, repo: Repo): StepTone[] {
  if (at < STARTED) return Array.from({ length: STEPS }, () => "plan");
  if (at >= MERGED) return Array.from({ length: STEPS }, () => "done");
  const done = at >= pulledAt(repo) ? STEPS - 1 : Math.min(STEPS - 1, Math.floor((at - STARTED) / 1_200));
  return Array.from({ length: STEPS }, (_, index) => (index < done ? "done" : index === done ? "working" : "plan"));
}

/** The line at the card's foot: its repository, then its branch until its pull request opens, then `#12`, open, then merged; always to `main`. */
function lineAt(at: number, repo: Repo, branch: string): BranchLine {
  const pulled = at >= pulledAt(repo);
  const state: PrState | null = at >= MERGED ? "merged" : pulled ? "pending" : null;
  return {
    repo,
    mark: state ?? (at >= STARTED ? "branch" : "plan_pr"),
    pr: pulled ? { number: PR, more: 0 } : null,
    branch: { name: branch },
    plan: at >= STARTED ? null : "pr",
    direct: false,
    to: { kind: "branch", name: DESTINATION, elsewhere: false },
    person: null,
  };
}

export function MissionReposScene({ at }: SceneProps) {
  const { t } = useInterfaceTranslation();
  const status = statusAt(at);
  const steps: CodeStep[] = useMemo(() => [
    { repo: "be-a", key: "api", title: t("whatsNewScene.missionRepos.api"), branch: "m8/api", now: t("whatsNewScene.missionRepos.apiNow"), agent: "claude" },
    { repo: "fe-a", key: "screen", title: t("whatsNewScene.missionRepos.screen"), branch: "m8/screen", now: t("whatsNewScene.missionRepos.screenNow"), agent: "codex" },
  ], [t]);
  // The check in the real app, in no repository of its own: it waits on both steps, then runs once they merged.
  const check = { key: "check", title: t("whatsNewScene.missionRepos.check"), now: t("whatsNewScene.missionRepos.checkNow") };
  const checkStatus: MissionNodeStatus = at >= CHECKED ? "done" : at >= MERGED ? "working" : "planned";
  const nodes: SceneNode[] = [
    ...steps.map((step): SceneNode => ({
      key: step.key, title: step.title, kind: "change", status, blocked: null, depends_on: [], base_pr: null,
      repos: [{ key: step.repo }],
      prs: at >= pulledAt(step.repo) ? [{ number: PR, repo: step.repo }] : [],
    })),
    { key: check.key, title: check.title, kind: "general", status: checkStatus, blocked: null, depends_on: steps.map((step) => step.key), base_pr: null, repos: [], prs: [] },
  ];
  const lookOf = (state: MissionNodeStatus): NodeLook => (state === "done" ? "done" : state === "working" ? "working" : "waiting");
  const facts = (state: MissionNodeStatus, tones: StepTone[], now: string, agent: string, branch: BranchLine | null): NodeCardFacts => ({
    look: lookOf(state), word: lookWord(lookOf(state), t), yours: false, issues: [], pace: state === "working" ? "working" : null, failed: false, gate: null, mergeDue: false,
    run: state === "planned" ? null : { agent, model: null, mark: null, from: "worker" },
    took: null, doing: null, wait: null, human: null, reason: null,
    steps: { source: state === "planned" ? "plan" : "worker", tones, now, planned: null },
    waits: null, branch, result: null, marks: null,
  });
  const checkTones: StepTone[] = checkStatus === "done" ? ["done", "done"] : checkStatus === "working" ? ["working", "plan"] : ["plan", "plan"];
  const done = at >= CHECKED;
  return (
    <div className={cn("relative flex flex-col overflow-hidden bg-background text-foreground", STAGE_SHAPE)} data-whats-new-scene="mission-repos" data-scene-beat={beatOf(at)} aria-hidden inert>
      <style>{SCENE_CSS}</style>
      {/* The map's head: the mission, then where each repository's results go (PRD mission-multi-repo D-18). */}
      <div className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xs border-b border-border px-md py-sm">
        <KindIcon kind="mission" className="size-(--size-icon) shrink-0" />
        <span className="min-w-0 truncate text-title font-semibold">{t("whatsNewScene.missionRepos.title")}</span>
        {steps.map((step) => <MissionDestinationTag key={step.repo} branch={DESTINATION} repo={step.repo} />)}
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-hidden p-md" data-scene-pulls={nodes.flatMap((node) => node.prs.map((pr) => `${pr.repo}#${pr.number}`)).join(",")}>
        <MissionGraph
          flow="down"
          mission={{ status: done ? "done" : "running", nodes }}
          selected={null}
          onSelect={noop}
          drawNode={(node) => {
            const step = steps.find((one) => one.key === node.key);
            const card = step
              ? <MissionNodeCard node={node} facts={facts(status, tonesAt(at, step.repo), step.now, step.agent, lineAt(at, step.repo, step.branch))} />
              : <MissionNodeCard node={node} facts={facts(checkStatus, checkTones, check.now, "claude", null)} />;
            return <MissionNodeBox nodeKey={node.key} card={card} satellites={null} />;
          }}
          report={() => <MissionGraphReport status={done ? "done" : "running"} note={t(done ? "mission.report.done" : "mission.report.waiting")} look={done ? "done" : "waiting"} />}
        />
      </div>
    </div>
  );
}

const noop = () => undefined;
