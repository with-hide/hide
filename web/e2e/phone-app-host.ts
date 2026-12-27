// The phone page as the Android app serves it: the built bundle at Capacitor's own origin, `https://localhost`, which is how the page
// knows it is in an app (`appHost.ts`). The caller puts a stand-in of Capacitor's bridge in the page.
import type { Page } from "@playwright/test";
import path from "node:path";
import { fileURLToPath } from "node:url";

const dist = fileURLToPath(new URL("../phone-dist/", import.meta.url));

export async function serveAppHost(page: Page): Promise<void> {
  await page.route("https://localhost/**", async (route) => {
    const pathname = new URL(route.request().url()).pathname;
    const file = path.resolve(dist, "." + (pathname.endsWith("/") ? pathname + "index.html" : pathname));
    if (!file.startsWith(dist)) return route.fulfill({ status: 403 });
    return route.fulfill({ path: file, headers: { "Cache-Control": "no-store" } });
  });
}
