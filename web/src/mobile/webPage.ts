// Where a page of the internet opens from the phone (mission-177): the app's own in-app browser, over the app, on an app whose native
// side has it (`openWeb`, docs/adr/0060-ios-app-host.md); the phone's browser from an older app and from a plain browser. A View an
// agent opened and a link in its words both come here, so one press behaves the same everywhere.

import { appHost } from "./appHost";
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

export function openWebPage(address: string): void {
  if (!appHost() || !address.toLowerCase().startsWith("https:") || !canOpenWeb()) {
    openOutside(address);
    return;
  }
  // An address that is none fails as a refused one does.
  const opened = async () => openWeb(nativeAddress(address));
  opened().catch((error: unknown) => {
    const code = nativeCode(error);
    // Something already covers the page: the press was a second one on the same thing.
    if (code === "busy") return;
    console.warn("phone.open_web_failed", { code });
    openOutside(address);
  });
}
