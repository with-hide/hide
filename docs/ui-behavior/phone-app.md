# Phone app screens

- Code: `web/src/mobile/`, `mobile/`
- Index: [UI_BEHAVIOR.md](../UI_BEHAVIOR.md)

This guide is kept as pieces under [docs/ui-behavior/phone-app/](phone-app/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/ui-behavior/phone-app.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [Shared parts, motion and the connection](phone-app/shared-parts.md) | `web/src/mobile/layout.tsx`, `web/src/mobile/mobile.css`, `web/src/mobile/App.tsx`, `web/src/mobile/PageStack.tsx`, `web/src/mobile/stack.ts`, `web/src/mobile/slide.ts`, `web/src/mobile/edge.ts`, `web/src/mobile/appBack.ts`, `web/src/mobile/viewport.ts`, `web/src/mobile/keptTop.ts`, `web/src/mobile/link.ts`, `web/src/mobile/OfflineText.tsx`, `web/src/components/ui/sheet.tsx`, `web/src/components/ui/sheet-pull.ts`, `web/src/components/ui/press.ts`, `mobile/` |
| [The agent list and its head](phone-app/list.md) | `web/src/mobile/ListScreen.tsx`, `web/src/mobile/ListRows.tsx`, `web/src/mobile/Gathered.tsx`, `web/src/mobile/gather.ts`, `web/src/mobile/HostPicker.tsx`, `web/src/mobile/HostList.tsx`, `web/src/mobile/UsageRings.tsx`, `web/src/mobile/usageModel.ts`, `web/src/mobile/TabBar.tsx`, `web/src/components/list-motion.tsx` |
| [The first screen, the start sheet, Settings and notifications](phone-app/start-and-settings.md) | `web/src/mobile/StartScreens.tsx`, `web/src/mobile/loader.tsx`, `web/src/mobile/ScanQr.tsx`, `web/src/mobile/StartSheet.tsx`, `web/src/mobile/StartWords.tsx`, `web/src/mobile/AgentChoice.tsx`, `web/src/mobile/start.ts`, `web/src/mobile/SettingsScreen.tsx`, `web/src/mobile/SettingsParts.tsx`, `web/src/mobile/push.ts`, `web/src/mobile/appPush.ts`, `web/src/mobile/appNotices.ts`, `hided/src/mobile/push.rs` |
| [An agent's page and its conversation](phone-app/conversation.md) | `web/src/mobile/Detail.tsx`, `web/src/mobile/DetailHead.tsx`, `web/src/mobile/TalkHead.tsx`, `web/src/mobile/TalkRoom.tsx`, `web/src/mobile/messages.ts`, `web/src/mobile/keptTalk.ts`, `web/src/mobile/newWords.ts`, `web/src/mobile/parts.tsx`, `web/src/mobile/FindBar.tsx`, `web/src/mobile/sessionFind.ts`, `web/src/mobile/markdown.tsx`, `hided/src/mobile/conversation.rs` |
| [An agent's results on the phone](phone-app/results.md) | `web/src/mobile/Looks.tsx`, `web/src/mobile/LookChanges.tsx`, `web/src/mobile/LookPdf.tsx`, `web/src/mobile/lookPages.ts`, `web/src/mobile/lookContent.ts`, `web/src/mobile/KeptLooks.tsx`, `web/src/mobile/webPage.ts` |
| [Replying and answering](phone-app/reply.md) | `web/src/mobile/Detail.tsx`, `web/src/mobile/sentWords.ts`, `web/src/mobile/later.ts`, `web/src/mobile/giveBack.ts`, `web/src/mobile/QuickKeys.tsx`, `web/src/mobile/KeyChooser.tsx`, `web/src/mobile/HeldKeyField.tsx`, `web/src/mobile/terminalKeys.ts`, `web/src/mobile/Attachments.tsx`, `web/src/mobile/uploads.ts`, `web/src/mobile/QueueGroup.tsx`, `web/src/mobile/AskCard.tsx`, `web/src/mobile/AskChoices.tsx` |
| [Missions and pull requests](phone-app/missions-and-prs.md) | `web/src/mobile/MissionsScreen.tsx`, `web/src/mobile/MissionDetail.tsx`, `web/src/mobile/MissionSteps.tsx`, `web/src/mobile/missionFlow.ts`, `web/src/mobile/missionModel.ts`, `web/src/mobile/PrsScreen.tsx`, `web/src/mobile/PrDetail.tsx`, `web/src/mobile/PrFilePage.tsx`, `web/src/mobile/prFileRead.ts`, `web/src/mobile/PrDelegateSheet.tsx`, `web/src/mobile/prModel.ts` |
| [Bots and automations](phone-app/bots.md) | `web/src/mobile/BotsScreen.tsx`, `web/src/mobile/BotRoom.tsx`, `web/src/mobile/BotThread.tsx`, `web/src/mobile/BotThreadList.tsx`, `web/src/mobile/BotTalk.tsx`, `web/src/mobile/BotBox.tsx`, `web/src/mobile/botThreads.ts`, `web/src/mobile/botChecks.tsx`, `web/src/mobile/MessageSheet.tsx`, `web/src/mobile/AutomationDetail.tsx`, `web/src/mobile/AutomationRows.tsx`, `web/src/mobile/botAutomations.tsx` |

## The phone app

Moved to [Shared parts, motion and the connection](phone-app/shared-parts.md#the-phone-app).

## Parts every screen shares

Moved to [Shared parts, motion and the connection](phone-app/shared-parts.md#parts-every-screen-shares).

## Moving between screens

Moved to [Shared parts, motion and the connection](phone-app/shared-parts.md#moving-between-screens).

## Launch and reconnect

Moved to [Shared parts, motion and the connection](phone-app/shared-parts.md#launch-and-reconnect).

## The list's head

Moved to [The agent list and its head](phone-app/list.md#the-lists-head).

## The device sheet and every computer

Moved to [The agent list and its head](phone-app/list.md#the-device-sheet-and-every-computer).

## The groups and rows

Moved to [The agent list and its head](phone-app/list.md#the-groups-and-rows).

## The bar at the foot

Moved to [The agent list and its head](phone-app/list.md#the-bar-at-the-foot).

## Pairing and the first screen

Moved to [The first screen, the start sheet, Settings and notifications](phone-app/start-and-settings.md#pairing-and-the-first-screen).

## Scanning the QR

Moved to [The first screen, the start sheet, Settings and notifications](phone-app/start-and-settings.md#scanning-the-qr).

## The start sheet

Moved to [The first screen, the start sheet, Settings and notifications](phone-app/start-and-settings.md#the-start-sheet).

## Settings

Moved to [The first screen, the start sheet, Settings and notifications](phone-app/start-and-settings.md#settings).

## Notifications

Moved to [The first screen, the start sheet, Settings and notifications](phone-app/start-and-settings.md#notifications).

## An agent's page

Moved to [An agent's page and its conversation](phone-app/conversation.md#an-agents-page).

## The conversation

Moved to [An agent's page and its conversation](phone-app/conversation.md#the-conversation).

## Opening on the last words

Moved to [An agent's page and its conversation](phone-app/conversation.md#opening-on-the-last-words).

## The terminal tab

Moved to [An agent's page and its conversation](phone-app/conversation.md#the-terminal-tab).

## Finding in a conversation

Moved to [An agent's page and its conversation](phone-app/conversation.md#finding-in-a-conversation).

## An agent that sleeps or is gone

Moved to [An agent's page and its conversation](phone-app/conversation.md#an-agent-that-sleeps-or-is-gone).

## 볼 것

Moved to [An agent's results on the phone](phone-app/results.md#볼-것).

## The reply field

Moved to [Replying and answering](phone-app/reply.md#the-reply-field).

## The quick keys

Moved to [Replying and answering](phone-app/reply.md#the-quick-keys).

## Files in a reply

Moved to [Replying and answering](phone-app/reply.md#files-in-a-reply).

## Words that wait

Moved to [Replying and answering](phone-app/reply.md#words-that-wait).

## Answering what the agent asks

Moved to [Replying and answering](phone-app/reply.md#answering-what-the-agent-asks).

## Missions

Moved to [Missions and pull requests](phone-app/missions-and-prs.md#missions).

## Pull requests

Moved to [Missions and pull requests](phone-app/missions-and-prs.md#pull-requests).

## Automations

Moved to [Bots and automations](phone-app/bots.md#automations).

## Bots

Moved to [Bots and automations](phone-app/bots.md#bots).
