// Which repository a mission's work is in, as its screens name it (PRD
// mission-multi-repo D-18): the one display rule the desktop's map and panel
// and the phone read. A mission whose nodes work in two or more repositories
// names each node's repository beside its branch line and its pull requests
// (`be-a #12`); one whose nodes all work in one names none, so its screens are
// the ones a mission before repositories drew. The rule is
// `namesRepositories` (`web/src/missions.ts`), which the mission texts, the
// core's texts (`Mission::names_repositories`) and `hide mission show`
// (`names_repos`) follow too.

import { namesRepositories, nodeRepo } from "./missions";

/** A node as the rule reads it: the desktop's (`NodeView.repos`) or the phone's (`PhoneNode.repos`), its first repository first. */
type RepoNode = Parameters<typeof nodeRepo>[0];

/** A mission's repositories, its home first (`MissionView.repos`, `PhoneMission.repos`); absent from a core before them. */
type RepoTable = readonly { key: string; label: string; destination?: string }[] | undefined;

/**
 * The name a screen gives repository `key`: its folder's name as the mission's table writes it (D-19), followed by its key
 * where another repository of the table has the same folder name (`/a/service` and `/b/service` read `service (service)`
 * and `service (service-2)`), so two never read alike; its key where the table does not hold it.
 */
export function repoLabel(repos: RepoTable, key: string): string {
  const label = repos?.find((repo) => repo.key === key)?.label;
  if (label === undefined) return key;
  return repos!.some((repo) => repo.key !== key && repo.label === label) ? `${label} (${key})` : label;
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
 * it is not known, so a line names none (PRD mission-destination B60), as from a Mac whose phone frame names no
 * repository's destination.
 */
export function repoDestination(mission: { destination?: string | null; repos?: RepoTable }, key: string): string | null {
  const repos = mission.repos;
  if (!repos?.length || repos[0]!.key === key) return mission.destination ?? null;
  return repos.find((repo) => repo.key === key)?.destination ?? null;
}

/** The branch node `node`'s result goes to (`repoDestination` of its repository); null while it is not known, so none is named (B60). */
export function nodeDestination(mission: { destination?: string | null; repos?: RepoTable }, node: RepoNode): string | null {
  return repoDestination(mission, nodeRepo(node));
}

/**
 * Where a mission's results go, as its head names it (PRD mission-destination D-18, B48): the branch of each repository a
 * change node works in, since research, verification and outside nodes land in no branch of the mission's, by that
 * repository's name once the mission names repositories. A mission whose changes all work in one repository draws that
 * repository's branch alone, whichever repository it is. Only a branch that is known is drawn. `key` is the repository's key.
 */
export function headDestinations(mission: { destination?: string | null; nodes: readonly (RepoNode & { kind: string })[]; repos?: RepoTable }): { key: string; repo: string | null; branch: string }[] {
  const keys = [...new Set(mission.nodes.filter((node) => node.kind === "change").map(nodeRepo))];
  return keys.flatMap((key) => {
    const branch = repoDestination(mission, key);
    return branch ? [{ key, repo: repoName(mission, key), branch }] : [];
  });
}

/** The nodes that work in the same repository as `node`, among which the pull request it is stacked on is found: two repositories may each have a `#12` (PRD mission-multi-repo B-27). */
export function sameRepoNodes<N extends RepoNode>(nodes: readonly N[], node: RepoNode): N[] {
  const repo = nodeRepo(node);
  return nodes.filter((one) => nodeRepo(one) === repo);
}
