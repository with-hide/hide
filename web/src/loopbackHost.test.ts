import { describe, expect, it } from "vitest";
import cases from "../../contracts/local-network-hosts.json";
import { isLocalNetworkHost } from "./loopbackHost";

describe("a host of this machine or a private network", () => {
  // The same cases judge what a phone may open itself (hided/src/mobile/public_page.rs), so the two cannot drift apart.
  it("is told from a public one as hided tells it", () => {
    const judged = (host: string) => isLocalNetworkHost(new URL(`https://${host}/`).hostname);
    for (const host of cases.local) expect(judged(host), host).toBe(true);
    for (const host of cases.public) expect(judged(host), host).toBe(false);
  });
});
