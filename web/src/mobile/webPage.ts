// Where a page of the internet opens from the phone (mission-177): the app's own in-app browser, over the app, on an app whose native
// side has it (`openWeb`, docs/adr/0060-ios-app-host.md); the phone's browser from an older app and from a plain browser. A View an
// agent opened and a link in its words both come here, so one press behaves the same everywhere.

import { appHost, appPlatform } from "./appHost";
import { canOpenWeb, nativeCode, openWeb } from "./appBridge";

/** An address as Android's parser takes it: a browser's own spelling, with the marks it leaves in a query that Android refuses. */
export function nativeAddress(address: string): string {
  return new URL(address).href.replace(/[|^{}]/g, (mark) => encodeURIComponent(mark));
}

/** Leaves for the phone's browser, by the new-tab link every page draws: the app's host opens it outside the page. */
function openOutside(address: string): void {
  // In the page for the moment of the press: a link outside the document follows nowhere (HTML, following hyperlinks).
  const link = document.createElement("a");
  link.href = address;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  link.hidden = true;
  document.body.append(link);
  link.click();
  link.remove();
}

/** The iPhone app's own browser stands over the page. */
let over = false;
/** The person left the app from that browser, which Capacitor tells the page (`pause`, `resume`): the page itself stays hidden. */
let left = false;

/**
 * Whether a hidden page is only covered by the app's own browser: the app is still in front and the person comes back to this page.
 * Only the iPhone app's page hears that it is hidden there; the Android app's web view keeps it seen (docs/adr/0061-android-app-host.md).
 */
export const underWebPage = () => over && !left;

/** Counted from the press, since the page can hear that it is hidden before the call answers. */
function cover(): void {
  if (appPlatform() !== "ios") return;
  over = true;
  left = false;
  for (const event of WHERE) document.addEventListener(event, follow);
}

function uncover(): void {
  over = false;
  for (const event of WHERE) document.removeEventListener(event, follow);
}

const WHERE = ["visibilitychange", "pause", "resume"];

function follow(event: Event): void {
  if (event.type !== "visibilitychange") left = event.type === "pause";
  else if (document.visibilityState !== "hidden") uncover();
}

export function openWebPage(address: string): void {
  if (!appHost() || !address.toLowerCase().startsWith("https:") || !canOpenWeb()) {
    openOutside(address);
    return;
  }
  // An address that is none fails as a refused one does.
  const opened = async () => openWeb(nativeAddress(address));
  cover();
  opened().catch((error: unknown) => {
    const code = nativeCode(error);
    // Something already covers the page: the press was a second one on the same thing.
    if (code === "busy") return;
    uncover();
    console.warn("phone.open_web_failed", { code });
    openOutside(address);
  });
}
