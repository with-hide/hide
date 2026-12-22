import { ArrowRightIcon, CheckIcon, ChevronRightIcon, EllipsisIcon, EyeIcon, GitBranchIcon, HistoryIcon, HourglassIcon, MessageSquareIcon, SquareTerminalIcon } from "lucide-react";
import type { TFunction } from "i18next";
import { useContext, useMemo, useState, type ReactNode } from "react";
import { CardOnDesk, useOpenSession } from "./deskFront";
import type { Actions } from "./actions";
import { AgentMark } from "./AgentMark";
import { agentMarkOf } from "./agentLogos";
import { CheckerPopover, useCheckerStatus, VerdictReason, VERDICT_TONE } from "./components/mission-checker";
import { CriterionMark } from "./components/criterion-mark";
import { useMinuteClock } from "./components/elapsed";
import { MapPanel, MapPanelHead } from "./components/map-page";
import { EntryDropdown } from "./components/entry-menu";
import { NodeIssueLinks } from "./components/mission-issues";
import { MissionTitleField, useMissionRenaming } from "./components/mission-title-field";
import { MissionNodeMark } from "./components/mission-node-mark";
import { MissionPrMark } from "./components/mission-pr";
import { nodeDestination, nodeRepoName, repoName } from "./missionRepos";
import { Badge } from "./components/ui/badge";
import { satelliteLines } from "./components/mission-satellites";
import { CHECKER_SESSION_TONE, SessionLine, useSessionRole, type SessionRole, type SessionTone } from "./components/mission-session-line";
import { PR_LOOK } from "./prMark";
import { Button } from "./components/ui/button";
import { RowOverlayButton } from "./components/ui/row-button";
import { Hint } from "./components/ui/tooltip";
import { LinkedViewDocuments } from "./components/linked-view";
import { useInterfaceTranslation } from "./i18n/client";
import { formatDateTime } from "./i18n/format";
import { requireInterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { useNodeTimes } from "./components/mission-node-card";
import { lookWord, markWord, MissionDevice, RunText, useMissionDeviceName, useNodeRun, useNodeSpans, useRunWords, useWorkerRow, type RunLabel } from "./missionParts";
import { attentionWords, cardLine, checkerState, criteriaTally, criterionName, criterionNote, dependencyNodes, eventWords, gateWaitedLong, hideWords, landingLeft, lineOutrun, mainCommit, missionOpen, type MissionPulls, nodeLook, nodeWorkWords, nodePace, nodeQuestion, nodeResumable, nodeSteps, openAttention, missionPull, missionPullCard, pullKey, nodeRepo, ownCriteria, pullRefs, shortCommit } from "./missions";
import { AttentionChoices } from "./components/mission-attention";
import { PILL_TONE, ProgressCells } from "./components/mission-tone";
import { PlanChecklist, PlannedSteps } from "./components/plan-checklist";
import { planCells, planCount } from "./plans";
import { formatBytes } from "./i18n/format";
import { sessionOfAgent } from "./sessionWork";
import type { MessageKey } from "./i18n/catalogs";
import { presetIcon } from "./components/mission-line";
import { lineNode, nodeKindWord, resultLine, runSpanWords } from "./missionLine";
import type { Mission, MissionChecker, MissionCriterion, MissionEvent, MissionNode, PlanView } from "./snapshot";
import { useShellStore } from "./store";
import { pullLabel } from "./codeHost";

// The node the operator picked on a mission's map (PRD mission-map-git-criteria
// D-01, D-10, B31-B33; operator decision 2026-12-22, `노드에서 세션으로`), read
// top down: a head that stays while the panel scrolls, what waits on someone
// or where it is, the sessions that work and check it, each opened by a press
// on its line, its pull requests, its finish lines, its worker's plan, and the
// rest folded under `자세히`. A done node starts with what it made (issue 2637).

export function MissionNodePanel({ mission, node, events, end, onSelect, onClose, actions }: { mission: Mission; node: MissionNode; events: MissionEvent[] | null; end: number; onSelect: (key: string) => void; onClose: () => void; actions: Actions }) {
  const done = node.status === "done";
  const made = <Made mission={mission} node={node} events={events} actions={actions} />;
  return (
    <MapPanel data={{ "data-mission-detail": node.key }}>
      <Head mission={mission} node={node} onClose={onClose} actions={actions} />
      {done ? made : null}
      <Gate mission={mission} node={node} />
      <Attention mission={mission} node={node} actions={actions} />
      <Now mission={mission} node={node} events={events} />
      <RunWait node={node} />
      {/* Who works it and its pull requests beside its finish lines once the panel is wide, over them while it is narrow. */}
      <div className="flex min-w-0 flex-col gap-md empty:hidden mission-panel-words:flex-row mission-panel-words:gap-xl [&>*]:min-w-0 [&>*]:flex-1">
        <div className="flex flex-col gap-md empty:hidden">
          <Sessions mission={mission} node={node} actions={actions} />
          <Pulls mission={mission} node={node} actions={actions} />
        </div>
        <Criteria mission={mission} node={node} actions={actions} />
      </div>
      <Plan mission={mission} node={node} actions={actions} />
      {done ? null : made}
      <Ways mission={mission} node={node} actions={actions} />
      <Details key={node.key} mission={mission} node={node} events={events} end={end} onSelect={onSelect} actions={actions} />
    </MapPanel>
  );
}

/**
 * The panel's head, which stays at the top while the panel scrolls: the
 * node's mark (its state word on hover and in its name), its title (a field
 * while it is renamed) and ⋯ beside ✕, and under it only what the parts below
 * do not say: a general or waiting node's kind, `↻ 재계획` with the replan's
 * reason on hover, and the issues it works on as links.
 */
function Head({ mission, node, onClose, actions }: { mission: Mission; node: MissionNode; onClose: () => void; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // ⋯ › 이름 바꾸기…, here or on the card's right-click, turns the title into its field (issue 3465).
  const rename = useMissionRenaming(mission.id, node.key);
  const look = nodeLook(mission, node);
  const replan = node.change && missionOpen(mission) ? `${t("mission.changed")} · ${node.change}` : null;
  // A general node's preset by its icon and name, a waiting node by its hourglass, as its card draws them (PRD node-presets D-08, D-13); a change, the usual kind, says nothing.
  const kind = node.kind === "change" ? null : nodeKindWord(node);
  const KindIcon = node.kind === "wait" ? HourglassIcon : presetIcon(node.preset);
  const parts: ReactNode[] = [
    ...(kind ? [<span key="kind" className="flex shrink-0 items-center gap-xxs font-semibold text-subtle-foreground" data-panel-kind={node.kind} data-panel-preset={node.kind === "general" ? (node.preset ?? "general") : undefined}><KindIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />{t(kind)}</span>] : []),
    ...(replan
      ? [
          <Hint key="replan" label={replan}>
            <span tabIndex={0} aria-label={replan} className="flex shrink-0 items-center gap-xxs rounded-xs text-mission-hold outline-none focus-visible:ring-1 focus-visible:ring-ring" data-panel-replan="true">
              <HistoryIcon aria-hidden="true" className="size-(--size-icon-sm)" />
              {t("mission.panel.replanned")}
            </span>
          </Hint>,
        ]
      : []),
    // The issues it works on, each opening its page (issue 3466).
    ...(node.issues?.length ? [<NodeIssueLinks key="issues" issues={node.issues} onOpen={(url, modifier) => actions.openClickedLink(url, modifier)} />] : []),
  ];
  return (
    <MapPanelHead
      mark={<MissionNodeMark look={look} label={markWord(node, look, t)} pace={nodePace(mission, node)} />}
      title={node.title}
      titleField={rename.renaming ? <MissionTitleField mission={mission} node={node} onDone={rename.end} actions={actions} className="text-subhead font-semibold" /> : undefined}
      ways={<NodeMore node={node} onRename={rename.start} actions={actions} />}
      close={t("mission.panel.close")}
      onClose={onClose}
      facts={parts.length > 0 ? parts : null}
    />
  );
}


/** The node's ⋯ before ✕: its worker's record while Hide holds its row, and 이름 바꾸기…, the one thing a person changes on a node from its map (issue 3465). */
function NodeMore({ node, onRename, actions }: { node: MissionNode; onRename: () => void; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const row = useWorkerRow(node);
  // Derived outside the selector: it builds a new session each call, which a selector must not return.
  const rest = useShellStore((s) => s.rest);
  const session = useMemo(() => (row ? sessionOfAgent(row) : null), [row, rest]);
  return (
    <EntryDropdown
      label={t("mission.node.more")}
      title={node.title}
      items={[
        ...(session ? [{ id: "record" as const, label: t("mission.record"), unavailable: null }] : []),
        { id: "rename" as const, label: t("mission.rename.menu"), unavailable: null },
      ]}
      onSelect={(id) => {
        if (id === "rename") onRename();
        else if (session) actions.openChildRecord(session);
      }}
      data-node-more-menu="true"
      trigger={
        <Button variant="ghost" size="icon-sm" className="shrink-0 text-muted-foreground" aria-label={t("mission.node.more")} data-node-more="true">
          <EllipsisIcon />
        </Button>
      }
    />
  );
}

/**
 * The sessions that worked the node, first its worker and then each reviewer
 * and verifier (operator decision 2026-12-22): one line each with its agent,
 * its role, what it runs and where it stands, and a press anywhere on the
 * line opens that session. On Hide Bot's desk a line opens the conversation
 * at the room's left and its terminal icon the terminal there, the thread
 * staying at the right (operator decision 2026-12-09, thread #66); anywhere
 * else the line goes to the session's own pane.
 */
function Sessions({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const worker = useNodeRun(mission, node);
  const device = useMissionDeviceName(node.machine);
  const checkers = satelliteLines(node.criteria);
  // A finished node with no launch on record names no worker, as its card does.
  const works = node.kind !== "wait" && (worker !== null || node.pane_id != null || node.agent_id != null);
  if (!works && checkers.length === 0) return null;
  const stand = workerStand(node, t);
  return (
    <Part title={t("mission.panel.sessions")} part="sessions">
      <ul className="-mx-xs flex min-w-0 flex-col" data-panel-sessions={(works ? 1 : 0) + checkers.length}>
        {works ? (
          <SessionRow role="work" pane={node.pane_id ?? null} actions={actions}>
            {(end) => <SessionLine agent={worker?.agent ?? null} profile={worker?.run.profile} role="work" run={<SessionRun run={worker?.run ?? null} device={device} />} status={stand.word} tone={stand.tone} end={end} />}
          </SessionRow>
        ) : null}
        {checkers.map(({ kind, checker }, index) => <CheckerSession key={index} mission={mission} kind={kind} checker={checker} actions={actions} />)}
      </ul>
    </Part>
  );
}

function CheckerSession({ mission, kind, checker, actions }: { mission: Mission; kind: "review" | "verify"; checker: MissionChecker; actions: Actions }) {
  const run = useRunWords(mission, checker.pane_id, checker.machine, checker.worker, checker.worker.agent);
  const device = useMissionDeviceName(checker.machine);
  const status = useCheckerStatus(kind, checker);
  return (
    <SessionRow role={kind} pane={checker.pane_id ?? null} actions={actions}>
      {(end) => <SessionLine agent={checker.worker.agent} profile={run?.profile} role={kind} run={<SessionRun run={run} device={device} />} status={status} tone={CHECKER_SESSION_TONE[checkerState(checker.state, !!checker.agent_id)]} end={end} />}
    </SessionRow>
  );
}

function SessionRun({ run, device }: { run: RunLabel | null; device: string | null }) {
  return (
    <span className="flex min-w-0 items-center gap-xs">
      {run ? <RunText run={run} /> : null}
      <MissionDevice name={device} />
    </span>
  );
}

/** One session's line as a press that opens it; a session with no pane yet is not pressed. */
function SessionRow({ role, pane, actions, children }: { role: SessionRole; pane: string | null; actions: Actions; children: (end: ReactNode) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const onDesk = useContext(CardOnDesk);
  const openSession = useOpenSession(actions);
  const name = useSessionRole(role);
  const open = t("mission.session.open", { role: name });
  const terminal = t("mission.session.terminal", { role: name });
  const icon = "size-(--size-icon) shrink-0 text-muted-foreground";
  const end = !pane ? <span aria-hidden="true" className="size-(--size-icon) shrink-0" /> : onDesk ? (
    <span className="flex shrink-0 items-center gap-xxs">
      <MessageSquareIcon aria-hidden="true" className={icon} />
      <Hint label={terminal}>
        <Button variant="row-action" size="icon-xs" className="pointer-events-auto" aria-label={terminal} onClick={() => openSession(pane, { terminal: true })} data-session-terminal={role}>
          <SquareTerminalIcon aria-hidden="true" />
        </Button>
      </Hint>
    </span>
  ) : <SquareTerminalIcon aria-hidden="true" className={cn(icon, "group-hover/session:text-foreground")} />;
  return (
    <li className="group/session relative flex min-h-(--size-control) min-w-0 items-center px-xs py-xxs" data-panel-session={role}>
      {pane ? <RowOverlayButton aria-label={open} onClick={() => openSession(pane, { terminal: false })} data-session-open={role} /> : null}
      <span className="pointer-events-none relative flex min-w-0 flex-1">{children(end)}</span>
    </li>
  );
}

/** Where the node's worker stands, in the words its card and mark say it. */
function workerStand(node: MissionNode, t: TFunction<"translation">): { word: string; tone: SessionTone } {
  if (node.agent_runtime === "asleep" || node.agent_runtime === "ended") return { word: t(node.agent_runtime === "asleep" ? "mission.worker.asleep" : "mission.worker.ended"), tone: "quiet" };
  if (node.status === "working" && node.work) return { word: nodeWorkWords(node.work, t), tone: node.work.state === "working" ? "going" : node.work.state === "stopped" || node.work.state === "no_worker" ? "stopped" : "quiet" };
  if (node.status === "planned") return { word: t("mission.steps.notStarted"), tone: "quiet" };
  return { word: lookWord(node.status === "done" ? "done" : node.status === "dropped" ? "dropped" : "working", t), tone: node.status === "working" ? "going" : "quiet" };
}

/**
 * The node's pull requests, its current one first with its CI and the base it
 * stacks on: one line each, its mark in its state's colour and the state's
 * word, and a press opens its card. An outside node's is the one it watches.
 */
function Pulls({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const outside = node.external && "pr" in node.external ? [{ number: node.external.pr, state: node.pr_state, url: node.pr_url, reference: node.outside?.reference ?? null }] : [];
  const held = node.prs.length > 0 ? node.prs : outside;
  const pulls = [...held.filter((pr) => pr.number === node.pr), ...held.filter((pr) => pr.number !== node.pr)];
  if (pulls.length === 0) return null;
  const ci = node.criteria.find((line) => line.kind === "ci");
  return (
    <Part title={t("mission.field.pr")} part="pulls">
      <ul className="-mx-xs flex min-w-0 flex-col" data-panel-prs={pulls.map((pr) => pr.number).join(" ")}>
        {pulls.map((pr) => {
          const repo = "repo" in pr && pr.repo ? pr.repo : nodeRepo(node);
          const current = pr.number === node.pr;
          const card = node.kind === "wait" ? null : missionPullCard(mission, node, { number: pr.number, repo, url: pr.url ?? (current ? node.pr_url : null) ?? null, reference: pr.reference ?? null });
          const url = card && "url" in card ? card.url : null;
          const state = pr.state ?? (current ? node.pr_state : null);
          const name = [repoName(mission, repo), pullLabel({ number: pr.number, reference: pr.reference })].filter(Boolean).join(" ");
          return (
            <li key={pullKey(repo, pr.number)} className="group/pull relative flex min-h-(--size-control) min-w-0 items-center px-xs py-xxs" data-panel-pull={pr.number}>
              {url ? <RowOverlayButton aria-label={`${t("mission.prCard")} · ${name}`} onClick={() => actions.openSessionPullRequest(url, "here")} data-node-pr-card={pr.number} /> : null}
              <span className="pointer-events-none relative flex min-w-0 flex-1 items-center gap-xs">
                <MissionPrMark number={pr.number} reference={pr.reference} state={state} repo={repoName(mission, repo)} stale={mission.github_stale} />
                {current && node.base_pr != null ? <span className="min-w-0 truncate text-caption text-muted-foreground" data-panel-base={node.base_pr}>{t("mission.panel.base", { label: [nodeRepoName(mission, node), pullLabel({ number: node.base_pr, reference: node.base_reference ?? missionPull(node.base_pr, pullRefs(mission.nodes), nodeRepo(node)).reference })].filter(Boolean).join(" ") })}</span> : null}
                <span className="ml-auto flex shrink-0 items-center gap-xs text-caption text-muted-foreground">
                  {current && ci && state !== "merged" && state !== "closed" ? <span className="flex items-center gap-xxs" data-panel-ci={ci.state}>{t("mission.panel.ci")} <LineState mission={mission} line={ci} /></span> : state ? t(PR_LOOK[state].word) : null}
                </span>
                {url ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground group-hover/pull:text-foreground" /> : null}
              </span>
            </li>
          );
        })}
      </ul>
    </Part>
  );
}

/**
 * What the panel keeps out of the way until asked, under `자세히`: how long the
 * node took and where that went, its attempts and branch, the nodes around it,
 * what Hide did to it, its events and the brief its worker started on.
 */
function Details({ mission, node, events, end, onSelect, actions }: { mission: Mission; node: MissionNode; events: MissionEvent[] | null; end: number; onSelect: (key: string) => void; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const times = useNodeTimes(mission, node, end);
  // Where its time went (mission-82): work, review and CI, and the wait before it, in place of the one total; a node the record cannot split keeps the total.
  const spans = useNodeSpans(mission, node, end);
  const facts = [
    ...(spans ? [spans] : times?.took ? [t("mission.elapsed.total", { elapsed: times.took })] : []),
    ...(node.attempts >= 2 ? [t("mission.badge.attempts", { count: node.attempts })] : []),
    ...(node.reopened > 0 ? [t("mission.badge.reopened", { count: node.reopened })] : []),
  ];
  const branch = node.branch ?? (node.external && "branch" in node.external ? node.external.branch : null);
  const repo = nodeRepoName(mission, node);
  return (
    <section className="flex min-w-0 flex-col gap-md" data-panel-part="details" data-panel-details={open ? "open" : "folded"}>
      <Button variant="text" size="inline" className="w-fit text-caption" aria-expanded={open} onClick={() => setOpen(!open)} data-panel-details-toggle="true">
        {t("mission.panel.details")}
        <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) transition-transform", open && "rotate-90")} />
      </Button>
      {open ? (
        <>
          {facts.length > 0 || branch || repo ? (
            <p className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs text-caption text-muted-foreground" data-panel-facts="true">
              {facts.map((fact) => <span key={fact} className="tabular-nums" data-panel-fact="true">{fact}</span>)}
              {/* The repository it works in, before its branch, once the mission works in several (PRD mission-multi-repo D-18). */}
              {repo ? <span className="min-w-0 max-w-(--size-mission-repo-name) truncate font-semibold text-foreground" title={repo} data-panel-repo={repo}>{repo}</span> : null}
              {branch ? (
                <span className="flex min-w-0 items-center gap-xxs font-mono" title={repo ? `${repo} · ${branch}` : branch}>
                  <GitBranchIcon aria-hidden="true" className="size-(--size-pr-icon) shrink-0" />
                  <span className="min-w-0 truncate" data-panel-branch={branch}>{branch}</span>
                </span>
              ) : null}
            </p>
          ) : null}
          <Links mission={mission} node={node} onSelect={onSelect} />
          <HideRecord mission={mission} node={node} events={events} />
          <Events node={node} events={events} pulls={pullRefs(mission.nodes)} />
          <Brief mission={mission} node={node} actions={actions} />
        </>
      ) : null}
    </section>
  );
}

/**
 * A waiting node on a command line (mission-151): the command whole,
 * wrapped and never cut, which the map's card leaves out (operator decision
 * d1), and how long one run may take; how often it runs and how its last run
 * ended are the line above it, as the card says them.
 */
function RunWait({ node }: { node: MissionNode }) {
  const { t } = useInterfaceTranslation();
  const target = node.wait_target;
  if (node.kind !== "wait" || !target || !("run" in target)) return null;
  const ask = target.run;
  return (
    <Part title={t("mission.panel.run")} part="run">
      <pre className="w-full min-w-0 whitespace-pre-wrap break-all rounded-sm bg-secondary px-sm py-xs font-mono text-caption text-foreground" data-panel-run-command="true">{ask.command}</pre>
      <p className="text-caption text-muted-foreground" data-panel-run-timeout="true">{t("mission.panel.runTimeout", { timeout: runSpanWords(ask.timeout_secs, t) })}</p>
    </Part>
  );
}

function Part({ title, children, part }: { title: ReactNode; children: ReactNode; part: string }) {
  return (
    <section className="flex min-w-0 flex-col gap-xs" data-panel-part={part}>
      <h4 className="text-caption text-muted-foreground">{title}</h4>
      {children}
    </section>
  );
}

/**
 * The place the plan has the operator look at this node (PRD mission-human-gate
 * D-07, B10), as one tinted card: the eye, `볼 것` and when at its head, what to
 * look at as its large bold line, and once looked at where the answer came from
 * with its words (`창에서 답함 · “ㄱㄱ”`, B21). Reached it has the deep border
 * and `내 차례`, with `오래 기다림` after 24 hours (B22, B23); looked at it is a
 * border and grey text. While the open decision asks about this node the card
 * is not drawn: the panel's own question and choices already say it (D-25).
 */
function Gate({ mission, node }: { mission: Mission; node: MissionNode }) {
  const { t } = useInterfaceTranslation();
  const minute = useMinuteClock();
  const gate = node.gate;
  if (!gate) return null;
  if (gate.state === "open" && nodeQuestion(mission, node) !== null) return null;
  const long = gateWaitedLong(gate, minute);
  const when = gate.state === "open" ? t("agents.mark.turn") : gate.state === "passed" ? t("mission.gate.passed") : t("mission.gate.when");
  return (
    <section
      className={cn("flex min-w-0 flex-col gap-xs rounded-md border px-sm py-sm [&>:not(:first-child)]:ml-[calc(var(--size-icon-sm)+var(--spacing-xs))]", gate.state === "open" ? "tone-hold border-mission-hold/40 bg-mission-hold/10" : gate.state === "ahead" ? "tone-hold border-mission-hold/30 bg-mission-hold/5" : "border-border")}
      data-panel-part="gate"
      data-panel-gate={gate.state}
    >
      <div className="flex min-w-0 items-center gap-xs text-caption">
        {gate.state === "passed" ? <CheckIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" /> : <EyeIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-mission-hold" />}
        <span className={cn("font-semibold", gate.state === "passed" ? "text-muted-foreground" : "text-mission-hold")}>{t("mission.gate.title")}</span>
        <span className={cn("min-w-0 flex-1 truncate text-right", gate.state === "open" ? "font-semibold text-mission-hold" : "text-muted-foreground")} title={when} data-panel-gate-when="true">{when}</span>
        {long ? <span className="shrink-0 text-muted-foreground" data-panel-gate-long="true">· {t("mission.gate.long")}</span> : null}
      </div>
      <p className={cn("min-w-0 break-words text-title font-semibold", gate.state === "passed" && "text-muted-foreground")}>{gate.look}</p>
      {gate.state === "passed" && gate.via ? (
        <p className="min-w-0 break-words text-caption text-muted-foreground" data-panel-gate-via={gate.via}>
          {t(`mission.gate.via.${gate.via}`)}
          {gate.said ? <> · <span className="text-foreground">“{gate.said}”</span></> : null}
        </p>
      ) : null}
    </section>
  );
}

/**
 * What waits on someone to look at the node (PRD mission-node-simple B2,
 * B15-B17): who looks, why, and the operator's choices for that reason, which
 * the operator may take before the Conductor does; each settles it with one
 * event.
 */
function Attention({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const words = attentionWords(node, t, pullRefs(mission.nodes));
  // A reached gate is said by the gate card above, and its choices by the mission's 내 차례 (D-25).
  if (!words || !node.attention || !openAttention(mission, node) || node.attention.reason === "human_gate") return null;
  return (
    <Part title={t("mission.attention")} part="attention">
      <p className="min-w-0 break-words border-l-2 border-mission-hold pl-sm" data-panel-attention={node.attention.reason} data-panel-attention-to={node.attention.to}>
        <span className="font-semibold text-mission-hold">! {words.who}</span>
        <span className="text-muted-foreground"> · </span>
        {words.why}
      </p>
      <AttentionChoices key={`${node.key}-${node.attention.since_unix_ms}`} mission={mission} node={node} attention={node.attention} actions={actions} />
    </Part>
  );
}

/**
 * Where the node is now (B4, B31), under no heading of its own: the
 * decision's question and choices while it names the node, else what it waits
 * on; and the Conductor's last line beside a
 * question, finished work and a dropped or cancelled node too, dimmed once
 * Hide's facts moved past it (PRD mission-node-simple B4). A worker's plan
 * says where it is, so beside one the Conductor's line is left to the record.
 */
function Now({ mission, node, events }: { mission: Mission; node: MissionNode; events: MissionEvent[] | null }) {
  const { t } = useInterfaceTranslation();
  const look = nodeLook(mission, node);
  const ended = look === "cancelled" || look === "dropped";
  const question = ended ? null : nodeQuestion(mission, node);
  const options = question ? (mission.question?.options ?? []) : [];
  // Beside a question or an ended node only the Conductor's own line is left to say; a done node's line is its conclusion, which the result part shows.
  const own = node.line && !node.plan && look !== "done" ? { text: node.line, attention: false } : null;
  const line = ended || question || look === "done" || node.plan ? own : cardLine(mission, node, null, t);
  if (!question && !line) return null;
  // The Conductor's line is its own word; once Hide's facts moved past it, it stays readable but dimmed (B4).
  const behind = line !== null && line.text === node.line && lineOutrun(node, events);
  return (
    <section className="flex min-w-0 flex-col gap-xs" data-panel-part="now">
      {question ? <p className="min-w-0 break-words border-l-2 border-mission-hold pl-sm" data-panel-question="true">{question}</p> : null}
      {options.length > 0 ? (
        <ul className="flex min-w-0 flex-wrap gap-xs text-caption" data-panel-options={options.length}>
          {options.map((option, index) => (
            <li key={index} className="min-w-0 rounded-xs bg-muted px-xs">
              <span className="break-words">{option}</span>
              {mission.question?.recommend === index + 1 ? <span className="ml-xxs text-mission-hold">{t("mission.banner.recommended")}</span> : null}
            </li>
          ))}
        </ul>
      ) : null}
      {line ? (
        <p className={cn("min-w-0 break-words", line.attention && "text-mission-failed", behind && "text-muted-foreground opacity-(--opacity-dimmed)")} title={behind ? t("mission.line.behind") : undefined} data-panel-line-behind={behind || undefined} data-panel-conductor-line={line.text === node.line || undefined}>
          {line.text}
        </p>
      ) : null}
    </section>
  );
}

/**
 * How the node's work goes, `작업 방식`: its worker's own plan once it exists
 * (PRD hide-plan D-17, D-18), `n/m`, a cell per step and `크게 ›`, which opens
 * the plan's map as a card tab on a desk as the pane chip's does, over the
 * checklist, with `바뀜` on a step the worker changed from the Conductor's;
 * else the steps the Conductor planned, as a list of steps not begun. A
 * finished, dropped or cancelled node keeps the plan its worker left, folded
 * under `펼치기`.
 */
function Plan({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const look = nodeLook(mission, node);
  const work = nodeSteps(node);
  if (!work) return null;
  const ended = look === "done" || look === "dropped" || look === "cancelled";
  // Picking another node gives a new fold, so each finished node opens folded.
  return node.plan ? (
    <PlanPart key={node.key} plan={node.plan} planned={node.steps} folded={ended} actions={actions} />
  ) : (
    <PlannedPart steps={node.steps} />
  );
}

/** The Conductor's steps before the worker has put its own plan up: a list of steps not begun, under the count. */
function PlannedPart({ steps }: { steps: readonly string[] }) {
  const { t } = useInterfaceTranslation();
  return (
    <section className="flex min-w-0 flex-col gap-xs" data-panel-part="plan" data-panel-plan="planned">
      <div className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground">
        <h4 className="shrink-0">{t("mission.panel.approach")}</h4>
        <span className="shrink-0" data-panel-plan-count="planned">{t("mission.steps.planned", { count: steps.length })}</span>
      </div>
      <div className="min-w-0 text-caption"><PlannedSteps steps={steps} /></div>
    </section>
  );
}

function PlanPart({ plan, planned, folded, actions }: { plan: PlanView; planned: readonly string[]; folded: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(!folded);
  return (
    <section className="flex min-w-0 flex-col gap-xs" data-panel-part="plan" data-panel-plan={open ? "open" : "folded"}>
      <div className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground">
        <h4 className="shrink-0">{t("mission.panel.approach")}</h4>
        <ProgressCells tones={planCells(plan)} size="chip" />
        <span className="shrink-0 font-mono tabular-nums" data-panel-plan-count="true">{planCount(plan)}</span>
        {folded ? (
          <Button variant="text" size="inline" className="text-caption" aria-expanded={open} onClick={() => setOpen(!open)} data-panel-plan-toggle="true">
            {t(open ? "mission.report.collapse" : "mission.report.expand")}
            <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) transition-transform", open && "rotate-90")} />
          </Button>
        ) : null}
        <Button variant="text" size="inline" className="ml-auto shrink-0 text-caption" onClick={() => actions.openPlan(plan.session, "here")} data-panel-plan-large="true">
          {t("plan.large")}
          <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
        </Button>
      </div>
      {open ? <div className="min-w-0 text-caption"><PlanChecklist plan={plan} planned={planned} /></div> : null}
    </section>
  );
}

/**
 * What the node made (B31): a done node's conclusion, the Conductor's line or
 * else the first line of its worker's last report, and the documents its
 * worker left, each opening with one press (issue 2637), the pages with a kept
 * picture as thumbnails and the rest as rows (`LinkedViewDocuments`), its commit
 * on main and a general node's verdict. Its pull requests and their CI are
 * their own part. Nothing the record does not hold.
 */
function Made({ mission, node, events, actions }: { mission: Mission; node: MissionNode; events: MissionEvent[] | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rows: [string, ReactNode][] = [];
  const done = node.status === "done";
  const conclusion = done ? (node.line ?? node.reported ?? null) : null;
  if (conclusion) {
    // The Conductor's line stays its own word, dimmed once Hide's facts moved past it (B4); a report's line is the worker's last word.
    const behind = conclusion === node.line && lineOutrun(node, events);
    rows.push([
      t("mission.panel.conclusion"),
      <span key="conclusion" className={cn("min-w-0 break-keep text-body text-foreground", behind && "text-muted-foreground opacity-(--opacity-dimmed)")} title={behind ? t("mission.line.behind") : undefined} data-panel-line-behind={behind || undefined} data-panel-conclusion={node.line ? "line" : "report"}>{conclusion}</span>,
    ]);
  }
  const views = done ? (node.views ?? []) : [];
  if (views.length > 0) {
    rows.push([
      t("mission.panel.documents"),
      <div key="documents" className="min-w-0" data-panel-documents={views.length}>
        <LinkedViewDocuments views={views} onOpen={(linked) => actions.openLinkedView(mission.id, { node: node.key }, linked)} data={(view) => ({ "data-panel-document": view.display_id })} />
      </div>,
    ]);
  }
  const commit = mainCommit(node);
  // What a finished change still waits on before main, as the core decides it (B27): the card leaves it to the panel (D-07).
  const left = landingLeft(node);
  // The branch its repository's results go to names the row; while none is known the row says where it goes and names no branch (PRD mission-multi-repo B-5; PRD mission-destination B60).
  const into = nodeDestination(mission, node);
  const label = into ?? t("mission.popover.into");
  if (commit) rows.push([label, <span key="commit" className="font-mono text-caption" title={commit} data-panel-commit={commit}>{into ? t("mission.result.main", { branch: into, commit: shortCommit(commit) }) : t("mission.result.commit", { commit: shortCommit(commit) })}</span>]);
  else if (left) rows.push([label, <span key="left" className="font-semibold text-mission-hold" data-panel-landing={left}>{t(left === "merge" ? "mission.landing.merge" : "mission.landing.join")}</span>]);
  // A done general node's verdict as its card's result line reads it, whatever its preset or plan (PRD node-presets D-08); its line is the conclusion above.
  const result = node.kind === "general" ? resultLine(lineNode(node)) : null;
  if (result && result.shows === "verdict") {
    rows.push([
      t("mission.result.verify"),
      <span key="result" className="flex min-w-0 flex-wrap items-baseline gap-x-xs" data-panel-result={result.shows}>
        <span className={cn("shrink-0 font-mono font-semibold", result.verdict === "fail" && "text-mission-failed")} data-panel-verdict={result.verdict}>
          {t(result.verdict === "pass" ? "mission.result.pass" : "mission.result.fail")}
          {result.checks ? ` ${result.checks.passed}/${result.checks.total}` : ""}
        </span>
      </span>,
    ]);
  }
  if (rows.length === 0) return null;
  return (
    <Part title={t("mission.panel.result")} part="result">
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-md gap-y-xxs text-caption">
        {rows.map(([label, value]) => (
          <div key={label} className="contents">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="min-w-0">{value}</dd>
          </div>
        ))}
      </dl>
    </Part>
  );
}

/** A line's mark and its note, as the criteria list and the CI row show it. */
function LineState({ mission, line }: { mission: Mission; line: MissionCriterion }) {
  const { t } = useInterfaceTranslation();
  const note = criterionNote(line, mission, t);
  return (
    <span className="flex min-w-0 items-baseline gap-xs">
      <CriterionMark state={line.state} />
      {note ? <span className={cn("min-w-0 break-words", line.state === "skipped" ? "text-mission-hold" : "text-muted-foreground")}>{note}</span> : null}
    </span>
  );
}

/** Who decides a finish line, as the small tag before its words. */
const TAG: Record<MissionCriterion["kind"], MessageKey> = {
  own: "mission.criteria.tag.own",
  defect: "mission.criteria.tag.own",
  check: "mission.criteria.tag.check",
  ci: "mission.criteria.tag.ci",
  review: "mission.criteria.tag.review",
  verify: "mission.criteria.tag.verify",
  human: "mission.criteria.tag.human",
};

/**
 * The finish lines (B32) as one list in the order the record keeps them:
 * each line is ✓ ○ ⤳ ✕, a small tag of who decides it (`일`, `검사`, `CI`,
 * `리뷰`, `검증`) and its words on one line, the whole text and its evidence
 * on hover; a review or verification ends in a small chip per checker that
 * opens its answer and the way to its terminal or record. A skipped or failed
 * line carries its verdict under it, the short reason first and the full
 * text folded. A mission from before criteria shows its sentence (B23).
 */
function Criteria({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  if (mission.exempt) {
    const before = ownCriteria(node);
    return before ? (
      <Part title={t("mission.panel.oldCriteria")} part="criteria">
        <p className="min-w-0 break-words" data-panel-old-criteria="true">{before}</p>
      </Part>
    ) : null;
  }
  const tally = criteriaTally(mission, node);
  if (!tally) return null;
  const lines = node.criteria.filter((line) => !toldAbove(node, line));
  return (
    <Part title={<>{t("mission.field.criteria")} <span className="ml-xs font-mono tabular-nums">{tally.passed}/{tally.total}</span></>} part="criteria">
      <ul className="flex min-w-0 flex-col gap-xxs" data-panel-criteria={node.criteria.map((line) => `${line.key}:${line.state}`).join(" ")}>
        {lines.map((line) => <CriterionLine key={line.key} mission={mission} line={line} actions={actions} />)}
      </ul>
    </Part>
  );
}

/** Whether a line's state already stands over the list: a review or verification on its checkers' session lines, a CI on the pull request's. One that failed or was skipped keeps its line, which carries why. */
function toldAbove(node: MissionNode, line: MissionCriterion): boolean {
  if (line.state === "fail" || line.state === "skipped") return false;
  if (line.kind === "review" || line.kind === "verify") return (line.checkers?.length ?? 0) > 0;
  return line.kind === "ci" && node.prs.some((pr) => pr.number === node.pr);
}

function CriterionLine({ mission, line, actions }: { mission: Mission; line: MissionCriterion; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const name = criterionName(line, t);
  // A skipped line's reason stands in its verdict, not after its words.
  const note = line.state === "skipped" ? null : criterionNote(line, mission, t);
  const checks = line.kind === "review" || line.kind === "verify" ? { kind: line.kind, checkers: line.checkers ?? [] } : null;
  const whole = [name, note, line.evidence].filter(Boolean).join("\n\n");
  // The worker's one line under every line (issue 2637): a failed line's verdict and a skipped one's already carry it.
  const summary = line.summary?.trim() || null;
  const verdict = (line.state === "skipped" && line.skip != null) || (line.state === "fail" && !checks);
  return (
    <li className="grid min-w-0 grid-cols-[var(--size-agent-mark)_minmax(0,1fr)] items-center gap-x-xs gap-y-xxs">
      <div className="contents" data-panel-line={line.key} data-line-state={line.state} data-line-kind={line.kind}>
        <CriterionMark state={line.state} />
        <span className="flex min-w-0 items-center gap-xs">
          <Badge variant="outline" data-line-tag={line.kind}>{t(TAG[line.kind])}</Badge>
          <span className="min-w-0 flex-1 truncate" title={whole}>{name}</span>
          {/* The note truncates too, at half the line, so the line's own words keep their place. */}
          {note ? <span className="min-w-0 max-w-1/2 truncate text-caption text-muted-foreground" data-line-note="true">{note}</span> : null}
          {checks && checks.checkers.length > 0 ? (
            <span className="flex shrink-0 items-center gap-xxs" data-panel-checker-chips={checks.checkers.length}>
              {checks.checkers.map((checker, index) => <CheckerChip key={index} mission={mission} kind={checks.kind} checker={checker} actions={actions} />)}
            </span>
          ) : null}
        </span>
      </div>
      {line.state === "skipped" && line.skip ? (
        <Verdict tone="skipped" word={t("mission.verdict.skipped")}>
          {summary ? <p className="min-w-0 break-keep text-foreground" data-line-summary="true">{summary}</p> : null}
          <p className="min-w-0 break-words text-foreground" data-verdict-summary="true">{criterionNote(line, mission, t)}</p>
        </Verdict>
      ) : null}
      {summary && !verdict ? (
        <p className="col-start-2 flex min-w-0 gap-xs text-caption text-muted-foreground" data-line-summary="true">
          <span aria-hidden="true" className="shrink-0 text-subtle-foreground">└</span>
          <span className="min-w-0 break-keep">{summary}</span>
        </p>
      ) : null}
      {line.state === "fail" && !checks ? (
        <Verdict tone="fail" word={t("mission.verdict.failed")}>
          <VerdictReason summary={line.summary} evidence={line.evidence} />
        </Verdict>
      ) : null}
      {checks
        ? checks.checkers.filter((checker) => checker.state === "fail").map((checker, index) => (
            <Verdict key={index} tone="fail" word={t("mission.verdict.rejected")} who={checker.worker.agent}>
              <VerdictReason summary={checker.summary} evidence={checker.evidence} />
            </Verdict>
          ))
        : null}
    </li>
  );
}

/** A skipped or rejected line's verdict, under its words: its word in its colour, who gave it, and why. */
function Verdict({ tone, word, who, children }: { tone: "fail" | "skipped"; word: string; who?: string; children: ReactNode }) {
  return (
    <div className={cn("col-start-2 flex min-w-0 flex-col gap-xxs rounded-xs border-l-2 bg-secondary px-sm py-xs text-caption", tone === "fail" ? "border-mission-failed" : "border-mission-hold")} data-panel-verdict={tone}>
      <span className="flex min-w-0 items-center gap-xs">
        <span className={cn("shrink-0 rounded-full px-xs text-micro font-semibold", tone === "fail" ? PILL_TONE.failed : PILL_TONE.hold)}>{word}</span>
        {who ? <span className="flex min-w-0 items-center gap-xxs text-muted-foreground"><AgentMark kind={who} /><span className="truncate">{agentMarkOf(who)?.label ?? who}</span></span> : null}
      </span>
      {children}
    </div>
  );
}

/** A checker of a review or verification as a small chip, its agent's mark and its answer, its name on hover; pressing it opens its popover (B17, B32). */
function CheckerChip({ mission, kind, checker, actions }: { mission: Mission; kind: "review" | "verify"; checker: MissionChecker; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const state = checkerState(checker.state, !!checker.agent_id);
  const status = useCheckerStatus(kind, checker);
  const name = agentMarkOf(checker.worker.agent)?.label ?? checker.worker.agent;
  const word = state === "fail" ? t("mission.verdict.rejected") : status;
  return (
    <CheckerPopover mission={mission} kind={kind} checker={checker} actions={actions} hint={`${name} · ${status}`}>
      <Button variant="secondary" size="sm" className="h-(--size-badge-height) gap-xxs rounded-full px-xs text-micro" aria-label={`${name} · ${word}`} data-panel-checker={checker.worker.agent} data-checker-state={state}>
        <AgentMark kind={checker.worker.agent} />
        <span className={cn("font-semibold", VERDICT_TONE[state])}>{word}</span>
      </Button>
    </CheckerPopover>
  );
}

/**
 * The nodes it waits on, this node and the nodes that wait on it, as one
 * line of flow (PRD mission-tool B18): each by name with its pull request's
 * mark, its accessible name saying which side it is on; pressing one picks
 * it (B33). A node with neither has no line.
 */
function Links({ mission, node, onSelect }: { mission: Mission; node: MissionNode; onSelect: (key: string) => void }) {
  const { t } = useInterfaceTranslation();
  const before = dependencyNodes(node).flatMap((key) => mission.nodes.find((other) => other.key === key) ?? []);
  const after = mission.nodes.filter((other) => dependencyNodes(other).includes(node.key));
  if (before.length === 0 && after.length === 0) return null;
  const arrow = <ArrowRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />;
  const pills = (nodes: MissionNode[], which: "before" | "after") => (
    <span className="flex min-w-0 flex-wrap items-center gap-xs" data-panel-links={which}>
      {nodes.map((other) => {
        const pr = other.pr ?? (other.external && "pr" in other.external ? other.external.pr : null);
        return (
          <button key={other.key} type="button" onClick={() => onSelect(other.key)} title={other.title} aria-label={`${t(which === "before" ? "mission.panel.waitsOn" : "mission.panel.waitedBy")} · ${other.title}`} className="flex min-w-0 max-w-full items-center gap-xxs rounded-xs border border-border px-xs text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring" data-panel-link={other.key}>
            <span className="min-w-0 truncate">{other.title}</span>
            {pr != null ? <MissionPrMark number={pr} reference={missionPull(pr, pullRefs([other]), nodeRepo(other)).reference} state={other.pr_state} repo={nodeRepoName(mission, other)} stale={mission.github_stale} /> : null}
          </button>
        );
      })}
    </span>
  );
  return (
    <Part title={t("mission.panel.links")} part="links">
      <div className="flex min-w-0 flex-wrap items-center gap-xs text-caption" data-panel-flow="true">
        {before.length > 0 ? <>{pills(before, "before")}{arrow}</> : null}
        <span className="shrink-0 rounded-xs border border-mission-working px-xs text-foreground" data-panel-flow-self="true">{t("mission.panel.thisNode")}</span>
        {after.length > 0 ? <>{arrow}{pills(after, "after")}</> : null}
      </div>
    </Part>
  );
}

/** `다시 진행` on a done or dropped node (B16); the pull request, terminal and record are the head's. */
function Ways({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  if (node.kind === "wait" || !nodeResumable(mission, node)) return null;
  return (
    <div className="flex flex-wrap gap-xs" data-panel-part="ways">
      <ResumeNode mission={mission} node={node} actions={actions} />
    </div>
  );
}

/** 다시 진행 on a done or dropped node (B16): one event, and the button stays off until the node moves, so a second press sends nothing. */
function ResumeNode({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const [sent, setSent] = useState(false);
  return (
    <Button size="sm" variant="secondary" disabled={sent} onClick={() => { setSent(true); actions.settleMissionNode(mission.id, node.key, "resume"); }} data-node-resume="true">
      {t("mission.operator.resume")}
    </Button>
  );
}

/** What Hide did to the node and what it raised, newest last, from its events, else the last mark the record keeps (B3, B4). */
function HideRecord({ mission, node, events }: { mission: Mission; node: MissionNode; events: MissionEvent[] | null }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const own = events?.filter((event) => event.node === node.key && HIDE_KINDS.has(event.kind)) ?? [];
  const mark = hideWords(mission, node, t);
  const pulls = pullRefs(mission.nodes);
  if (own.length === 0 && !mark) return null;
  const time = (at: number) => formatDateTime(language, at, { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" });
  return (
    <Part title={t("mission.hide.title")} part="hide">
      {own.length > 0 ? (
        <ol className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-md gap-y-xxs text-caption" data-panel-hide-events={own.length}>
          {own.map((event, index) => {
            const words = eventWords(event, t, pulls);
            return (
              <li key={index} className="contents" data-panel-hide-event={event.kind}>
                <span className="text-muted-foreground tabular-nums">{time(event.at_unix_ms)}</span>
                <span className="min-w-0 break-words">
                  <span className="font-semibold">{words.what}</span>
                  {words.line ? <span className="text-muted-foreground"> · {words.line}</span> : null}
                </span>
              </li>
            );
          })}
        </ol>
      ) : (
        <p className="min-w-0 break-words text-caption" data-panel-hide-mark={node.hide?.action}>{t("mission.hide.mark", { what: mark ?? "" })}</p>
      )}
    </Part>
  );
}

/** The events Hide's record lists: what Hide did, what it raised and what the operator settled (D-15). */
const HIDE_KINDS: ReadonlySet<MissionEvent["kind"]> = new Set(["hide", "hide_closed", "raised", "raised_to_operator", "resolved"]);

/** The node's events in order, folded under their count (B31). */
function Events({ node, events, pulls }: { node: MissionNode; events: MissionEvent[] | null; pulls: MissionPulls }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const [open, setOpen] = useState(false);
  const own = events?.filter((event) => event.node === node.key) ?? [];
  if (own.length === 0) return null;
  const time = (at: number) => formatDateTime(language, at, { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" });
  return (
    <section className="flex min-w-0 flex-col gap-xs" data-panel-part="events" data-panel-events={open ? "open" : "folded"}>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-fit items-center gap-xxs rounded-xs text-caption text-muted-foreground outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring" data-panel-events-toggle="true">
        {t("mission.panel.events", { count: own.length })}
        <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) transition-transform", open && "rotate-90")} />
      </button>
      {open ? (
        <ol className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-md gap-y-xxs text-caption" data-flow-events={own.length}>
          {own.map((event, index) => {
            const words = eventWords(event, t, pulls);
            return (
              <li key={index} className="contents" data-panel-event={event.kind}>
                <span className="text-muted-foreground tabular-nums">{time(event.at_unix_ms)}</span>
                <span className="min-w-0 break-words">
                  <span className="font-semibold">{words.what}</span>
                  {words.line ? <span className="text-muted-foreground"> · {words.line}</span> : null}
                </span>
              </li>
            );
          })}
        </ol>
      ) : null}
    </section>
  );
}

/**
 * The brief its worker was started on, the panel's last part and folded
 * until the operator opens it: `지시 원문 · 2.4 KB`. The map carries only the
 * size, so opening asks the core for the text, which arrives for this node
 * alone. Nothing is drawn for a node whose worker was never started.
 */
function Brief({ mission, node, actions }: { mission: Mission; node: MissionNode; actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const brief = useShellStore((s) => s.rest?.mission_brief);
  if (node.brief_bytes == null) return null;
  const text = open && brief?.mission === mission.id && brief.node === node.key ? brief.text : null;
  const size = formatBytes(requireInterfaceLanguage(i18n.language), node.brief_bytes);
  return (
    <section className="flex min-w-0 flex-col gap-xs border-t border-border pt-sm" data-panel-part="brief" data-panel-brief={open ? "open" : "folded"}>
      <Button
        variant="text"
        size="inline"
        className="w-fit text-caption"
        aria-expanded={open}
        onClick={() => {
          if (!open) actions.readMissionBrief(mission.id, node.key);
          setOpen(!open);
        }}
        data-panel-brief-toggle="true"
      >
        <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) transition-transform", open && "rotate-90")} />
        {t("mission.brief.title")}
        <span className="text-muted-foreground" data-panel-brief-size="true">· {size}</span>
      </Button>
      {text ? <pre className="max-h-(--size-relationship-list-max) min-w-0 overflow-auto whitespace-pre-wrap break-words rounded-xs border border-border bg-background p-sm font-mono text-caption text-subtle-foreground" data-panel-brief-text="true">{text}</pre> : null}
    </section>
  );
}
