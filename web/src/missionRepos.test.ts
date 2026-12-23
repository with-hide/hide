// PRD mission-multi-repo D-18, B-7, B-16, B-27: a mission's screens name a node's repository only once its nodes work in more
// than one, the same rule the core's texts and `hide mission show` follow; a mission whose nodes work in one, or one from a
// core before repositories, names none, so its screens stay as they were.
import { expect, it } from "vitest";
import { initializeInterfaceI18n } from "./i18n/instance";
import { branchLine, branchLineWords, type LineNode } from "./missionLine";
import { namesRepositories } from "./missions";
import { headDestinations, nodeDestination, nodeRepoName, repoDestination, repoName, sameRepoNodes } from "./missionRepos";

const repos = [
  { key: "shop", label: "shop", worked: false },
  { key: "be-a", label: "be-a", destination: "main", worked: true },
  { key: "fe-a", label: "Web App", destination: "main", worked: true },
  { key: "be-b", label: "be-b", destination: "develop", worked: true },
];
const at = (key: string, repo: string, kind = "change") => ({ key, kind, repos: [{ key: repo }] });

it("names repositories once the nodes work in two or more, and never for one or for a core before repositories", () => {
  expect(namesRepositories([at("api", "be-a"), at("login", "fe-a")])).toBe(true);
  // Every node in one repository, the home or another, names none, whatever the mission's table holds.
  expect(namesRepositories([at("api", "be-a"), at("fix", "be-a")])).toBe(false);
  expect(namesRepositories([at("api", "shop")])).toBe(false);
  // A node from an older core names no repository: all of them count as the one repository it had.
  expect(namesRepositories([{}, { repos: [] }])).toBe(false);
  // The phone's frame names a step's repositories by key.
  expect(namesRepositories([{ repos: ["be-a"] }, { repos: ["fe-a"] }])).toBe(true);
  // A general node in another repository counts too: the core's rule counts every node's repository.
  expect(namesRepositories([at("api", "be-a"), at("look", "shop", "general")])).toBe(true);
});

it("gives a repository its folder's name from the mission's table, and its key where the table does not hold it", () => {
  const mission = { nodes: [at("api", "be-a"), at("login", "fe-a")], repos };
  expect([nodeRepoName(mission, at("login", "fe-a")), repoName(mission, "be-a"), repoName({ nodes: mission.nodes }, "be-a")]).toEqual(["Web App", "be-a", "be-a"]);
  expect(nodeRepoName({ nodes: [at("api", "be-a")], repos }, at("api", "be-a"))).toBeNull();
  // Two repositories in folders of one name keep that name, each with its key, so neither reads as the other (D-19).
  const twins = [{ key: "service", label: "service" }, { key: "service-2", label: "service" }, { key: "web", label: "web" }];
  expect(["service", "service-2", "web"].map((key) => repoName({ nodes: [at("a", "service"), at("b", "service-2")], repos: twins }, key))).toEqual(["service (service)", "service (service-2)", "web"]);
});

it("sends each repository's results to its own branch, the home's being the mission's destination, and names none it does not know", () => {
  expect([nodeDestination({ destination: "main", repos }, at("pay", "be-b")), nodeDestination({ repos: [{ key: "shop", label: "shop" }, { key: "be-b", label: "be-b" }] }, at("pay", "be-b"))]).toEqual(["develop", null]);
  const mission = { destination: "release", repos };
  expect([repoDestination(mission, "shop"), repoDestination(mission, "be-b"), repoDestination(mission, "fe-a")]).toEqual(["release", "develop", "main"]);
  // A core before repositories, or a node naming none: the mission's destination, as before.
  expect([repoDestination({ destination: "main" }, ""), repoDestination({ destination: "main", repos: [] }, "be-a")]).toEqual(["main", "main"]);
  // A phone table without destinations names none for another repository, so its line stops before `→` (B60).
  expect(repoDestination({ destination: "main", repos: [{ key: "shop", label: "shop" }, { key: "be-b", label: "be-b" }] }, "be-b")).toBeNull();
});

it("names one destination in the head for one repository, and one per repository a change works in once it names them", () => {
  expect(headDestinations({ destination: "main", nodes: [at("api", "shop")], repos: repos.slice(0, 1) })).toEqual([{ key: "shop", repo: null, branch: "main" }]);
  // Every change in one repository that is not the home's: that repository's branch, unnamed, even from a plain-folder home.
  expect(headDestinations({ destination: "main", nodes: [at("pay", "be-b"), at("fix", "be-b")], repos })).toEqual([{ key: "be-b", repo: null, branch: "develop" }]);
  expect(headDestinations({ nodes: [at("pay", "be-b")], repos })).toEqual([{ key: "be-b", repo: null, branch: "develop" }]);
  // A core before repositories: the mission's destination, as before.
  expect(headDestinations({ destination: "main", nodes: [{ kind: "change" }] })).toEqual([{ key: "", repo: null, branch: "main" }]);
  // Research, verification and outside nodes land in no branch of the mission's, so the head names none.
  expect(headDestinations({ destination: "main", nodes: [at("look", "shop", "general")] })).toEqual([]);
  expect(headDestinations({ nodes: [at("api", "shop")] })).toEqual([]);
  const mission = { destination: "release", nodes: [at("api", "be-a"), at("pay", "be-b"), at("fix", "be-a"), at("look", "fe-a", "general")], repos };
  expect(headDestinations(mission)).toEqual([{ key: "be-a", repo: "be-a", branch: "main" }, { key: "be-b", repo: "be-b", branch: "develop" }]);
});

it("finds a stacked node's base among the nodes of its own repository, so another repository's #12 is not it (B-27)", () => {
  const nodes = [at("api", "be-a"), at("login", "fe-a"), at("token", "be-a")];
  expect(sameRepoNodes(nodes, at("token", "be-a")).map((node) => node.key)).toEqual(["api", "token"]);
});

it("leads the branch line with its repository's name in words too, and with none for one repository", () => {
  const t = initializeInterfaceI18n("en").t;
  const node: LineNode = { kind: "change", status: "working", pr: 12, pr_state: "pending", landing: null, delivery: "pr", base_pr: null, branch: "m160/pay", pr_reference: null };
  expect(branchLineWords(branchLine(node, "develop", "be-b")!, t)).toBe("be-b #12 m160/pay → develop · CI running or review pending");
  expect(branchLineWords(branchLine(node, "main")!, t)).toBe("#12 m160/pay → main · CI running or review pending");
});
