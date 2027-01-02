import { mobileRelayEnglish, mobileRelayCatalogs } from "./resources/mobileRelay";
import { mobileDemoEnglish, mobileDemoCatalogs } from "./resources/mobileDemo";
import { groupTabsCatalogs, groupTabsEnglish } from "./resources/groupTabs";
import { overviewBacklogCatalogs, overviewBacklogEnglish } from "../overviewBacklogMessages";
import { overviewUsageCatalogs, overviewUsageEnglish } from "../overviewUsageMessages";
import { overviewHistoryCatalogs, overviewHistoryEnglish } from "../overviewHistoryMessages";
import { overviewGraphCatalogs, overviewGraphEnglish } from "../overviewGraphMessages";
import { menusCatalogs, menusEnglish } from "./resources/menus";
import { projectSettingsCatalogs, projectSettingsEnglish } from "./resources/projectSettings";
import { projectToolCatalogs, projectToolEnglish } from "./resources/projectTool";
import { usageCatalogs, usageEnglish } from "./resources/usage";
import { commandsCatalogs, commandsEnglish } from "./resources/commands";
import { agentSessionsCatalogs, agentSessionsEnglish } from "./resources/agentSessions";
import { taskBoardCatalogs, taskBoardEnglish } from "./resources/taskBoard";
import { taskLensCatalogs, taskLensEnglish } from "./resources/taskLens";
import { missionsCatalogs, missionsEnglish } from "./resources/missions";
import { mobileAutomationsCatalogs, mobileAutomationsEnglish } from "./resources/mobileAutomations";
import { mobileBotsCatalogs, mobileBotsEnglish } from "./resources/mobileBots";
import { missionScreenCatalogs, missionScreenEnglish } from "./resources/missionScreen";
import { automationWordsCatalogs, automationWordsEnglish } from "./resources/automationWords";
import { autoCardCatalogs, autoCardEnglish } from "./resources/autoCard";
import { whatsNewScenesCatalogs, whatsNewScenesEnglish } from "./resources/whatsNewScenes";
import { automationScreenCatalogs, automationScreenEnglish } from "./resources/automationScreen";
import { kindsCatalogs, kindsEnglish } from "./resources/kinds";
import { plansCatalogs, plansEnglish } from "./resources/plans";
import { conversationCatalogs, conversationEnglish } from "./resources/conversation";
import { deskCatalogs, deskEnglish } from "./resources/desk";
import { deskBotsCatalogs, deskBotsEnglish } from "./resources/deskBots";
import { botTalkCatalogs, botTalkEnglish } from "./resources/botTalk";
import { deviceBotCatalogs, deviceBotEnglish } from "./resources/deviceBot";
import { archiveCatalogs, archiveEnglish } from "./resources/archive";
import { boardCatalogs, boardEnglish } from "./resources/board";
import { cleanupCatalogs, cleanupEnglish } from "./resources/cleanup";
import { voiceCatalogs, voiceEnglish } from "./resources/voice";
import { commonCatalogs, commonEnglish } from "./resources/common";
import { agentPresentationCatalogs, agentPresentationEnglish } from "./resources/agentPresentation";
import { devicesCatalogs, devicesEnglish } from "./resources/devices";
import { kitReasonsCatalogs, kitReasonsEnglish } from "./resources/kitReasons";
import { issueReasonsCatalogs, issueReasonsEnglish } from "./resources/issueReasons";
import { agentActionReasonsCatalogs, agentActionReasonsEnglish } from "./resources/agentActionReasons";
import { fileReasonsCatalogs, fileReasonsEnglish } from "./resources/fileReasons";
import { taskReasonsCatalogs, taskReasonsEnglish } from "./resources/taskReasons";
import { deletionGateCatalogs, deletionGateEnglish } from "./resources/deletionGate";
import { githubReasonsCatalogs, githubReasonsEnglish } from "./resources/githubReasons";
import { removalReasonsCatalogs, removalReasonsEnglish } from "./resources/removalReasons";
import { diffReasonsCatalogs, diffReasonsEnglish } from "./resources/diffReasons";
import { wakeReasonsCatalogs, wakeReasonsEnglish } from "./resources/wakeReasons";
import { agentsCatalogs, agentsEnglish } from "./resources/agents";
import { agentProfilesCatalogs, agentProfilesEnglish } from "./resources/agentProfiles";
import { hideAiCatalogs, hideAiEnglish } from "./resources/hideAi";
import { issueSettingsCatalogs, issueSettingsEnglish } from "./resources/issueSettings";
import { settingsCopyCatalogs, settingsCopyEnglish } from "./resources/settingsCopy";
import { historyCatalogs, historyEnglish } from "./resources/history";
import { explorerCatalogs, explorerEnglish } from "./resources/explorer";
import { panesCatalogs, panesEnglish } from "./resources/panes";
import { sessionsCatalogs, sessionsEnglish } from "./resources/sessions";
import { searchCatalogs, searchEnglish } from "./resources/search";
import { documentsCatalogs, documentsEnglish } from "./resources/documents";
import { editorSearchCatalogs, editorSearchEnglish } from "./resources/editorSearch";
import { shellCatalogs, shellEnglish } from "./resources/shell";
import { issuesCatalogs, issuesEnglish } from "./resources/issues";
import { mobileCatalogs, mobileEnglish } from "./resources/mobile";
import { mobileUsageCatalogs, mobileUsageEnglish } from "./resources/mobileUsage";
import { mobileSetupCatalogs, mobileSetupEnglish } from "./resources/mobileSetup";
import { externalToolsCatalogs, externalToolsEnglish } from "./resources/externalTools";
import { askCatalogs, askEnglish } from "./resources/ask";
import { storeCatalogs, storeEnglish } from "./resources/store";
import { pairingCatalogs, pairingEnglish } from "./resources/pairing";
import { coreLinkCatalogs, coreLinkEnglish } from "./resources/coreLink";
import { nativeCatalogs, nativeEnglish } from "./resources/native";
import { overviewCatalogs, overviewEnglish } from "./resources/overview";
import { firstRunCatalogs, firstRunEnglish } from "./resources/firstRun";
import { practiceCatalogs, practiceEnglish } from "./resources/practice";
import { herdrImportCatalogs, herdrImportEnglish } from "./resources/herdrImport";
import { memoryCatalogs, memoryEnglish } from "./resources/memory";
import { suggestionsCatalogs, suggestionsEnglish } from "./resources/suggestions";
import { prWorkCatalogs, prWorkEnglish } from "./resources/prWork";
import { prListCatalogs, prListEnglish } from "./resources/prList";
import { workCatalogs, workEnglish } from "./resources/work";
import { linksCatalogs, linksEnglish } from "./resources/links";
import { feedbackCatalogs, feedbackEnglish } from "./resources/feedback";
import { requestsCatalogs, requestsEnglish } from "./resources/requests";
import { settingsCatalogs, settingsEnglish } from "./resources/settings";
import { workspaceCatalogs, workspaceEnglish } from "./resources/workspace";
import { checkoutGitCatalogs, checkoutGitEnglish } from "./resources/checkoutGit";
import type { Catalogs } from "./schema";
import { coreErrorsCatalogs, coreErrorsEnglish } from "./resources/coreErrors";
import { sessionWorkCatalogs, sessionWorkEnglish } from "./resources/sessionWork";
import { deviceOverviewCatalogs, deviceOverviewEnglish } from "./resources/deviceOverview";
import { startPanelCatalogs, startPanelEnglish } from "./resources/startPanel";
import { overviewRedesignCatalogs, overviewRedesignEnglish } from "./resources/overviewRedesign";

export const english = {
  ...groupTabsEnglish,
  ...menusEnglish,
  ...sessionWorkEnglish,
  ...deviceOverviewEnglish,
  ...startPanelEnglish,
  ...overviewRedesignEnglish,
  ...overviewBacklogEnglish,
  ...overviewUsageEnglish,
  ...overviewHistoryEnglish,
  ...overviewGraphEnglish,
  ...agentSessionsEnglish,
  ...taskBoardEnglish,
  ...taskLensEnglish,
  ...missionsEnglish,
  ...mobileAutomationsEnglish,
  ...mobileBotsEnglish,
  ...missionScreenEnglish,
  ...automationWordsEnglish,
  ...autoCardEnglish,
  ...whatsNewScenesEnglish,
  ...automationScreenEnglish,
  ...plansEnglish,
  ...kindsEnglish,
  ...deskEnglish,
  ...deskBotsEnglish,
  ...botTalkEnglish,
  ...deviceBotEnglish,
  ...conversationEnglish,
  ...archiveEnglish,
  ...shellEnglish,
  ...editorSearchEnglish,
  ...documentsEnglish,
  ...searchEnglish,
  ...panesEnglish,
  ...explorerEnglish,
  ...historyEnglish,
  ...sessionsEnglish,
  ...agentPresentationEnglish,
  ...commonEnglish,
  ...commandsEnglish,
  ...nativeEnglish,
  ...mobileEnglish,
  ...mobileRelayEnglish,
  ...mobileDemoEnglish,
  ...settingsEnglish,
  ...usageEnglish,
  ...cleanupEnglish,
  ...voiceEnglish,
  ...devicesEnglish,
  ...kitReasonsEnglish,
  ...issueReasonsEnglish,
  ...agentActionReasonsEnglish,
  ...fileReasonsEnglish,
  ...taskReasonsEnglish,
  ...deletionGateEnglish,
  ...githubReasonsEnglish,
  ...removalReasonsEnglish,
  ...diffReasonsEnglish,
  ...wakeReasonsEnglish,
  ...mobileUsageEnglish,
  ...mobileSetupEnglish,
  ...externalToolsEnglish,
  ...askEnglish,
  ...storeEnglish,
  ...pairingEnglish,
  ...coreLinkEnglish,
  ...workspaceEnglish,
  ...checkoutGitEnglish,
  ...issueSettingsEnglish,
  ...settingsCopyEnglish,
  ...hideAiEnglish,
  ...agentsEnglish,
  ...agentProfilesEnglish,
  ...requestsEnglish,
  ...issuesEnglish,
  ...prWorkEnglish,
  ...boardEnglish,
  ...prListEnglish,
  ...workEnglish,
  ...linksEnglish,
  ...feedbackEnglish,
  ...overviewEnglish,
  ...firstRunEnglish,
  ...practiceEnglish,
  ...herdrImportEnglish,
  ...memoryEnglish,
  ...suggestionsEnglish,
  ...projectSettingsEnglish,
  ...projectToolEnglish,
  ...coreErrorsEnglish,
} as const;

export type MessageKey = keyof typeof english;

export const catalogs = {
  en: english,
  ko: {
    ...groupTabsCatalogs.ko,
    ...menusCatalogs.ko,
    ...sessionWorkCatalogs.ko,
    ...deviceOverviewCatalogs.ko,
    ...startPanelCatalogs.ko,
    ...overviewRedesignCatalogs.ko,
    ...overviewBacklogCatalogs.ko,
    ...overviewUsageCatalogs.ko,
    ...overviewHistoryCatalogs.ko,
    ...overviewGraphCatalogs.ko,
    ...agentSessionsCatalogs.ko,
    ...taskBoardCatalogs.ko,
    ...taskLensCatalogs.ko,
    ...missionsCatalogs.ko,
    ...mobileAutomationsCatalogs.ko,
    ...mobileBotsCatalogs.ko,
    ...missionScreenCatalogs.ko,
    ...automationWordsCatalogs.ko,
    ...autoCardCatalogs.ko,
    ...whatsNewScenesCatalogs.ko,
    ...automationScreenCatalogs.ko,
    ...plansCatalogs.ko,
    ...kindsCatalogs.ko,
    ...deskCatalogs.ko,
    ...deskBotsCatalogs.ko,
    ...botTalkCatalogs.ko,
    ...deviceBotCatalogs.ko,
    ...conversationCatalogs.ko,
    ...archiveCatalogs.ko,
    ...shellCatalogs.ko,
    ...editorSearchCatalogs.ko,
    ...documentsCatalogs.ko,
    ...searchCatalogs.ko,
    ...panesCatalogs.ko,
    ...explorerCatalogs.ko,
    ...historyCatalogs.ko,
    ...sessionsCatalogs.ko,
    ...agentPresentationCatalogs.ko,
    ...commonCatalogs.ko,
    ...commandsCatalogs.ko,
    ...nativeCatalogs.ko,
    ...mobileCatalogs.ko,
    ...mobileRelayCatalogs.ko,
    ...mobileDemoCatalogs.ko,
    ...settingsCatalogs.ko,
    ...usageCatalogs.ko,
    ...cleanupCatalogs.ko,
    ...voiceCatalogs.ko,
    ...devicesCatalogs.ko,
    ...kitReasonsCatalogs.ko,
    ...issueReasonsCatalogs.ko,
    ...agentActionReasonsCatalogs.ko,
    ...fileReasonsCatalogs.ko,
    ...taskReasonsCatalogs.ko,
    ...deletionGateCatalogs.ko,
    ...githubReasonsCatalogs.ko,
    ...removalReasonsCatalogs.ko,
    ...diffReasonsCatalogs.ko,
    ...wakeReasonsCatalogs.ko,
    ...mobileUsageCatalogs.ko,
    ...mobileSetupCatalogs.ko,
    ...externalToolsCatalogs.ko,
    ...askCatalogs.ko,
    ...storeCatalogs.ko,
    ...pairingCatalogs.ko,
    ...coreLinkCatalogs.ko,
    ...workspaceCatalogs.ko,
    ...checkoutGitCatalogs.ko,
    ...issueSettingsCatalogs.ko,
    ...settingsCopyCatalogs.ko,
    ...hideAiCatalogs.ko,
    ...agentsCatalogs.ko,
    ...agentProfilesCatalogs.ko,
    ...requestsCatalogs.ko,
    ...issuesCatalogs.ko,
    ...prWorkCatalogs.ko,
    ...boardCatalogs.ko,
    ...prListCatalogs.ko,
    ...workCatalogs.ko,
    ...linksCatalogs.ko,
    ...feedbackCatalogs.ko,
    ...overviewCatalogs.ko,
    ...firstRunCatalogs.ko,
    ...practiceCatalogs.ko,
    ...herdrImportCatalogs.ko,
    ...memoryCatalogs.ko,
    ...suggestionsCatalogs.ko,
    ...projectSettingsCatalogs.ko,
    ...projectToolCatalogs.ko,
    ...coreErrorsCatalogs.ko,
  },
  "zh-CN": {
    ...groupTabsCatalogs["zh-CN"],
    ...menusCatalogs["zh-CN"],
    ...sessionWorkCatalogs["zh-CN"],
    ...deviceOverviewCatalogs["zh-CN"],
    ...startPanelCatalogs["zh-CN"],
    ...overviewRedesignCatalogs["zh-CN"],
    ...overviewBacklogCatalogs["zh-CN"],
    ...overviewUsageCatalogs["zh-CN"],
    ...overviewHistoryCatalogs["zh-CN"],
    ...overviewGraphCatalogs["zh-CN"],
    ...agentSessionsCatalogs["zh-CN"],
    ...taskBoardCatalogs["zh-CN"],
    ...taskLensCatalogs["zh-CN"],
    ...missionsCatalogs["zh-CN"],
    ...mobileAutomationsCatalogs["zh-CN"],
    ...mobileBotsCatalogs["zh-CN"],
    ...missionScreenCatalogs["zh-CN"],
    ...automationWordsCatalogs["zh-CN"],
    ...autoCardCatalogs["zh-CN"],
    ...whatsNewScenesCatalogs["zh-CN"],
    ...automationScreenCatalogs["zh-CN"],
    ...plansCatalogs["zh-CN"],
    ...kindsCatalogs["zh-CN"],
    ...deskCatalogs["zh-CN"],
    ...deskBotsCatalogs["zh-CN"],
    ...botTalkCatalogs["zh-CN"],
    ...deviceBotCatalogs["zh-CN"],
    ...conversationCatalogs["zh-CN"],
    ...archiveCatalogs["zh-CN"],
    ...shellCatalogs["zh-CN"],
    ...editorSearchCatalogs["zh-CN"],
    ...documentsCatalogs["zh-CN"],
    ...searchCatalogs["zh-CN"],
    ...panesCatalogs["zh-CN"],
    ...explorerCatalogs["zh-CN"],
    ...historyCatalogs["zh-CN"],
    ...sessionsCatalogs["zh-CN"],
    ...agentPresentationCatalogs["zh-CN"],
    ...commonCatalogs["zh-CN"],
    ...commandsCatalogs["zh-CN"],
    ...nativeCatalogs["zh-CN"],
    ...mobileCatalogs["zh-CN"],
    ...mobileRelayCatalogs["zh-CN"],
    ...mobileDemoCatalogs["zh-CN"],
    ...settingsCatalogs["zh-CN"],
    ...usageCatalogs["zh-CN"],
    ...cleanupCatalogs["zh-CN"],
    ...voiceCatalogs["zh-CN"],
    ...devicesCatalogs["zh-CN"],
    ...kitReasonsCatalogs["zh-CN"],
    ...issueReasonsCatalogs["zh-CN"],
    ...agentActionReasonsCatalogs["zh-CN"],
    ...fileReasonsCatalogs["zh-CN"],
    ...taskReasonsCatalogs["zh-CN"],
    ...deletionGateCatalogs["zh-CN"],
    ...githubReasonsCatalogs["zh-CN"],
    ...removalReasonsCatalogs["zh-CN"],
    ...diffReasonsCatalogs["zh-CN"],
    ...wakeReasonsCatalogs["zh-CN"],
    ...mobileUsageCatalogs["zh-CN"],
    ...mobileSetupCatalogs["zh-CN"],
    ...externalToolsCatalogs["zh-CN"],
    ...askCatalogs["zh-CN"],
    ...storeCatalogs["zh-CN"],
    ...pairingCatalogs["zh-CN"],
    ...coreLinkCatalogs["zh-CN"],
    ...workspaceCatalogs["zh-CN"],
    ...checkoutGitCatalogs["zh-CN"],
    ...issueSettingsCatalogs["zh-CN"],
    ...settingsCopyCatalogs["zh-CN"],
    ...hideAiCatalogs["zh-CN"],
    ...agentsCatalogs["zh-CN"],
    ...agentProfilesCatalogs["zh-CN"],
    ...requestsCatalogs["zh-CN"],
    ...issuesCatalogs["zh-CN"],
    ...prWorkCatalogs["zh-CN"],
    ...boardCatalogs["zh-CN"],
    ...prListCatalogs["zh-CN"],
    ...workCatalogs["zh-CN"],
    ...linksCatalogs["zh-CN"],
    ...feedbackCatalogs["zh-CN"],
    ...overviewCatalogs["zh-CN"],
    ...firstRunCatalogs["zh-CN"],
    ...practiceCatalogs["zh-CN"],
    ...herdrImportCatalogs["zh-CN"],
    ...memoryCatalogs["zh-CN"],
    ...suggestionsCatalogs["zh-CN"],
    ...projectSettingsCatalogs["zh-CN"],
    ...projectToolCatalogs["zh-CN"],
    ...coreErrorsCatalogs["zh-CN"],
  },
  ja: {
    ...groupTabsCatalogs.ja,
    ...menusCatalogs.ja,
    ...sessionWorkCatalogs.ja,
    ...deviceOverviewCatalogs.ja,
    ...startPanelCatalogs.ja,
    ...overviewRedesignCatalogs.ja,
    ...overviewBacklogCatalogs.ja,
    ...overviewUsageCatalogs.ja,
    ...overviewHistoryCatalogs.ja,
    ...overviewGraphCatalogs.ja,
    ...agentSessionsCatalogs.ja,
    ...taskBoardCatalogs.ja,
    ...taskLensCatalogs.ja,
    ...missionsCatalogs.ja,
    ...mobileAutomationsCatalogs.ja,
    ...mobileBotsCatalogs.ja,
    ...missionScreenCatalogs.ja,
    ...automationWordsCatalogs.ja,
    ...autoCardCatalogs.ja,
    ...whatsNewScenesCatalogs.ja,
    ...automationScreenCatalogs.ja,
    ...plansCatalogs.ja,
    ...kindsCatalogs.ja,
    ...deskCatalogs.ja,
    ...deskBotsCatalogs.ja,
    ...botTalkCatalogs.ja,
    ...deviceBotCatalogs.ja,
    ...conversationCatalogs.ja,
    ...archiveCatalogs.ja,
    ...shellCatalogs.ja,
    ...editorSearchCatalogs.ja,
    ...documentsCatalogs.ja,
    ...searchCatalogs.ja,
    ...panesCatalogs.ja,
    ...explorerCatalogs.ja,
    ...historyCatalogs.ja,
    ...sessionsCatalogs.ja,
    ...agentPresentationCatalogs.ja,
    ...commonCatalogs.ja,
    ...commandsCatalogs.ja,
    ...nativeCatalogs.ja,
    ...mobileCatalogs.ja,
    ...mobileRelayCatalogs.ja,
    ...mobileDemoCatalogs.ja,
    ...settingsCatalogs.ja,
    ...usageCatalogs.ja,
    ...cleanupCatalogs.ja,
    ...voiceCatalogs.ja,
    ...devicesCatalogs.ja,
    ...kitReasonsCatalogs.ja,
    ...issueReasonsCatalogs.ja,
    ...agentActionReasonsCatalogs.ja,
    ...fileReasonsCatalogs.ja,
    ...taskReasonsCatalogs.ja,
    ...deletionGateCatalogs.ja,
    ...githubReasonsCatalogs.ja,
    ...removalReasonsCatalogs.ja,
    ...diffReasonsCatalogs.ja,
    ...wakeReasonsCatalogs.ja,
    ...mobileUsageCatalogs.ja,
    ...mobileSetupCatalogs.ja,
    ...externalToolsCatalogs.ja,
    ...askCatalogs.ja,
    ...storeCatalogs.ja,
    ...pairingCatalogs.ja,
    ...coreLinkCatalogs.ja,
    ...workspaceCatalogs.ja,
    ...checkoutGitCatalogs.ja,
    ...issueSettingsCatalogs.ja,
    ...settingsCopyCatalogs.ja,
    ...hideAiCatalogs.ja,
    ...agentsCatalogs.ja,
    ...agentProfilesCatalogs.ja,
    ...requestsCatalogs.ja,
    ...issuesCatalogs.ja,
    ...prWorkCatalogs.ja,
    ...boardCatalogs.ja,
    ...prListCatalogs.ja,
    ...workCatalogs.ja,
    ...linksCatalogs.ja,
    ...feedbackCatalogs.ja,
    ...overviewCatalogs.ja,
    ...firstRunCatalogs.ja,
    ...practiceCatalogs.ja,
    ...herdrImportCatalogs.ja,
    ...memoryCatalogs.ja,
    ...suggestionsCatalogs.ja,
    ...projectSettingsCatalogs.ja,
    ...projectToolCatalogs.ja,
    ...coreErrorsCatalogs.ja,
  },
} satisfies Catalogs<typeof english>;
