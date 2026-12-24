// Flow 8: a project on gitlab.com. Its merge requests sit in the PR list
// beside GitHub's pull requests, written `!12` with GitLab's mark; the learner
// opens one, reads its card, which names GitLab and draws only what GitLab
// offers, and finds GitLab's row in Settings › Remote repositories.

import { chapter } from "../chapter";
import { GITLAB_WORLD, MR_CARD, MR_ROW, showsMr, type GitlabModel } from "../worlds/gitlab";

export default chapter<GitlabModel>({
  id: "gitlab",
  number: 8,
  version: 2,
  since: "1.2.12",
  world: GITLAB_WORLD,
  preview: "rows",
  steps: [
    { id: "list", quest: true, target: "[data-open-overview]", command: "open_sidebar_prs", shown: '[data-overview-prs="true"]' },
    // Both hosts in one list: `!12` with GitLab's mark, `#41` with GitHub's.
    { id: "mark", target: MR_ROW },
    { id: "open", quest: true, target: MR_ROW, gesture: { click: true }, done: showsMr },
    { id: "card", target: `${MR_CARD} [data-pr-card-header]` },
    // The page on gitlab.com, from the address the core carried.
    { id: "page", target: `${MR_CARD} [data-pr-card-github]` },
    { id: "settings", quest: true, target: "[data-sidebar]", command: "settings", shown: "[data-settings-tab]" },
    { id: "remotes", quest: true, target: '[data-settings-tab="github"]', gesture: { click: true }, shown: '[data-settings-host="gitlab"]' },
    { id: "hosts", target: '[data-settings-group="github"]' },
    { id: "end", target: '[data-settings-host="gitlab"]' },
  ],
});
