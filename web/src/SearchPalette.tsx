import { CircleDotIcon, FlagIcon, PlusIcon, SparklesIcon, FolderIcon, GlobeIcon, GitBranchIcon, LoaderCircleIcon, SearchIcon, ServerIcon, TriangleAlertIcon, ChevronRightIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Actions } from "./actions";
import { agentProductName } from "./agentAdapters";
import { markTone, markWords } from "./agentRow";
import { StatusMark } from "./components/status-mark";
import { PrMark } from "./components/pr-mark";
import { DeviceChip } from "./components/device-chip";
import { Command, CommandDialog, CommandGroup, CommandInput, CommandItem, CommandList } from "./components/ui/command";
import { Kbd } from "./components/ui/kbd";
import { deskTabOf } from "./deskPalette";
import { fieldLabel } from "./shortcutLabels";
import { composingKey } from "./keys";
import { type Relations } from "./relations";
import { askHideEntry, botEntries, filterEntries, githubEntries, groupEntries, openUrlEntry, GITHUB_GROUP, SESSIONS_GROUP, sessionEntries, searchEntries, missionEntries, peerAgentEntry, threadEntries, type SearchEntry, type SearchSection, type Tone } from "./search";
import { summariesEnabled } from "./hideAi";
import { workKey, recordTitle } from "./sessionWork";
import { Button } from "./components/ui/button";
import type { LinkSummaries, WorkSession } from "./snapshot";

import { detailOf, type Detail } from "./searchDetail";
import { githubRow, hasGithubProject, ownAnswer, projectRead, projectToRead, startsSearch, type GithubRow, type ProjectRead } from "./searchGithub";
import { browserBridge, holdsCommandKey } from "./host";
import { checkoutOfPane, frontCheckout } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { remoteRequestId } from "./remote";

import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { ToolMark } from "./components/tool-mark";
import { markOf } from "./guestWork";
import { usePeerRows } from "./GuestWorkRows";

import { BotDot, BotFace } from "./components/bot-mark";
import { deskOn } from "./desk";
import { DEFAULT_BOT } from "./deskRoom";
import { callDeskThreads } from "./deskThreadCall";
import { sendRefusal } from "./attachments";
import { frontDeviceId } from "./devices";
import { relativeActivity } from "./projects";
import { recentPaletteVisits } from "./recent";
import { resendKey } from "./resendKey";
import { emptySearchSections, paletteNeedsYou } from "./searchStart";
import { useSidebarAsks } from "./useSidebarAsks";

/** The window is too narrow for a list and a detail below this width; the detail is not drawn then (B26). */
const DETAIL_MIN_WIDTH = 800;

/** Whether a dialog of `width` px has room for the detail beside its list; unmeasured is yes. */
function showsDetail(width: number | null): boolean {
  return width === null || width >= DETAIL_MIN_WIDTH;
}

/** The projects ⌘K has asked to be read since the app started: each is asked for once (B10). */
const askedProjects = new Set<string>();

const GITHUB_ROW_ID = "github-search";

/** The longest query the core searches GitHub for (`SEARCH_QUERY_LIMIT` in hide-core/src/github.rs). */
const SEARCH_QUERY_LIMIT = 200;

const TONE_CLASS: Record<Tone, string> = {
  working: "text-status-working",
  attention: "text-warning",
  done: "text-success",
  open: "text-success",
  pending: "text-warning",
  failed: "text-destructive",
  muted: "text-muted-foreground",
};

export function SearchPalette({ actions }: { actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const rest = useShellStore((s) => s.rest);
  // Another computer's agents, as its rows in the lists show them, on this computer's own window only (D-50).
  const peerNeedsYou = usePeerRows("needs_you");
  const peerDone = usePeerRows("done");
  const threads = useShellStore((s) => s.deskThreads);
  const desk = useShellStore((s) => s.desk);
  const jobs = useShellStore((s) => s.deskJobs?.jobs);
  const askEnabled = deskOn(desk);
  const agents = useShellStore((s) => s.agents);
  const asks = useSidebarAsks(frontDeviceId(rest));
  const linkSummaries = useShellStore((s) => s.linkSummaries);
  const workSearch = useShellStore((s) => s.sessionWorkSearch);
  const summaries = summariesEnabled(rest?.status?.background_ai);
  const close = useUiStore((s) => s.closeOverlay);
  const [query, setQuery] = useState("");
  const [highlighted, setHighlighted] = useState("");
  const [projectExpanded, setProjectExpanded] = useState(false);
  const [postKey] = useState(resendKey);
  const [post, setPost] = useState<{ words: string; failure?: string } | null>(null);
  const pendingPost = useRef(false);
  const alive = useRef(false);
  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; };
  }, []);
  const [asked, setAsked] = useState<{ requestId: string; query: string } | null>(null);
  const [width, setWidth] = useState<number | null>(null);
  const [box, setBox] = useState<HTMLDivElement | null>(null);
  // A pick lands relative to the screen that was in front when the palette opened.
  const [front] = useState(() => {
    const ui = useUiStore.getState();
    const { rest } = useShellStore.getState();
    const checkout = ui.screen?.kind === "workspace" && ui.searchOver !== "settings" ? frontCheckout(rest) : null;
    const session = ui.screen?.kind === "desk" && ui.deskRoom.session ? checkoutOfPane(rest, ui.deskRoom.session) : null;
    const projectId = ui.searchOver === "settings" ? null : ui.screen?.kind === "main" ? ui.overview.projectId : session?.workspace ?? checkout?.workspace_id;
    return {
      checkout,
      project: projectId ? { id: projectId, device: session?.device ?? frontDeviceId(rest) } : null,
      desk: ui.screen?.kind === "desk",
    };
  });
  const [visits] = useState(recentPaletteVisits);

  // The one read of the project in front, when nothing has read it (B8, B10).
  useEffect(() => {
    const workspace = projectToRead(useShellStore.getState().rest, front.checkout, askedProjects);
    if (!workspace) return;
    askedProjects.add(workspace.id);
    actions.readProjectTasks(workspace.id);
  }, [actions, front]);

  // The dialog's content mounts after this component does, so the box is found when it appears, not on mount.
  useLayoutEffect(() => {
    if (!box) return undefined;
    setWidth(box.getBoundingClientRect().width);
    if (typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(([entry]) => setWidth(entry ? entry.contentRect.width : null));
    observer.observe(box);
    return () => observer.disconnect();
  }, [box]);

  const entries = useMemo(() => [
    ...searchEntries(rest, t),
    ...(askEnabled && desk ? [...threadEntries(threads, desk), ...botEntries(desk, threads)] : []),
    ...(front.desk ? missionEntries(rest) : []),
  ], [rest, t, front.desk, askEnabled, threads, desk]);
  const needsYou = useMemo(() => paletteNeedsYou(rest, agents, asks, [...entries, ...peerNeedsYou.map((peer) => peerAgentEntry(peer, t))], desk, threads, t), [rest, agents, asks, entries, peerNeedsYou, desk, threads, t]);
  const trimmed = query.trim();
  useEffect(() => { actions.searchSessionWork(trimmed); }, [actions, trimmed, summaries]);
  useEffect(() => () => { actions.searchSessionWork(""); }, [actions]);
  const answer = ownAnswer(rest?.issue_work?.search, asked, trimmed);
  const row = githubRow(trimmed, answer, t);
  const showGithub = trimmed.length > 0 && hasGithubProject(rest);

  const sections: SearchSection[] = useMemo(() => {
    if (!trimmed) return emptySearchSections({ rest, entries, visits, needsYou, project: front.project, expanded: projectExpanded, ask: askEnabled, jobs, t });
    const searchable = front.desk ? entries : [...entries, ...[...peerNeedsYou, ...peerDone].map((peer) => peerAgentEntry(peer, t))];
    // A page opens in the desktop app's View area, so a browser tab or a screen without a Workspace in front lists the row with the reason.
    const unavailable = !browserBridge() ? t("search.openUrlDesktopOnly") : !front.checkout ? t("search.openUrlNoWorkspace") : null;
    const link = openUrlEntry(trimmed, unavailable, t);
    const found = [...(link ? [{ group: link.group, entries: [link] }] : []), ...groupEntries(filterEntries(searchable, trimmed))];
    const records = sessionEntries(workSearch, trimmed);
    const pending = workSearch?.query === trimmed && (workSearch.loading || workSearch.failure);
    const sessionGroups = records.length > 0 || pending ? [{ group: SESSIONS_GROUP, entries: records }] : [];
    const searched = answer?.phase === "ready" ? githubEntries(answer.results, entries, t) : [];
    return [...found, ...sessionGroups, ...(searched.length > 0 ? [{ group: GITHUB_GROUP, entries: searched }] : [])];
  }, [entries, trimmed, answer, workSearch, front, t, rest, visits, needsYou, projectExpanded, askEnabled, jobs, peerNeedsYou, peerDone]);

  const ask = trimmed && askEnabled ? askHideEntry(trimmed, t) : null;
  const listed = sections.flatMap((section) => section.entries);
  const ids = [...listed.map((entry) => entry.id), ...(showGithub ? [GITHUB_ROW_ID] : []), ...(ask ? [ask.id] : [])];
  // A surviving highlight stays; a retired one moves to the first row (B25).
  const selected = ids.includes(highlighted) ? highlighted : (ids[0] ?? "");
  const selectedEntry = listed.find((entry) => entry.id === selected) ?? (ask?.id === selected ? ask : null);

  const detailVisible = showsDetail(width);
  const now = Date.now();

  const askHide = async () => {
    if (!desk || !askEnabled || pendingPost.current) return;
    const bot = desk.bots?.find((one) => one.default);
    if (!trimmed) {
      close();
      actions.openDeskBot(bot?.id ?? DEFAULT_BOT);
      return;
    }
    pendingPost.current = true;
    setPost({ words: trimmed });
    const call = { text: trimmed, mentions: [] };
    const answer = await callDeskThreads({ send: bot ? { ...call, bot: bot.id, intent: postKey.of(JSON.stringify([bot.id, trimmed])) } : call });
    pendingPost.current = false;
    if (!answer.ok) {
      if (alive.current) setPost({ words: trimmed, failure: sendRefusal(answer.code, bot?.agent ?? desk.selection.agent, t) });
      return;
    }
    postKey.taken();
    if (!alive.current) return;
    close();
    actions.openDeskThread(answer.value.thread, bot?.id ?? DEFAULT_BOT);
  };

  const activate = (entry: SearchEntry, tab = false) => {
    if (entry.dimmed) return;
    if (entry.command === "more_project") return setProjectExpanded((expanded) => !expanded);
    if (entry.command === "ask_hide") return void askHide();
    close();
    if (front.desk) {
      // A session opens beside Desk, while PRs and missions open as Desk cards.
      if (entry.kind === "agent" && entry.paneId) return tab ? actions.openDeskSessionTab(entry.paneId) : actions.openDeskSession(entry.paneId);
      const deskTab = deskTabOf(entry);
      if (deskTab) return actions.deskOpen(deskTab);
    }
    switch (entry.kind) {
      case "bot":
        return entry.bot ? actions.openDeskBot(entry.bot.id) : undefined;
      case "mission":
        return entry.missionId ? actions.openMission(entry.missionId) : undefined;
      case "automation":
        return entry.automationId ? actions.openAutomation(entry.automationId) : undefined;
      case "session":
        return entry.session ? actions.openSessionRecord(entry.session) : undefined;
      case "command":
        return entry.command === "open_url" && entry.url ? actions.openBrowser(entry.url) : actions.openStartPanel();
      case "device":
        return entry.deviceId ? actions.focusDevice(entry.deviceId) : undefined;
      case "agent":
        // Another computer's agent opens on that computer's screen, as its row in the lists does.
        if (entry.peer) return actions.openComputerAgent(entry.peer.deviceId, entry.peer.row.id);
        return entry.paneId ? actions.openAgent(entry.paneId) : undefined;
      case "project":
        return entry.deviceId && entry.workspaceId ? actions.openProjectById(entry.deviceId, entry.workspaceId) : undefined;
      case "checkout":
        return entry.deviceId && entry.workspaceId && entry.checkoutId ? actions.openWorkspace(entry.deviceId, entry.workspaceId, entry.checkoutId) : undefined;
      case "thread":
        // A bot's ask opens its thread with the keyboard in its reply box, as its 내 차례 line does (letter 55650).
        return entry.thread ? actions.openDeskThread(entry.thread.number, entry.thread.bot, { reply: entry.thread.reply }) : undefined;
      case "issue":
      case "pr":
        if (entry.external && entry.url) return actions.openLink(entry.url, true);
        if (!entry.deviceId || !entry.workspaceId) return undefined;
        if (entry.kind === "issue" && entry.taskKey) return actions.openBacklogItem(entry.deviceId, entry.workspaceId, entry.taskKey);
        if (entry.kind === "pr" && entry.number !== undefined) return actions.openPrCard(entry.workspaceId, entry.number);
        return undefined;
    }
  };

  const search = () => {
    // The same query already running is not started again (B19).
    if (!startsSearch(row)) return;
    const requestId = remoteRequestId();
    setAsked({ requestId, query: trimmed });
    actions.searchGithub(requestId, trimmed);
  };

  const onSelect = (id: string, tab = false) => {
    if (id === GITHUB_ROW_ID) return search();
    if (ask?.id === id) return void askHide();
    const entry = listed.find((candidate) => candidate.id === id);
    if (entry) activate(entry, tab);
  };

  const reads = (entry: SearchEntry): ProjectRead => (entry.kind === "checkout" && entry.workspace ? projectRead(entry.workspace, askedProjects, now, t, language) : null);

  const detailOfRow = selectedEntry ? detailOf(rest, selectedEntry, now, t, language, linkSummaries) : null;
  const sessionOnDesk = front.desk && selectedEntry?.kind === "agent" && !selectedEntry.peer;
  const detail: Detail | null = detailOfRow && sessionOnDesk ? { ...detailOfRow, action: t("search.openBesideDesk") } : detailOfRow;

  return (
    <CommandDialog
      open
      title={t("commands.search")}
      description={t("search.description")}
      className="w-[calc(var(--size-search-sheet-w)*1.5)]"
      onOpenChange={(open) => {
        if (!open) close();
      }}
    >
      <div ref={setBox} className="flex min-w-0 flex-col" data-cmdk="open">
        <Command
          shouldFilter={false}
          label={t("commands.search")}
          data-palette="Search"
          value={selected}
          onValueChange={setHighlighted}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || !holdsCommandKey(event) || composingKey(event)) return;
            if (!askEnabled && !front.desk) return;
            event.preventDefault();
            event.stopPropagation();
            if (event.repeat) return;
            if (ask || (!trimmed && askEnabled)) void askHide();
            else if (selectedEntry) onSelect(selectedEntry.id, true);
          }}
        >
          <CommandInput
            value={query}
            placeholder={t("search.placeholder")}
            maxLength={SEARCH_QUERY_LIMIT}
            data-palette-input="true"
            onValueChange={(value) => setQuery(value)}
            trailing={<Kbd data-palette-esc="true">Esc</Kbd>}
          />
          <div className={`flex min-h-0 ${detailVisible ? "h-(--size-search-sheet-h)" : ""}`}>
            <CommandList className={detailVisible ? "max-h-[none] w-[calc(var(--size-search-sheet-w)-var(--spacing-xxs))] shrink-0 border-r border-border" : "min-w-0 flex-1"} data-palette-list="true">
              {sections.length === 0 ? <div className="px-md py-sm text-caption text-muted-foreground" data-palette-state="no-match">{t("search.noMatch")}</div> : null}
              {sections.map((section) => {
                const chips = !trimmed && section.group.id === "bots";
                return (
                  <CommandGroup key={section.group.id} heading={section.heading ?? t(section.group.label)} data-palette-group={section.group.id}
                    className={`${!trimmed ? "[&_[cmdk-group-heading]]:py-xxs" : ""} ${chips ? "[&_[cmdk-group-items]]:flex [&_[cmdk-group-items]]:flex-wrap [&_[cmdk-group-items]]:gap-xs [&_[cmdk-group-items]]:px-sm" : ""}`}>
                    {section.group.id === "sessions" && workSearch?.query === trimmed && workSearch.loading ? <p className="px-sm py-xs text-caption text-muted-foreground" role="status">{t("common.loading")}</p> : null}
                    {section.group.id === "sessions" && workSearch?.query === trimmed && workSearch.failure ? <p className="px-sm py-xs text-caption text-muted-foreground" role="status">{t("sessionWork.failed")}</p> : null}
                    {section.entries.map((entry) => (
                      <SearchRow key={entry.id} entry={entry} read={reads(entry)} now={now} compact={!trimmed || entry.kind === "thread"} chip={chips} onSelect={() => onSelect(entry.id)} />
                    ))}
                  </CommandGroup>
                );
              })}
              {showGithub ? <GithubSearchRow row={row} onSelect={() => onSelect(GITHUB_ROW_ID)} /> : null}
              {ask ? <CommandGroup data-palette-group="ask-hide" className="mt-xs border-t border-border pt-xs">
                <SearchRow entry={ask} read={null} now={now} compact onSelect={() => onSelect(ask.id)} />
              </CommandGroup> : null}
            </CommandList>
            {detailVisible ? <DetailPane detail={detail} entry={selectedEntry} githubRow={selected === GITHUB_ROW_ID ? row : null} query={trimmed} links={linkSummaries} summaries={summaries} onRecord={(session) => { close(); actions.openSessionRecord(session); }} /> : null}
          </div>
          {post?.words === trimmed ? <p role="status" className={`border-t border-border px-md py-xs text-caption ${post.failure ? "text-warning" : "text-muted-foreground"}`}>{post.failure ?? t("common.loading")}</p> : null}
            <div className="flex items-center gap-md border-t border-border px-md py-xxs text-caption text-muted-foreground" data-palette-footer="true">
              <span className="flex items-center gap-xxs"><Kbd>↑</Kbd><Kbd>↓</Kbd> {t("search.navigate")}</span>
              <span className="flex items-center gap-xxs"><Kbd>↵</Kbd> {sessionOnDesk ? t("search.openBesideDesk") : t("common.open")}</span>
              {sessionOnDesk && !askEnabled ? <span className="flex items-center gap-xxs" data-palette-hint="tab"><Kbd>{fieldLabel("Enter")}</Kbd> {t("search.openSessionTab")}</span> : null}
              {askEnabled ? <span className="flex items-center gap-xxs"><Kbd>{fieldLabel("Enter")}</Kbd> {t("search.ask")}</span> : null}
              <span className="flex items-center gap-xxs"><Kbd>Esc</Kbd> {t("common.close")}</span>
            </div>
        </Command>
      </div>
    </CommandDialog>
  );
}

function EntryIcon({ entry }: { entry: SearchEntry }) {
  if (entry.bot) {
    return (
      <span className="relative flex shrink-0">
        <BotFace bot={entry.bot} size="line" />
        {entry.botDot ? <BotDot dot={entry.botDot} className="absolute -top-xxs -right-xxs ring-popover" /> : null}
      </span>
    );
  }
  // An agent draws its status mark in the slot, a conversation an empty slot of the same width, so every title starts on one column (PRD agent-mark-quiet D-09).
  if (entry.kind === "agent" || entry.kind === "session") {
    return (
      <span className="flex w-(--size-agent-badge-compact) shrink-0 justify-center" aria-hidden="true">
        {entry.agent ? <StatusMark mark={entry.agent.mark} human={entry.agent.human_turn !== undefined} className={markTone(entry.agent)} /> : entry.peer ? <StatusMark mark={markOf(entry.peer.row.mark)} read={entry.peer.row.read === true} /> : null}
      </span>
    );
  }
  if (entry.prState) {
    return (
      <span className="flex w-(--size-agent-badge-compact) shrink-0 justify-center" aria-hidden="true">
        <PrMark state={entry.prState} compact />
      </span>
    );
  }
  const Icon =
    entry.command === "open_url" ? GlobeIcon : entry.kind === "project" ? FolderIcon : entry.kind === "checkout" ? GitBranchIcon : entry.kind === "device" ? ServerIcon : entry.kind === "mission" ? FlagIcon : entry.command === "ask_hide" ? SparklesIcon : entry.command === "start_agent" ? PlusIcon : entry.kind === "issue" ? CircleDotIcon : ChevronRightIcon;
  const tone = entry.kind === "issue" ? TONE_CLASS[entry.status?.tone ?? "muted"] : "";
  return (
    <span className={`flex w-(--size-agent-badge-compact) shrink-0 justify-center ${tone}`} aria-hidden="true">
      <Icon />
    </span>
  );
}

function StatusText({ status }: { status: { tone: Tone; label: string } }) {
  return <span className={`shrink-0 whitespace-nowrap text-caption ${TONE_CLASS[status.tone]}`}>{status.label}</span>;
}

/** One result or relation row: its mark, the title and the line under it, and the state at its end. */
function SearchRow({ entry, read, now, compact, chip, onSelect }: { entry: SearchEntry; read: ProjectRead; now: number; compact?: boolean; chip?: boolean; onSelect: () => void }) {
  const { t } = useInterfaceTranslation();
  const depth = entry.depth ?? 0;
  const time = relativeActivity(entry.visitedAt ?? entry.thread?.row?.last_at_unix_ms, now, t);
  return (
    <CommandItem asChild value={entry.id} onSelect={onSelect} className={compact ? "py-xxs" : undefined}>
      <button type="button" data-palette-row={entry.id} data-palette-depth={depth} data-palette-dim={entry.dimmed ? "true" : undefined} title={[entry.agentKind ? agentProductName(entry.agentKind) : null, entry.agent ? markWords(t, entry.agent) : null].filter(Boolean).join("\n") || undefined} className={`group/palette-row text-left ${chip ? "max-w-full rounded-full border border-border" : "w-full"} ${entry.dimmed ? "opacity-(--opacity-dimmed)" : ""}`} style={depth > 0 ? { paddingLeft: `calc(var(--spacing-sm) + ${depth} * var(--spacing-lg))` } : undefined}>
        <EntryIcon entry={entry} />
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="flex min-w-0 items-center gap-xs">
            {entry.tag === "parent" ? <span className="shrink-0 text-caption text-muted-foreground">{t("search.parent")}</span> : null}
            <span className="min-w-0 truncate font-medium">{entry.title}</span>
            {entry.agentKind ? <span className="sr-only">, {agentProductName(entry.agentKind)}</span> : null}
            {entry.agent ? <span className="sr-only">, {markWords(t, entry.agent)}</span> : null}
            {entry.foldedChildren ? <span className="shrink-0 text-caption text-muted-foreground" aria-label={t("desk.list.sessions", { count: entry.foldedChildren })}>↳ {entry.foldedChildren}</span> : null}
            {compact && entry.subtitle ? <span data-palette-detail="true" className="min-w-0 max-w-2/5 truncate text-caption text-muted-foreground">{entry.subtitle}</span> : null}
            {entry.chip ? <DeviceChip label={entry.chip.label} local={entry.chip.local} className="max-w-2/5" /> : null}
            <ToolMark tool={entry.agent?.tool} className="max-w-2/5" />
          </span>
          {!compact && entry.subtitle ? <span data-palette-detail="true" className="truncate text-caption text-muted-foreground">{entry.subtitle}</span> : null}
        </span>
        {read?.state === "reading" ? <LoaderCircleIcon aria-label={read.label} className="size-(--size-icon-sm) shrink-0 animate-spin text-muted-foreground" data-palette-read="reading" /> : null}
        {read?.state === "failed" ? (
          <span title={read.tooltip} aria-label={read.tooltip} className="shrink-0 text-warning" data-palette-read="failed">
            <TriangleAlertIcon className="size-(--size-icon-sm)" />
          </span>
        ) : null}
        {entry.status ? <StatusText status={entry.status} /> : null}
        {time ? <span className="shrink-0 whitespace-nowrap text-caption text-muted-foreground">{time}</span> : null}
        {entry.command === "ask_hide" ? <Kbd className="shrink-0">{fieldLabel("Enter")}</Kbd> : null}
        {entry.dimmed || chip || entry.command === "ask_hide" ? null : (
          <span aria-hidden="true" data-palette-enter="true" className="invisible shrink-0 text-caption text-muted-foreground group-data-[selected=true]/palette-row:visible">
            ↵
          </span>
        )}
      </button>
    </CommandItem>
  );
}

/** The explicit GitHub search, never run while typing (B16-B19). */
function GithubSearchRow({ row, onSelect }: { row: GithubRow; onSelect: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <CommandGroup data-palette-group="github-search">
      <CommandItem asChild value={GITHUB_ROW_ID} onSelect={onSelect}>
        <button type="button" data-palette-row={GITHUB_ROW_ID} data-github-state={row.state} className="group/palette-row w-full text-left">
          <span className="flex w-(--size-agent-badge-compact) shrink-0 justify-center" aria-hidden="true">
            {row.state === "failed" ? <TriangleAlertIcon className="text-warning" /> : <SearchIcon />}
          </span>
          <span className={`min-w-0 flex-1 truncate ${row.state === "none" ? "text-muted-foreground" : "font-medium"}`}>{row.label}</span>
          {row.state === "working" ? <LoaderCircleIcon aria-label={t("search.searchingGitHub")} className="size-(--size-icon-sm) shrink-0 animate-spin text-muted-foreground" data-palette-read="searching" /> : null}
          <span aria-hidden="true" data-palette-enter="true" className="invisible shrink-0 text-caption text-muted-foreground group-data-[selected=true]/palette-row:visible">
            ↵
          </span>
        </button>
      </CommandItem>
    </CommandGroup>
  );
}

function RelationBlock({ relations, on }: { relations: Relations; on: string }) {
  const { t } = useInterfaceTranslation();
  const line = (entry: SearchEntry, depth: number) => (
    <div key={entry.id} data-relation-row={entry.id} data-relation-on={entry.id === on ? "true" : undefined} className={`flex items-center gap-xs py-xxs text-caption ${entry.id === on ? "font-semibold text-foreground" : "text-subtle-foreground"}`} style={depth > 0 ? { paddingLeft: `calc(${depth} * var(--spacing-md))` } : undefined}>
      <span className="flex w-(--size-icon-sm) shrink-0 justify-center [&_svg]:size-(--size-icon-sm)"><EntryIcon entry={entry} /></span>
      <span className="min-w-0 break-words">{entry.tag === "parent" ? `${t("search.parent")} ` : ""}{entry.title}</span>
    </div>
  );
  return (
    <div className="mt-md border-t border-border pt-md" data-detail-relations="true">
      <h4 className="mb-xs text-caption font-semibold text-muted-foreground">{t("search.relations")}</h4>
      {relations.issues.map((entry) => line(entry, 0))}
      {relations.groups.map((group) => (
        <div key={group.head.id}>
          {line(group.head, 0)}
          {group.rows.map((entry) => line(entry, 1 + (entry.depth ?? 0)))}
        </div>
      ))}
    </div>
  );
}

/** The highlighted row, said in full: its state, its facts and the relations it belongs to. */
function DetailPane({ detail, entry, githubRow: row, query, links, summaries, onRecord }: { detail: Detail | null; entry: SearchEntry | null; githubRow: GithubRow | null; query: string; links: LinkSummaries | null; summaries: boolean; onRecord: (session: WorkSession) => void }) {
  const { t } = useInterfaceTranslation();
  if (row) {
    return (
      <aside className="flex min-w-0 flex-1 flex-col overflow-y-auto p-md" data-palette-detail-pane="github">
        <div className="text-caption font-semibold text-muted-foreground">GitHub</div>
        <div className="mt-xs break-words text-subhead font-semibold">{`"${query}"`}</div>
        <p className="mt-sm text-caption text-muted-foreground">{t("search.githubDescription")}</p>
        <ActionLine text={row.state === "failed" ? t("common.retry") : row.state === "none" ? t("search.noResults") : t("search.searchGitHub")} key_={row.state !== "none"} />
      </aside>
    );
  }
  if (!detail || !entry) return <aside className="min-w-0 flex-1" data-palette-detail-pane="empty" />;
  return (
    <aside className="flex min-w-0 flex-1 flex-col" data-palette-detail-pane={entry.kind}>
      <div className="min-h-0 flex-1 overflow-y-auto p-md">
        <div className="text-caption font-semibold text-muted-foreground">{detail.kind}</div>
        <div className="mt-xs break-words text-subhead font-semibold">{detail.title}</div>
        {detail.pills.length + detail.tags.length > 0 ? (
          <div className="mt-sm flex flex-wrap gap-xs">
            {detail.pills.map((pill) => (
              <span key={pill.label} className={`rounded-sm bg-secondary px-sm text-caption ${TONE_CLASS[pill.tone]}`}>{pill.label}</span>
            ))}
            {detail.tags.map((tag) => (
              <span key={tag} className="rounded-sm bg-secondary px-sm text-caption text-subtle-foreground">{tag}</span>
            ))}
          </div>
        ) : null}
        {detail.facts.length > 0 ? (
          <dl className="mt-md grid grid-cols-[auto_minmax(0,1fr)] gap-x-md gap-y-xs border-t border-border pt-md text-caption" data-detail-facts="true">
            {detail.facts.map(([label, value]) => (
              <div key={label} className="contents">
                <dt className="text-muted-foreground">{label}</dt>
                <dd className="min-w-0 break-words">{value}</dd>
              </div>
            ))}
          </dl>
        ) : null}
        {detail.relations ? <RelationBlock relations={detail.relations} on={entry.id} /> : null}
        {entry.kind === "pr" || entry.kind === "issue" ? <Creators entry={entry} links={links} summaries={summaries} onRecord={onRecord} /> : null}
      </div>
      {detail.action ? <ActionLine text={detail.action} key_ /> : null}
    </aside>
  );
}

function Creators({ entry, links, summaries, onRecord }: { entry: SearchEntry; links: LinkSummaries | null; summaries: boolean; onRecord: (session: WorkSession) => void }) {
  const { t } = useInterfaceTranslation();
  const repository = entry.repository ?? entry.workspace?.tasks?.source?.name;
  if (!repository || entry.number === undefined) return null;
  const seen = new Set<string>();
  const creators = Object.values(links?.projects ?? {}).flatMap((project) => (project.creators ?? []).flatMap((creator) => {
    if (creator.kind !== entry.kind || creator.number !== entry.number || creator.repository.toLowerCase() !== repository.toLowerCase() || seen.has(workKey(creator.source))) return [];
    seen.add(workKey(creator.source));
    const work = project.work?.find((work) => workKey(work.session) === workKey(creator.source));
    return [{ session: creator.source, title: work ? recordTitle(work, summaries) : creator.source.session_id }];
  }));
  return creators.length ? <div className="mt-md" data-output-creators="true"><p className="text-caption text-muted-foreground">{t("sessionWork.creator")}</p>{creators.map((creator) => <Button key={workKey(creator.session)} variant="link" size="sm" className="max-w-full" title={agentProductName(creator.session.agent)} onClick={() => onRecord(creator.session)}><span className="truncate">{creator.title}</span><span className="sr-only">, {agentProductName(creator.session.agent)}</span></Button>)}</div> : null;
}

function ActionLine({ text, key_ }: { text: ReactNode; key_: boolean }) {
  return (
    <div className="mt-auto flex items-center gap-xs border-t border-border px-md py-sm text-caption text-muted-foreground" data-palette-action="true">
      {key_ ? <Kbd>↵</Kbd> : null}
      <span>{text}</span>
    </div>
  );
}
