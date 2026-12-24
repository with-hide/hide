# A mission node's panel

- Code: `web/src/MissionNodePanel.tsx`, `web/src/components/mission-session-line.tsx`, `web/src/MissionMap.tsx`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

## A mission node's panel

The picked node's panel is the way to the sessions that worked it (operator decision 2026-12-22; `web/src/MissionNodePanel.tsx`): under where the node is now, `세션` lists its worker, then each reviewer and verifier, one line each with its agent's mark, `작업`, `리뷰` or `검증`, what it runs and where it stands, ending in the terminal icon, and a press anywhere on the line opens that session; a session with no pane yet has no icon and is not pressed.
On Hide Bot's desk a line opens the conversation at the room's left and its terminal icon the terminal there; every way on the map to a worker or checker follows that one rule (`useOpenSession`, `web/src/deskFront.ts`), its `터미널로 이동` opening the terminal.
`PR` under it lists the node's pull requests, the current one first with the base it stacks on and its CI, each line opening its card.
What those lines say is not said again among the finish lines: a review or verification with a checker and a CI beside a pull request keep a line there only when it failed or was skipped, which says why, while the count `n/m` still counts every line.
Once the panel is as wide as `--size-mission-panel-words` the finish lines stand beside the sessions and pull requests.
`자세히`, folded at the panel's end, holds the node's time, attempts and branch, its connections, what Hide did, its events and the brief; the worker's record is in the head's ⋯.
A node's card shows a terminal icon at its title's end while the pointer or the keyboard is on it, which goes straight to its worker without picking the node (`CardSession`, `web/src/MissionMap.tsx`).
The node panel's `자세히` says where the node's time went, `work 1.5h · review·CI 9h · waited 3h`, in place of its total, in the interface language and with the same `m` and `h` in every language; in English these are the words `hide mission show` prints (`nodeSpans`, `web/src/missions.ts`): work from its start, or from when it went back to work from a finish, until its worker's own lines stood met, review·CI from then until it finished or now, and waited from when it could have started until it did; a part the record cannot say is left out, and a node that started but whose work and review·CI cannot be said, such as one finished before Hide recorded these times, keeps its total rather than its wait alone (mission-82).
