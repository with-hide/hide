# UI behavior

This document owns what Hide's UI does: the rules for how each screen and control behaves, independent of any platform's exact pixel values.
It replaces the behavioral content of the retired `DESIGN.md`.
Public component authority lives in `web/src/components/ui` and `web/src/components`, described in [DESIGN_WORKFLOW.md](DESIGN_WORKFLOW.md); numeric authority lives in `design/tokens.json`.
Each rule below names the code that owns it: a web owner in `web/src/` and, where the behavior is core-decided, a core owner in `hide-core/src/`.
Interface wording is written here as the shipped Korean copy where that is what the screen carried when the rule was written (`요청`, `정리`, `맡기기`); every language, English included, reads its own text from the catalogs in `web/src/i18n/resources/`, and [LOCALIZATION.md](LOCALIZATION.md) owns that boundary.

This guide is kept as pieces under [docs/ui-behavior/](ui-behavior/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/UI_BEHAVIOR.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Web workspace, notices and the right lane](ui-behavior/workspace.md) | `web/src/WorkspaceScreen.tsx`, `web/src/workspace.ts`, `web/src/TitleRow.tsx`, `web/src/ui.ts`, `web/src/computers.ts`, `web/src/Overlays.tsx`, `web/src/RenderBoundary.tsx`, `web/src/LaneDivider.tsx`, `web/src/laneCalls.ts`, `web/src/DeskPaneList.tsx`, `web/src/components/desk/list-head.tsx`, `web/src/explorerOpened.ts`, `web/src/paneList.ts`, `desktop/src/main/windowChrome.ts` |
| [Agent areas, focus mode and the pane floor](ui-behavior/areas.md) | `hide-core/src/agent_groups.rs`, `hide-core/src/runtime/spawn_group.rs`, `web/src/TabBar.tsx`, `web/src/PaneGrid.tsx`, `web/src/PairLayer.tsx`, `web/src/pairView.ts`, `hide-core/src/runtime/pair_view.rs`, `hide-core/src/runtime/pane_floor.rs`, `hided/src/pane_sizes.rs` |
| [Views: areas, tabs, opening and comments](ui-behavior/views.md) | `web/src/ViewAreas.tsx`, `web/src/stripClose.ts`, `hide-core/src/workspace_views.rs`, `hide-core/src/view_layout.rs`, `web/src/ViewComments.tsx`, `web/src/viewFeedback.ts`, `web/src/editor/comments.ts` |
| [Agent pane headers and the Agents explorer](ui-behavior/agent-panes.md) | `web/src/PaneView.tsx`, `web/src/PaneHead.tsx`, `web/src/PaneHeaderBand.tsx`, `web/src/sidebar.tsx`, `web/src/components/agent-tree.tsx`, `web/src/components/letter-mark.tsx` |
| [A pane that asks](ui-behavior/pane-asks.md) | `web/src/PaneAskRow.tsx`, `web/src/PaneAskSheet.tsx`, `web/src/paneAnswers.ts`, `web/src/whyAsked.ts`, `web/src/paneAsk.ts`, `web/src/PaneHead.tsx`, `hide-core/src/runtime/asks_answer.rs`, `hide-core/src/runtime/turn_answer.rs` |
| [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md) | `web/src/AgentMark.tsx`, `web/src/AgentRowMark.tsx`, `web/src/agentRow.ts`, `web/src/bots.ts`, `web/src/components/bot-mark.tsx`, `web/src/drawnDisplay.ts`, `web/src/components/subagent-row.tsx`, `web/src/close.ts`, `hide-core/src/runtime/tree_close.rs`, `web/src/PaneRelations.tsx`, `web/src/lineage.ts` |
| [Terminal lines, links and image attachments](ui-behavior/terminal.md) | `web/src/terminals.ts`, `web/src/lastScreens.ts`, `web/src/composedText.ts`, `web/src/inputMethodEdits.ts`, `web/src/terminalBellLines.ts`, `web/src/terminalLinks.ts`, `web/src/terminalLinkProvider.ts`, `web/src/projectPaths.ts`, `web/src/attachments.ts`, `hide-core/src/runtime/attachments.rs`, `hide-host/src/attachments.rs` |
| [Desk and the Hide AI tool](ui-behavior/desk.md) | `web/src/DeskScreen.tsx`, `web/src/desk.ts`, `web/src/deskRoom.ts`, `web/src/components/desk/`, `hide-core/src/runtime/desk/`, `hide-desk/` |
| [Hide Bot's threads](ui-behavior/hide-bot.md) | `web/src/deskThreads.ts`, `web/src/deskThreadCall.ts`, `web/src/DeskConversation.tsx`, `web/src/components/desk/thread-lines.tsx`, `web/src/components/desk/desk-thread-panel.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `web/src/components/desk/thread-asks.tsx`, `hide-core/src/runtime/desk/ask.rs`, `web/src/components/sidebar-desk-ask-row.tsx`, `web/src/ownAsks.ts`, `web/src/agentNotices.ts`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/made.rs`, `hide-core/src/runtime/desk/thread_call.rs`, `web/src/escapeStops.ts` |
| [A Hide Bot thread's missions](ui-behavior/hide-bot-missions.md) | `web/src/threadMission.ts`, `web/src/components/desk/thread-mission.tsx`, `web/src/components/mission-answer-input.tsx`, `web/src/components/conversation/mission-answer-line.tsx`, `web/src/components/conversation/mission-merge-card.tsx`, `web/src/mobile/BotThread.tsx`, `web/src/MissionTurn.tsx`, `web/src/DeskScreen.tsx`, `web/src/ownAsks.ts`, `web/src/mobile/OwnRows.tsx`, `hide-core/src/runtime/desk/threads.rs`, `hide-core/src/runtime/desk/made.rs`, `hide-core/src/desk/thread_store.rs`, `hide-core/src/runtime/missions.rs`, `hide-core/src/agent_state/notices.rs`, `hide-core/src/agent_state/notice_table.rs` |
| [A Hide Bot thread's list](ui-behavior/hide-bot-thread-list.md) | `web/src/threadList.ts`, `web/src/DeskPaneList.tsx`, `web/src/paneList.ts`, `web/src/components/desk/thread-list.tsx`, `web/src/components/desk/thread-list-rail.tsx`, `web/src/components/desk/list-column.tsx`, `web/src/listColumn.ts`, `web/src/components/desk/thread-views.tsx`, `web/src/components/desk/desk-thread-panel.tsx`, `web/src/deskRoom.ts`, `web/src/DeskScreen.tsx`, `web/src/components/desk/desk-room.tsx` |
| [Bot connections in the overview and post authors on desktop and phone](ui-behavior/external-connections.md) | `web/src/settings/ConnectDialog.tsx`, `web/src/settings/BotsTab.tsx`, `web/src/externalTools.ts`, `web/src/components/desk/glance-connections.tsx`, `web/src/components/desk/post-author.tsx`, `web/src/mobile/BotThread.tsx`, `web/src/mobile/botDesk.ts`, `hide-core/src/runtime/access.rs` |
| [Ask with a hotkey: a step that is hard to undo](ui-behavior/ask-confirm.md) | `desktop/src/main/ask/act/final.ts`, `desktop/src/main/ask/act/finalWords.ts`, `desktop/src/main/ask/physical/journal.ts`, `web/src/ask/MiniApp.tsx`, `web/src/components/desk/bot-ask-card.tsx`, `hide-core/src/runtime/desk/ask.rs` |
| [Ask with a hotkey: a picture of the window and a click at a place in it](ui-behavior/ask-point.md) | `desktop/src/main/ask/act/shots.ts`, `desktop/src/main/ask/act/hit.ts`, `desktop/src/main/ask/physical/takeover.ts`, `hided/src/app_cli.rs` |
| [Ask with a hotkey: the small window's page and the hotkey conversation](ui-behavior/ask-window.md) | `web/src/ask/`, `web/src/components/desk/glance-connections.tsx`, `web/src/mobile/BotsScreen.tsx`, `hide-core/src/runtime/desk/thread_call.rs`, `hided/src/desk_thread_call.rs` |
| [Dictation and talk mode in a message box](ui-behavior/voice-input.md) | `web/src/voice/`, `web/src/components/desk/voice-parts.tsx`, `web/src/talkSend.ts`, `desktop/src/main/pagePermissions.ts`, `web/src/mobile/appSpeech.ts`, `mobile/ios/App/HideShell/Sources/HideShell/HideSpeechPlugin.swift`, `mobile/android/app/src/main/java/me/grab/hide/android/HideSpeechPlugin.java` |
| [The session thread and its waiting line](ui-behavior/session-thread.md) | `web/src/sessionThread.ts`, `web/src/threadView.ts`, `web/src/components/conversation/`, `web/src/sessionInput.ts`, `web/src/sentPictures.ts`, `hide-core/src/runtime/session_thread.rs`, `hide-session/src/thread/` and `hide-session/tests/it/thread.rs` |
| [A turn's end in a conversation](ui-behavior/turn-end.md) | `web/src/components/conversation/turn-end-line.tsx`, `web/src/components/conversation/rows.ts`, `web/src/components/desk/desk-turns.ts`, `web/src/components/conversation/session-end-line.tsx`, `hide-session/src/thread/build.rs`, `hided/src/mobile/conversation.rs` |
| [Hide's notices in a conversation](ui-behavior/hide-notices.md) | `web/src/components/conversation/hide-notice.tsx`, `web/src/components/conversation/rows.ts`, `web/src/components/conversation/writers.tsx`, `web/src/components/desk/thread-view.tsx`, `web/src/mobile/messages.tsx` |
| [Mission screen and card tab](ui-behavior/missions.md) | `web/src/MissionScreen.tsx`, `web/src/components/mission-conductor-row.tsx`, `web/src/components/mission-answer-input.tsx`, `web/src/mobile/MissionDetail.tsx`, `web/src/missions.ts`, `web/src/missionLine.ts`, `web/src/missionRepos.ts`, `web/src/missionList.ts`, `web/src/components/mission-hold.tsx`, `web/src/CardBody.tsx` |
| [A mission node's panel](ui-behavior/mission-node-panel.md) | `web/src/MissionNodePanel.tsx`, `web/src/components/mission-session-line.tsx`, `web/src/MissionMap.tsx` |
| [Stopping a whole mission](ui-behavior/mission-halt.md) | `web/src/MissionHalt.tsx`, `web/src/MissionMap.tsx`, `web/src/missions.ts`, `web/src/missionList.ts`, `web/src/components/mission-hold.tsx`, `hide-core/src/mission_halt.rs`, `hide-core/src/runtime/mission_halt.rs` |
| [Automation screen](ui-behavior/automations.md) | `web/src/AutomationScreen.tsx`, `web/src/AutomationForm.tsx`, `web/src/automationDraft.ts`, `web/src/automationWords.ts`, `hide-core/src/runtime/automations.rs` |
| [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md) | `web/src/Overview.tsx`, `web/src/overviewTasks.ts`, `web/src/OverviewGraph.tsx`, `web/src/overviewGraphModel.ts`, `web/src/BacklogTab.tsx`, `web/src/overviewBacklog.ts`, `hide-core/src/tasks.rs`, `web/src/taskList.ts`, `web/src/components/list-motion.tsx`, `web/src/codeHost.ts` |
| [The task board](ui-behavior/task-board.md) | `web/src/TaskBoard.tsx`, `web/src/boardModel.ts`, `web/src/boardDrop.ts`, `web/src/BoardPlace.tsx`, `web/src/BoardHandOver.tsx`, `web/src/todos.ts`, `web/src/todoEdits.ts`, `web/src/components/board-card.tsx`, `web/src/TaskLens.tsx`, `hide-core/src/local_issues.rs`, `hide-core/src/tasks.rs`, `hide-core/src/todos.rs`, `hide-core/src/runtime/todos.rs`, `hide-core/src/runtime/todo_command.rs`, `hide-core/src/runtime/issues.rs`, `hided/src/todo_cli.rs` |
| [Explorer, editor preview and file documents](ui-behavior/files.md) | `web/src/explorer.ts`, `web/src/ExplorerTree.tsx`, `web/src/explorerOpened.ts`, `hide-core/src/changes.rs`, `hide-core/src/runtime/editor.rs`, `web/src/Editor.tsx`, `web/src/viewers/FileViewer.tsx`, `web/src/editor/markdownLive.ts`, `web/src/editor/lineEnds.ts` |
| [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md) | `web/src/sidebar.tsx`, `web/src/sidebarSections.ts`, `web/src/components/sidebar-section.tsx`, `web/src/sidebarTree.ts`, `web/src/sidebarFocus.ts`, `hide-core/src/sidebar.rs`, `hide-core/src/project_context.rs`, `web/src/components/pr-mark.tsx` |
| [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md) | `web/src/ProjectTool.tsx`, `web/src/ProjectDetail.tsx`, `web/src/AddProjectDialog.tsx`, `web/src/addProject.ts`, `web/src/ProjectSettingsSheet.tsx`, `web/src/projectSettings.ts`, `web/src/DiskCleanupSheet.tsx`, `hide-core/src/disk.rs`, `hide-core/src/runtime/project_open.rs`, `hide-core/src/runtime/home_retire.rs` |
| [First run, help menu, What's new and Herdr import](ui-behavior/first-run.md) | `web/src/FirstRunWizard.tsx`, `web/src/firstRun.ts`, `web/src/firstRunWays.ts`, `web/src/components/first-run-ways.tsx`, `hide-core/src/runtime/first_run.rs`, `web/src/components/help-menu.tsx`, `web/src/components/whats-new.tsx`, `web/src/whatsNew.ts`, `web/src/releases.json`, `web/src/HerdrImport.tsx`, `hide-core/src/runtime/herdr_import.rs` |
| [The practice window and its chapters](ui-behavior/practice.md) | `web/src/practice/`, `desktop/src/main/practice.ts`, `web/src/i18n/resources/practice.ts`, `web/src/i18n/resources/practice/` |
| [Ask with a hotkey: the press, the pick and the small window](ui-behavior/ask-hotkey.md) | `desktop/src/main/ask/`, `desktop/src/main/tray.ts`, `desktop/src/preload/ask.ts`, `desktop/src/preload/pick.ts`, `desktop/static/pick.html`, `desktop/static/pick.js`, `desktop/static/pick.css`, `web/src/hostAsk.ts` |
| [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md) | `web/src/recent.ts`, `web/src/areaCycle.ts`, `web/src/keyboard.ts`, `web/src/SearchPalette.tsx`, `web/src/{search,searchStart,searchDetail,deskPalette}.ts`, `web/src/Palette.tsx`, `web/src/shortcuts.ts`, `web/src/shortcutLabels.ts`, `desktop/src/main/menu.ts`, `web/src/components/ui/context-menu.tsx` |
| [Device rail, other machines and the phone companion](ui-behavior/devices.md) | `web/src/components/device-rail.tsx`, `web/src/devices.ts`, `web/src/RemoteStage.tsx`, `web/src/computers.ts`, `web/src/screenMachine.ts`, `web/src/guestWork.ts`, `web/src/GuestWorkRows.tsx`, `web/src/peerUpdate.ts`, `web/src/components/sidebar-peer-update-row.tsx`, `web/src/settings/PhoneRows.tsx`, `web/src/mobile/HostList.tsx`, `web/src/mobile/link.ts`, `web/src/mobile/keptList.ts`, `web/src/mobile/demoSocket.ts` |
| [Phone app screens](ui-behavior/phone-app.md) | `web/src/mobile/`, `mobile/` |
| [Start panel and Usage](ui-behavior/start-usage.md) | `web/src/StartPanel.tsx`, `web/src/startTargets.ts`, `web/src/startDraft.ts`, `web/src/startMentions.ts`, `web/src/agentPicker.ts`, `web/src/components/agent-picker.tsx`, `web/src/components/usage.tsx`, `web/src/components/usage-windows.tsx`, `web/src/UsageOverview.tsx`, `web/src/usageHistory.ts` |
| [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md) | `web/src/settings.ts`, `web/src/settingsCopy.ts`, `web/src/settings/SettingsCopy.tsx`, `web/src/settings/SignInCommand.tsx`, `web/src/settings/MachineKit.tsx`, `web/src/settings/GeneralTab.tsx`, `web/src/settings/SidebarGroup.tsx`, `web/src/settings/NotificationsTab.tsx`, `web/src/settings/AboutTab.tsx`, `web/src/settings/SkillsTab.tsx`, `web/src/settings/HideAiTab.tsx` |
| [Settings: Labs](ui-behavior/settings-labs.md) | `web/src/settings/LabsTab.tsx`, `web/src/settings.ts`, `web/src/askHotkey.ts`, `desktop/src/main/ask/hotkey.ts` |
| [Settings: Language, Devices and Agents](ui-behavior/settings-language-devices-agents.md) | `web/src/settings/GeneralTab.tsx`, `web/src/settings/DevicesTab.tsx`, `web/src/settings/AgentsTab.tsx`, `web/src/settings/AgentProfiles.tsx`, `web/src/components/agent-profiles.tsx`, `web/src/pairing.ts`, `hided/src/pairing_ssh.rs` |

## Web Workspace

Moved to [Web workspace, notices and the right lane](ui-behavior/workspace.md#web-workspace).

### The window's top row

Moved to [Web workspace, notices and the right lane](ui-behavior/workspace.md#the-windows-top-row).

### Notices

Moved to [Web workspace, notices and the right lane](ui-behavior/workspace.md#notices).

### A part that cannot be drawn

Moved to [Web workspace, notices and the right lane](ui-behavior/workspace.md#a-part-that-cannot-be-drawn).

### The right lane

Moved to [Web workspace, notices and the right lane](ui-behavior/workspace.md#the-right-lane).

### Agent areas

Moved to [Agent areas, focus mode and the pane floor](ui-behavior/areas.md#agent-areas).

### View areas

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#view-areas).

### Views per Agent tab

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#views-per-agent-tab).

### Focus mode

Moved to [Agent areas, focus mode and the pane floor](ui-behavior/areas.md#focus-mode).

### Opening, preview, and Open to the side

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#opening-preview-and-open-to-the-side).

### Dragging a view

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#dragging-a-view).

### The View tab menu

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#the-view-tab-menu).

### View states

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#view-states).

### Browser displays

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#browser-displays).

### View openers and comments

Moved to [Views: areas, tabs, opening and comments](ui-behavior/views.md#view-openers-and-comments).

### Narrow windows

Moved to [Agent areas, focus mode and the pane floor](ui-behavior/areas.md#narrow-windows).

### The pane floor

Moved to [Agent areas, focus mode and the pane floor](ui-behavior/areas.md#the-pane-floor).

### Library masters

Moved to [Agent areas, focus mode and the pane floor](ui-behavior/areas.md#library-masters).

### Agent panes and the Agents explorer

Moved to [Agent pane headers and the Agents explorer](ui-behavior/agent-panes.md#agent-panes-and-the-agents-explorer).

### Work Hide AI does for a home

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#work-hide-ai-does-for-a-home).

### Work an external tool keeps

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#work-an-external-tool-keeps).

### Agent logo view mode

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#agent-logo-view-mode).

### Pane turn row mode

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#pane-turn-row-mode).

### Subagents

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#subagents).

### Closing an agent that spawned others

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#closing-an-agent-that-spawned-others).

### The doorbell's lines in a terminal

Moved to [Terminal lines, links and image attachments](ui-behavior/terminal.md#the-doorbells-lines-in-a-terminal).

### Terminal links

Moved to [Terminal lines, links and image attachments](ui-behavior/terminal.md#terminal-links).

## The Project tool

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#the-project-tool).

## Desk

Moved to [Desk and the Hide AI tool](ui-behavior/desk.md#desk).

## Hide AI: the Hide AI tool

Moved to [Desk and the Hide AI tool](ui-behavior/desk.md#hide-ai-the-hide-ai-tool).

## The mission screen

Moved to [Mission screen and card tab](ui-behavior/missions.md#the-mission-screen).

### A mission's card tab

Moved to [Mission screen and card tab](ui-behavior/missions.md#a-missions-card-tab).

## The automation screen

Moved to [Automation screen](ui-behavior/automations.md#the-automation-screen).

## Terminal image attachment boundary

Moved to [Terminal lines, links and image attachments](ui-behavior/terminal.md#terminal-image-attachment-boundary).

## Session thread

Moved to [The session thread and its waiting line](ui-behavior/session-thread.md#session-thread).

#### The waiting line

Moved to [The session thread and its waiting line](ui-behavior/session-thread.md#the-waiting-line).

## Overview

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#overview).

### The page and the device switch

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#the-page-and-the-device-switch).

### A device's tasks

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#a-devices-tasks).

### Work

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#work).

### A record beside the tabs

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#a-record-beside-the-tabs).

### 백로그

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#백로그).

### Adding to the backlog from anywhere

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#adding-to-the-backlog-from-anywhere).

### Projects

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#projects).

### History

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#history).

### Ways in, and the views it replaced

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#ways-in-and-the-views-it-replaced).

## Tasks, card tabs and the PR list

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#tasks-card-tabs-and-the-pr-list).

## Code hosts

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#code-hosts).

### Settings › Remote repositories

Moved to [Overview, tasks, the PR list and code hosts](ui-behavior/overview.md#settings--remote-repositories).

## Explorer file management

Moved to [Explorer, editor preview and file documents](ui-behavior/files.md#explorer-file-management).

## Editor preview tab

Moved to [Explorer, editor preview and file documents](ui-behavior/files.md#editor-preview-tab).

## File document toolbar and Markdown

Moved to [Explorer, editor preview and file documents](ui-behavior/files.md#file-document-toolbar-and-markdown).

## Projects and checkout context

Moved to [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md#projects-and-checkout-context).

### Sidebar type, rows and width

Moved to [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md#sidebar-type-rows-and-width).

### Sidebar hierarchy

Moved to [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md#sidebar-hierarchy).

### Purpose, pinning, and PR chrome

Moved to [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md#purpose-pinning-and-pr-chrome).

### Project ordering and inactive projects

Moved to [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md#project-ordering-and-inactive-projects).

### Tools and Overview

Moved to [Sidebar: rows, hierarchy, pinning and ordering](ui-behavior/sidebar.md#tools-and-overview).

### Disk allocation and cleanup

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#disk-allocation-and-cleanup).

### Adding a project

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#adding-a-project).

### Opening a folder from a terminal

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#opening-a-folder-from-a-terminal).

### Removing a project's registration

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#removing-a-projects-registration).

## Retired Home

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#retired-home).

## First run

Moved to [First run, help menu, What's new and Herdr import](ui-behavior/first-run.md#first-run).

## Factory

Moved to [First run, help menu, What's new and Herdr import](ui-behavior/first-run.md#factory).

## Recent navigation

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#recent-navigation).

## Device rail

Moved to [Device rail, other machines and the phone companion](ui-behavior/devices.md#device-rail).

## Another machine's work on this computer

Moved to [Device rail, other machines and the phone companion](ui-behavior/devices.md#another-machines-work-on-this-computer).

## Start panel

Moved to [Start panel and Usage](ui-behavior/start-usage.md#start-panel).

## Usage

Moved to [Start panel and Usage](ui-behavior/start-usage.md#usage).

## Help menu

Moved to [First run, help menu, What's new and Herdr import](ui-behavior/first-run.md#help-menu).

## What's new and Update history

Moved to [First run, help menu, What's new and Herdr import](ui-behavior/first-run.md#whats-new-and-update-history).

## Importing a Herdr session into Hide

Moved to [First run, help menu, What's new and Herdr import](ui-behavior/first-run.md#importing-a-herdr-session-into-hide).

## Practice window

Moved to [The practice window and its chapters](ui-behavior/practice.md#practice-window).

### Adding a chapter

Moved to [The practice window and its chapters](ui-behavior/practice.md#adding-a-chapter).

## Search keyboard navigation

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#search-keyboard-navigation).

### What a query finds

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#what-a-query-finds).

### What an empty query shows

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#what-an-empty-query-shows).

### The detail

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#the-detail).

### GitHub

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#github).

### Keys and results

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#keys-and-results).

### File search

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#file-search).

## Pane header lineage and ownership

Moved to [Agent rows: Hide AI work, bots, subagents, closing and lineage](ui-behavior/agent-rows.md#pane-header-lineage-and-ownership).

## Project settings

Moved to [Projects: the Project tool, adding, opening, settings and disk](ui-behavior/projects.md#project-settings).

## Settings: each machine's install kit

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#settings-each-machines-install-kit).

### General

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#general).

### Privacy

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#privacy).

### Notifications

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#notifications).

### Usage settings

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#usage-settings).

### GitHub settings

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#github-settings).

### About

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#about).

### Language

Moved to [Settings: Language, Devices and Agents](ui-behavior/settings-language-devices-agents.md#language).

### Models by purpose

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#models-by-purpose).

### Skills & MCP

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#skills--mcp).

### Mission

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#mission).

### Hide AI

Moved to [Settings: general, notifications, skills, missions and Hide AI](ui-behavior/settings.md#hide-ai).

## Mobile companion

Moved to [Device rail, other machines and the phone companion](ui-behavior/devices.md#mobile-companion).

### Settings › Devices' phones

Moved to [Device rail, other machines and the phone companion](ui-behavior/devices.md#settings--devices-phones).

### Settings > Bots

Moved to [Device rail, other machines and the phone companion](ui-behavior/devices.md#settings--bots).

### The phone app

Moved to [Phone app screens](ui-behavior/phone-app.md#the-phone-app).

### Phone demo mode

Moved to [Device rail, other machines and the phone companion](ui-behavior/devices.md#phone-demo-mode).

## Keyboard shortcuts per system

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#keyboard-shortcuts-per-system).

### The rule

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#the-rule).

### Exceptions

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#exceptions).

### In a terminal

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#in-a-terminal).

### Every command

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#every-command).

## Keycaps, tooltips, and icon buttons

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#keycaps-tooltips-and-icon-buttons).

## Sheets, overlays, and abnormal states

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#sheets-overlays-and-abnormal-states).

### Action menu presentation

Moved to [Navigation, search, keyboard shortcuts and overlays](ui-behavior/navigation.md#action-menu-presentation).
