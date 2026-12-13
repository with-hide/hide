// Which repository a mission's work is in, as its screens name it (PRD
// mission-multi-repo D-18): the one display rule the desktop's map and panel
// and the phone read. A mission whose nodes work in two or more repositories
// names each node's repository beside its branch line and its pull requests
// (`be-a #12`); one whose nodes all work in one names none, so its screens are
// the ones a mission before repositories drew. The core's texts follow the
// same rule (`Mission::names_repositories`, and `hide mission show`'s
// `names_repos`).

import { nodeRepo } from "./missions";

/** A node as the rule reads it: the desktop's (`NodeView.repos`) or the phone's (`PhoneNode.repos`), its first repository first. */
type RepoNode = Parameters<typeof nodeRepo>[0];

/** A mission's repositories, its home first (`MissionView.repos`, `PhoneMission.repos`); absent from a core before them. */
type RepoTable = readonly { key: string; label: string; destination?: string }[] | undefined;

/**
 * Whether the mission's screens name repositories: its nodes work in more than one. A node names the repository it works in
 * by key; one from a core before repositories names none, which counts as the one repository it had.
 */
export function namesRepositories(nodes: readonly RepoNode[]): boolean {
  return new Set(nodes.map(nodeRepo)).size > 1;
}

/** The name a screen gives repository `key`: its folder's name as the mission's table writes it, else its key. */
export function repoLabel(repos: RepoTable, key: string): string {
  return repos?.find((repo) => repo.key === key)?.label ?? key;
}

/** The name repository `key` is drawn with beside a branch or a pull request: its label once the mission names repositories, else none. */
export function repoName(mission: { nodes: readonly RepoNode[]; repos?: RepoTable }, key: string): string | null {
  return namesRepositories(mission.nodes) ? repoLabel(mission.repos, key) : null;
}

/** The repository name a node's branch line and pull requests lead with (`repoName` of the repository it works in). */
export function nodeRepoName(mission: { nodes: readonly RepoNode[]; repos?: RepoTable }, node: RepoNode): string | null {
  return repoName(mission, nodeRepo(node));
}

/**
 * The branch repository `key`'s results go to: the mission's destination for its home (the first of its table, or the one
 * repository of a mission from a core before repositories), else that repository's own as its table carries it; null while
 * it is not known, so a line names none (PRD mission-destination B60).
 */
export function repoDestination(mission: { destination?: string | null; repos?: RepoTable }, key: string): string | null {
  const repos = mission.repos;
  if (!repos?.length || repos[0]!.key === key) return mission.destination ?? null;
  return repos.find((repo) => repo.key === key)?.destination ?? null;
}

/**
 * Where a mission's results go, as its head names it (PRD mission-destination D-18, B48): only where a change node's result
 * lands, since research, verification and outside nodes land in no branch of the mission's; one branch while it names no
 * repositories, and once it does, the branch of each repository a change node works in, by that repository's name. Only a
 * repository whose branch is known is named.
 */
export function headDestinations(mission: { destination?: string | null; nodes: readonly (RepoNode & { kind: string })[]; repos?: RepoTable }): { repo: string | null; branch: string }[] {
  const named = namesRepositories(mission.nodes);
  const keys = [...new Set(mission.nodes.filter((node) => node.kind === "change").map(nodeRepo))];
  if (!named) return keys.length > 0 && mission.destination ? [{ repo: null, branch: mission.destination }] : [];
  return keys.flatMap((key) => {
    const branch = repoDestination(mission, key);
    return branch ? [{ repo: repoLabel(mission.repos, key), branch }] : [];
  });
}

/** The nodes that work in the same repository as `node`, among which the pull request it is stacked on is found: two repositories may each have a `#12` (PRD mission-multi-repo B-27). */
export function sameRepoNodes<N extends RepoNode>(nodes: readonly N[], node: RepoNode): N[] {
  const repo = nodeRepo(node);
  return nodes.filter((one) => nodeRepo(one) === repo);
}
