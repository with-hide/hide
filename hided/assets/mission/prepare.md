## 1. Before the plan

- Run `hide mission settings` for the operator's defaults: the concurrency cap, the default scope, the operator's agent list (`candidates`), the verification strength (`default_strength`) and whether a merged worktree is cleaned up (`clean_merged`).
  Each row of the list is an agent item: `item` is its name, `profile` the `--profile` value that starts it (`default` for the built-in) and `purpose` what the operator keeps it for; a row with `profile_gone` names a profile this machine no longer has and starts no worker.
- Run `hide agent catalog` for the agent items here: each agent's built-in default and each of its profiles a start can take, `profile` being the `--profile` value that starts it (`default` for the built-in), with its models, its efforts and its account's weekly usage.
  A model is named as listed; `model_labels` gives the name the agent shows for it, and `models_from_default` says a profile's own list could not be read and its agent's is listed instead.
  The catalog reads the model lists if nobody has looked at them yet and waits up to 10 seconds for them; a list it still could not read comes with `models_unavailable_reason` instead of models (`models_read_timeout` after that wait; a device's models are read on the core's machine only) and `cli_default_model`, the model the agent runs with when asked for none.
  Name such an agent's model from its list row's model, or from `cli_default_model`.
- Git is the floor for code: a code node's result is a git branch, and a GitHub remote with a `gh` sign-in, or a gitlab.com remote with a `glab` sign-in, adds pull requests (merge requests on gitlab.com, which this guide also calls pull requests) and CI on top.
  A project that is a plain folder, not a Git repository, runs a mission of general nodes only: their workers work in the folder itself and leave their results there (documents, images), and a node finishes by its own lines, its checkers and a gate, with no branch, pull request or merge.
  A general node whose worker you start in a Git project instead (`--repo <that project>`) may open a pull request there and take it with `--pr`: the mission reads its state and CI from that project, as long as every such worker of the mission is in the same one.
  A plan there with a code or a waiting node, or a destination, is refused (`mission_needs_git`); code work needs the project to be a Git repository first, so ask the operator.
  Workers there write into one shared folder and can overwrite each other's files: order two that write the same files with `depends_on`, or give each its own output folder in its brief.
  Run `git remote -v` (in a plain folder it fails: plan without a code host, branches or a destination, and skip the destination steps below); with neither a GitHub nor a gitlab.com remote, or with its program not signed in (`gh auth status --active` for GitHub, `glab auth status --hostname gitlab.com` for gitlab.com), ask nothing about the host and plan with branches: leave `github` out, give every change node `delivery: direct`, and say `No GitHub · delivered as branches` (`No GitLab · delivered as branches` for a gitlab.com remote whose `glab` is not signed in; in the operator's language) in the plan.
  Another server (a self-managed GitLab, Bitbucket) is planned the same way, with branches.
- With a GitHub remote, run `gh auth status --active` and note the account; the plan names it (`GitHub: <account> (gh)`), and approving the plan approves that account.
  With a gitlab.com remote, run `glab auth status --hostname gitlab.com` and note the account; the plan names it in the same `github` field (`GitLab: <account> (glab)`).
  Check the account can do what the scope needs: push and open pull requests for `pr`, and merge as well for `merge`.
  On GitHub `gh api repos/<owner>/<repo> --jq .permissions` answers it (`push` for `pr`, `push` and `maintain` or `admin`, or a merge the branch rules allow, for `merge`).
  On gitlab.com `glab api --hostname gitlab.com projects/<group%2Fproject>` answers it: `permissions.project_access.access_level` (or `group_access`) at least 30 (Developer) for `pr`, and for `merge` at least the level the destination's protected branch allows to merge (`glab api --hostname gitlab.com projects/<group%2Fproject>/protected_branches/<destination>`, `merge_access_levels`; 40 is Maintainer).
  If the account lacks a permission, ask the operator now and do no work on the host.
- If the goal, the finish line or your permissions are unclear, ask before you plan.
- Create the mission with `hide mission create --title <short title>` (add `--scope` or `--cap` only when the operator said so).
- The mission records its destination, the branch its results go to: the branch your checkout is on when you create it, or the repository's default branch when that checkout is detached. `hide mission show` prints it (`destination · <branch>`).
  After `hide mission create`, when `destination` is not the branch `git branch --show-current` prints in your checkout (Hide copies the branch it last read, which a switch just before may not have reached), name that branch in the plan.
  Every change starts from the destination's newest commit, a pull request takes it as its base, a `direct` change is merged into it, and Hide reads whether a change is in from it. "main" in this guide means the repository's default branch and nothing else.
  When the operator names another branch for the results, put it in the plan as `"destination": "<branch>"` and say it in the plan in one line (`Results go to release/1.3 · this folder is on main`); a plan that leaves it out keeps the one the mission has.
  Once the mission started, another destination is a change of scope: ask the operator with `hide mission decide` before you plan it.
- Check the destination before the plan is approved: a plan with `pr` nodes needs it on the remote (`git ls-remote --exit-code origin <destination>`), since a pull request cannot take a base its host does not have.
  When it is only local, write it in the plan in one line (`feat/login is pushed to the remote at the start`): approving the plan approves that push. At the start, push it with `git push -u origin <destination>`, never with force.
  A plan with only `direct` changes needs no push: the local branch is enough.
- When the checkout has changes that are not committed (`git status --short`), ask the operator before any worker starts and write the answer in the plan: a worker starts from the destination's commits and never sees what is not committed.

Before writing the plan, read `hide mission help brief` to divide the work, then `hide mission help plan`.
