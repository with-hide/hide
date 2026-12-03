// A pairing page for the phone's own tests (mission-127: every phone pairs with the relay QR on the app's origin): the page opens
// a QR for one computer, and the session socket it dials is the test's own `WebSocket` stand-in, spoken to in plain JSON. What
// is under test is the app above the session; the session's roads and cipher are relaySocket.test.ts's and
// hide-relay-protocol's.

import { vi } from "vitest";
import type { PairingQr } from "../../../hide-relay-protocol/web";

/** The computer the page pairs with. */
export const TEST_QR: PairingQr = { v: 2, name: "Mac", device_key: "d".repeat(43), noise_key: "n".repeat(43), room: "r".repeat(43), code: "c".repeat(22) };

/**
 * From the next import of the phone app on, the page is the app origin's (`/p/<n>/`), it opens `TEST_QR`, and each session socket
 * is `new WebSocket(...)`, the test's stand-in. Call before the test's `vi.resetModules()` and imports.
 */
export function pairingPage(): void {
  vi.doMock("./relayRuntime", async (original) => ({
    ...(await original<typeof import("./relayRuntime")>()),
    hostedPhone: () => true,
    takePairing: async () => TEST_QR,
  }));
  vi.doMock("./relaySocket", async (original) => ({
    ...(await original<typeof import("./relaySocket")>()),
    // A constructor that returns an object makes `new` give that object: the stand-in is the session socket.
    RelaySocket: class { constructor() { return new WebSocket("wss://relay.test/ws"); } },
  }));
}

/** Opens the pairing page on a freshly imported `connection`: `TEST_QR`'s computer, before Connect. */
export async function openPairing(connection: typeof import("./connection")): Promise<void> {
  connection.start();
  await vi.waitFor(() => {
    if (!connection.currentHost()) throw new Error("the pairing page has not opened");
  });
}

/** Opens the pairing page of a freshly imported `connection` and presses Connect. */
export async function pairOn(connection: typeof import("./connection")): Promise<void> {
  await openPairing(connection);
  connection.pairNow();
}
