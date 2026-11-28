# 0050. Workspaces in the web shell

- Status: Accepted
- Date: 2026-09-25
- Code: `web/src/WorkspaceScreen.tsx`, `web/src/workspace.ts`, `web/src/Overview.tsx`, `hide-core/src/tasks.rs`

This guide is kept as pieces under [docs/adr/0050-web-workspaces/](0050-web-workspaces/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/adr/0050-web-workspaces.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [The Overview, project issues and pull requests](0050-web-workspaces/overview-and-projects.md) | `web/src/Overview.tsx`, `hide-core/src/tasks.rs`, `hide-core/src/issues.rs`, `hide-core/src/local_issues.rs`, `hide-core/src/github.rs`, `web/src/PrCard.tsx` |
| [The right lane, Agent groups and Workspace control](0050-web-workspaces/lane-and-agent-groups.md) | `web/src/WorkspaceScreen.tsx`, `hide-core/src/workspace_views.rs`, `hide-core/src/agent_groups.rs`, `hide-core/src/runtime/agent_groups.rs`, `hide-core/src/runtime/workspace_control.rs` |
| [Displays in View areas](0050-web-workspaces/view-areas.md) | `web/src/workspace.ts`, `hide-core/src/split_tree.rs`, `hide-core/src/view_layout.rs`, `hide-core/src/runtime/view_areas.rs`, `web/src/ViewAreas.tsx`, `web/src/AreaTree.tsx` |

## Decision

Moved to [The Overview, project issues and pull requests](0050-web-workspaces/overview-and-projects.md#decision).

### Workspaces in the web shell

Moved to [The Overview, project issues and pull requests](0050-web-workspaces/overview-and-projects.md#workspaces-in-the-web-shell).

#### Project issues and search

Moved to [The Overview, project issues and pull requests](0050-web-workspaces/overview-and-projects.md#project-issues-and-search).

#### Pull requests and checkout placement

Moved to [The Overview, project issues and pull requests](0050-web-workspaces/overview-and-projects.md#pull-requests-and-checkout-placement).

#### The PR card

Moved to [The Overview, project issues and pull requests](0050-web-workspaces/overview-and-projects.md#the-pr-card).

#### The right lane

Moved to [The right lane, Agent groups and Workspace control](0050-web-workspaces/lane-and-agent-groups.md#the-right-lane).

#### Agent groups

Moved to [The right lane, Agent groups and Workspace control](0050-web-workspaces/lane-and-agent-groups.md#agent-groups).

#### Workspace control

Moved to [The right lane, Agent groups and Workspace control](0050-web-workspaces/lane-and-agent-groups.md#workspace-control).

#### View areas and displays

Moved to [Displays in View areas](0050-web-workspaces/view-areas.md#view-areas-and-displays).
