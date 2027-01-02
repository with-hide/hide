import { ScreenMiniScene } from "./ScreenMiniScene";
import { MobileScene } from "./MobileScene";
import { clientI18n } from "../i18n/translator";
import { requireInterfaceLanguage } from "../i18n/locale";
import { StrictMode } from "react";
import type { Root } from "react-dom/client";
import { Gallery, GalleryFrame } from "./Gallery";
import { CmdkScene, cmdkSceneParams } from "./CmdkScene";
import { GALLERY, type Section } from "./manifest";
import { layGalleryNotices } from "./notices";
import { ServerSessionScene } from "./ServerSessionScene";
import { MissionScreenScene, missionScreenSceneParams } from "./MissionScreenScene";
import { TaskBoardScene, taskBoardSceneParams } from "./TaskBoardScene";
import { AutomationScreenScene, automationScreenSceneParams } from "./AutomationScreenScene";
import { RightLaneScene, rightLaneSceneParams } from "./RightLaneScene";
import { GroupTabsScene } from "./GroupTabsScene";
import { StartPanelScene } from "./StartPanelScene";
import { ViewFeedbackScene, viewFeedbackSceneParams } from "./ViewFeedbackScene";
import { sceneParams, SidebarScene } from "./SidebarScene";
import { AreaFocusScene } from "./AreaFocusScene";
import { OnboardingScene, onboardingSceneParams } from "./OnboardingScene";
import { SessionWorkflowScene } from "./SessionWorkflowScene";
import { CoreLinkScene, coreLinkSceneParams } from "./CoreLinkScene";
import { NodeProjectScene, nodeProjectSceneParams } from "./NodeProjectScene";
import { LandingScene, landingSceneParams } from "./LandingScene";
import { HideAiScene, hideAiSceneParams } from "./HideAiScene";
import { MemoryScene, memorySceneParams } from "./MemoryScene";
import { OverviewScene, overviewSceneParams } from "./OverviewScene";
import { UsageScene } from "./UsageScene";
import { ProjectSettingsScene } from "./ProjectSettingsScene";
import { AddDeviceScene } from "./AddDeviceScene";
import { PairingScene } from "./PairingScene";
import { GuestWorkScene } from "./GuestWorkScene";
import { RemoteSettingsScene } from "./RemoteSettingsScene";
import { AddProjectScene } from "./AddProjectScene";
import { HideAiSettingsScene } from "./HideAiSettingsScene";
import { LabsSettingsScene } from "./LabsSettingsScene";
import { AgentsSettingsScene } from "./AgentsSettingsScene";
import { AgentProfilesScene } from "./AgentProfilesScene";
import { SessionWorkScene } from "./SessionWorkScene";
import { PrCardScene } from "./PrCardScene";
import { PrListScene } from "./PrListScene";
import { CloseTreeScene } from "./CloseTreeScene";
import { ViewsCloseScene } from "./ViewsCloseScene";
import { WhatsNewScene } from "./WhatsNewScene";
import { MissionScene } from "./MissionScene";
import { PlanScene } from "./PlanScene";
import { SharedPartsScene } from "./SharedPartsScene";
import { DeskScene } from "./DeskScene";
import { DeskThreadScene } from "./DeskThreadScene";
import { HideBotScene } from "./HideBotScene";
import { BotAutomationScene } from "./BotAutomationScene";
import { BotGuideScene } from "./BotGuideScene";
import { HideBotTalkScene } from "./HideBotTalkScene";
import { BotToBotScene } from "./BotToBotScene";
import { PracticeScene, practiceSceneParams } from "./PracticeScene";
import { PALETTE_HIDE_CLASS } from "../theme";

export function mountGallery(root: Root) {
  // A scene seeds the stores without the core's notice list; the gallery lays it as the core would.
  layGalleryNotices();
  // The gallery draws Neutral, the palette every Pen frame it is compared with
  // draws (hide-color-theme D-10), though it shares the page whose first paint is Hide.
  document.documentElement.classList.remove(PALETTE_HIDE_CLASS);
  const params = new URLSearchParams(window.location.search);
  const language = params.get("lang");
  if (language) {
    const selected = requireInterfaceLanguage(language);
    void clientI18n.changeLanguage(selected);
    document.documentElement.lang = selected;
  }
  const scene = params.get("scene");
  if (scene !== null) {
    if (scene === "mobile") {
      root.render(<StrictMode><MobileScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "group-tabs") {
      document.title = "hide · Group tabs scene";
      root.render(<StrictMode><GroupTabsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "start-panel") {
      document.title = "hide · Start panel scene";
      root.render(<StrictMode><StartPanelScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "project-settings") {
      root.render(<StrictMode><ProjectSettingsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "add-device") {
      document.title = "hide · Add device scene";
      root.render(<StrictMode><AddDeviceScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "pairing") {
      document.title = "hide · Pairing scene";
      root.render(<StrictMode><PairingScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "guest-work") {
      document.title = "hide · Another machine's work scene";
      root.render(<StrictMode><GuestWorkScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "remote-settings") {
      document.title = "hide · Another computer's Settings scene";
      root.render(<StrictMode><RemoteSettingsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "add-project") {
      document.title = "hide · Add project scene";
      root.render(<StrictMode><AddProjectScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "hide-ai-settings") {
      document.title = "hide · Hide AI settings scene";
      root.render(<StrictMode><HideAiSettingsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "labs-settings") {
      document.title = "hide · Labs settings scene";
      root.render(<StrictMode><LabsSettingsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "agents-settings") {
      document.title = "hide · Agents settings scene";
      root.render(<StrictMode><AgentsSettingsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "agent-profiles") {
      document.title = "hide · Agent profiles scene";
      root.render(<StrictMode><AgentProfilesScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "close-tree") {
      document.title = "hide · Close tree scene";
      root.render(<StrictMode><CloseTreeScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "screen-mini") {
      document.title = "hide · Screen mini scene";
      root.render(<StrictMode><ScreenMiniScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "whats-new") {
      document.title = "hide · What's new scene";
      root.render(<StrictMode><WhatsNewScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "views-close") {
      document.title = "hide · Views close scene";
      root.render(<StrictMode><ViewsCloseScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "pr-card") {
      root.render(<StrictMode><PrCardScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "pr-list") {
      root.render(<StrictMode><PrListScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "mission") {
      document.title = "hide · Mission scene";
      root.render(<StrictMode><MissionScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "practice") {
      root.render(<StrictMode><PracticeScene {...practiceSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "desk-thread") {
      document.title = "hide · Desk thread scene";
      root.render(<StrictMode><DeskThreadScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "hide-bot") {
      document.title = "hide · Hide Bot scene";
      root.render(<StrictMode><HideBotScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "bot-automation") {
      document.title = "hide · Bot automation scene";
      root.render(<StrictMode><BotAutomationScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "bot-guide") {
      document.title = "hide · Hide Bot guide scene";
      root.render(<StrictMode><BotGuideScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "bot-to-bot") {
      document.title = "hide · Bots talking to bots scene";
      root.render(<StrictMode><BotToBotScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "hide-bot-talk") {
      document.title = "hide · Hide Bot conversation scene";
      root.render(<StrictMode><HideBotTalkScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "desk") {
      document.title = "hide · Desk scene";
      root.render(<StrictMode><DeskScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "shared-parts") {
      document.title = "hide · Shared parts scene";
      root.render(<StrictMode><SharedPartsScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "plan") {
      document.title = "hide · Plan scene";
      root.render(<StrictMode><PlanScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "session-record") {
      root.render(<StrictMode><SessionWorkScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "usage" || scene === "usage-history") {
      if (scene === "usage-history") {
        params.set("surface", "history-year");
        params.set("history", params.get("history") ?? (params.get("content") === "long" ? "unpriced" : "reference"));
      }
      root.render(<StrictMode><UsageScene params={params} /></StrictMode>);
      return;
    }
    if (scene === "session-panel" || scene === "pane-header") {
      root.render(<StrictMode><SessionWorkflowScene scene={scene} {...sceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "area-focus") {
      root.render(
        <StrictMode>
          <AreaFocusScene
            theme={params.get("theme") === "light" ? "light" : "dark"}
            palette={params.get("palette") === "hide" ? "hide" : "neutral"}
            state={params.get("state") ?? undefined}
          />
        </StrictMode>,
      );
      return;
    }
    // A scene seeds the app's own stores, so it is one document per scene.
    if (scene === "workspace-servers" || scene === "checkout-git") {
      root.render(<StrictMode><ServerSessionScene scene={scene} {...sceneParams(params)}/></StrictMode>);
      return;
    }
    if (scene === "automation-screen") {
      document.title = "hide · Automation screen scene";
      root.render(<StrictMode><AutomationScreenScene {...automationScreenSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "task-board") {
      document.title = "hide · Task board scene";
      root.render(<StrictMode><TaskBoardScene {...taskBoardSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "mission-screen") {
      document.title = "hide · Mission screen scene";
      root.render(<StrictMode><MissionScreenScene {...missionScreenSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "right-lane") {
      document.title = "hide · Right lane scene";
      root.render(<StrictMode><RightLaneScene {...rightLaneSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "view-opener-feedback") {
      document.title = "hide · View feedback scene";
      root.render(<StrictMode><ViewFeedbackScene {...viewFeedbackSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "onboarding") {
      document.title = "hide · First run scene";
      root.render(<StrictMode><OnboardingScene {...onboardingSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "search-palette") {
      document.title = "hide · ⌘K scene";
      root.render(<StrictMode><CmdkScene {...cmdkSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "landing") {
      document.title = "hide · Landing shots scene";
      root.render(<StrictMode><LandingScene {...landingSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "hide-ai") {
      document.title = "hide · Hide AI scene";
      root.render(<StrictMode><HideAiScene {...hideAiSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "memory") {
      document.title = "hide · Memory scene";
      root.render(<StrictMode><MemoryScene {...memorySceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene === "overview") {
      document.title = "hide · Device Overview scene";
      // No StrictMode here: its simulated unmount runs the lane record's
      // leave, which closes the record a production build keeps open.
      root.render(<OverviewScene {...overviewSceneParams(params)} />);
      return;
    }
    if (scene === "core-link" || scene === "core-link-window") {
      document.title = "hide · Core link scene";
      root.render(<StrictMode><CoreLinkScene {...coreLinkSceneParams(scene, params)} /></StrictMode>);
      return;
    }
    if (scene === "node-project") {
      document.title = "hide · Node project scene";
      root.render(<StrictMode><NodeProjectScene {...nodeProjectSceneParams(params)} /></StrictMode>);
      return;
    }
    if (scene !== "projects-sidebar" && scene !== "sidebar-status-axis") throw new Error(`Unknown gallery scene ${scene}`);
    document.title = "hide · Projects sidebar scene";
    root.render(
      <StrictMode>
        <SidebarScene {...sceneParams(params)} axis={scene === "sidebar-status-axis"} />
      </StrictMode>,
    );
    return;
  }
  const frame = params.get("frame");
  const theme = params.get("theme") === "light" ? "light" : "dark";
  if (frame) {
    // A frame's layer takes focus as it opens; without this the gallery page
    // around the frame would scroll to it on every load.
    const focus = HTMLElement.prototype.focus;
    HTMLElement.prototype.focus = function (options?: FocusOptions) {
      focus.call(this, { ...options, preventScroll: true });
    };
    const cut = frame.indexOf("/");
    const section = frame.slice(0, cut) as Section;
    if (!(section in GALLERY)) throw new Error(`Unknown gallery section ${section}`);
    root.render(
      <StrictMode>
        <GalleryFrame section={section} state={frame.slice(cut + 1)} theme={theme} />
      </StrictMode>,
    );
    return;
  }
  document.title = "hide · System gallery";
  root.render(
    <StrictMode>
      <Gallery />
    </StrictMode>,
  );
}
