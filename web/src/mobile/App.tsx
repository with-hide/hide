// The phone app: what its screens need around them, the demo's bar and the stack its screens stand in (`PageStack.tsx`). Every value
// comes from the store the socket writes.

import { useEffect, type ReactNode } from "react";
import { useAppNotices } from "./useAppNotices";
import { PageStack } from "./PageStack";
import { outOfReach, usePhone } from "./store";
import { foldOverBox } from "./viewport";
import { DemoBar } from "./Demo";
import { StillReaderContext } from "../pageStills";
import { SentFileOpenerContext, SentPictureReaderContext } from "../sentPictures";
import { LinkOpenContext, type LinkOpener } from "../linkOpen";
import { DrawnPlain } from "../MarkdownText";
import { PicturePreview } from "../components/conversation/image-preview";
import { TooltipProvider } from "../components/ui/tooltip";
import { openSentFile, phoneSentPictures, phoneStillSource } from "./stills";
import { SentFileViewer } from "./Looks";
import { KeptLookViewer } from "./KeptLooks";
import { StartSheet } from "./StartSheet";
import { openWebPage } from "./webPage";
import { ThreadAutos } from "../components/desk/thread-face";
import { PHONE_THREAD_AUTOS } from "./botAutomations";
import { PHONE_TALK_BOTS } from "./botDesk";
import { TalkBots } from "../components/desk/bot-talk";

export function App() {
  const demo = usePhone((s) => s.demo);
  useAppNotices(!demo);
  // What the person opened over a box goes with the app that drew it.
  useEffect(() => foldOverBox, []);
  // Every screen stands in a box of its own rather than on the page (`PageStack`), so a list bounces at its ends in the iOS app, whose
  // page does not, and a demo's bar stays over it. A browser's toolbar no longer folds away for a list, as it never did for a conversation.
  return (
    <Shared>
      <div className="flex h-full flex-col">
        {demo ? <DemoBar /> : null}
        <PageStack />
      </div>
    </Shared>
  );
}

/**
 * What the desktop's parts the phone draws with need around them: the hints of a part's buttons (`ImagePreview`'s ‹ ›, which
 * a press never opens), the readers of a mission step's kept pictures and of the pictures the operator sent, over the phone
 * link (`pageStills.ts`, `sentPictures.ts`, `stills.ts`), the second only from a computer that sends them, and the one picture
 * a conversation has open large (`PicturePreview`), which a session's and a bot thread's messages open theirs in. Every message is
 * drawn without an editor (`DrawnPlain`).
 */
function Shared({ children }: { children: ReactNode }) {
  // A picture is read only over a live link, so a short loss spends none of its tries; what is drawn stays, and a file stays a press.
  const reads = usePhone((s) => s.sentFiles && s.connected);
  const opens = usePhone((s) => s.sentFiles && !outOfReach(s));
  return (
    <TooltipProvider>
      <StillReaderContext.Provider value={phoneStillSource}>
        <SentPictureReaderContext.Provider value={reads ? phoneSentPictures : null}>
          {/* A sent file the conversation draws no picture of opens full screen over the screen it was pressed on (mission-135 tray-phone). */}
          <SentFileOpenerContext.Provider value={opens ? openSentFile : null}>
            <LinkOpenContext.Provider value={PHONE_LINKS}>
              <ThreadAutos.Provider value={PHONE_THREAD_AUTOS}>
                <TalkBots.Provider value={PHONE_TALK_BOTS}>
                  <DrawnPlain.Provider value><PicturePreview>{children}</PicturePreview></DrawnPlain.Provider>
                </TalkBots.Provider>
              </ThreadAutos.Provider>
              <SentFileViewer />
              <KeptLookViewer />
              {/* Opened from any list's `+`, and once started it goes down over the list it turns to. */}
              <StartSheet />
            </LinkOpenContext.Provider>
          </SentFileOpenerContext.Provider>
        </SentPictureReaderContext.Provider>
      </StillReaderContext.Provider>
    </TooltipProvider>
  );
}

/**
 * Where a link in an agent's words goes on the phone (`MarkdownText`, a session's conversation and a Hide Bot thread, and the phone's
 * own Markdown): where a page an agent opened as a View goes (`openWebPage`).
 */
const PHONE_LINKS: LinkOpener = {
  open: openWebPage,
  modifier: () => false,
};
