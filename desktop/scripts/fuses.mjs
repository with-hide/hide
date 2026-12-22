// The Electron fuses the shipped app is built with, one list for the packager
// and for the end-to-end suite, which runs a copy of Electron flipped the same
// way so that what it proves is what ships (docs/BROWSER_DISPLAYS.md, The file
// boundary).
//
// GrantFileProtocolExtraPrivileges is off: with it on, Electron lets every
// `file:` page read other files and treats all of them as one origin, which a
// browser does not. Off, a local HTML page is an opaque origin that reads only
// what a browser lets a local page read. Hide itself needs none of it: the
// shell is served by hided over loopback, the preload and the main process load
// from the asar, and the status page loads its own script and style, which
// loading allows.
//
// The three Node switches are off: each lets whoever starts the app's own
// executable run their JavaScript as Hide, with the microphone, camera and
// automation grants the operator gave Hide. ELECTRON_RUN_AS_NODE turns the app
// into a plain Node, NODE_OPTIONS loads a file into its main process, and
// `--inspect` (or SIGUSR1) opens a debugger on it. Hide starts none of its
// programs that way. Every other fuse stays at Electron's default; each is its
// own decision.

import { FuseV1Options, FuseVersion, flipFuses, getCurrentFuseWire } from "@electron/fuses";

export const SHIPPED_FUSES = {
  version: FuseVersion.V1,
  [FuseV1Options.RunAsNode]: false,
  [FuseV1Options.EnableNodeOptionsEnvironmentVariable]: false,
  [FuseV1Options.EnableNodeCliInspectArguments]: false,
  [FuseV1Options.GrantFileProtocolExtraPrivileges]: false,
};

/** The shipped fuses with the debugger open, which is how Playwright drives an Electron app; never what ships. */
export const DRIVEN_FUSES = { ...SHIPPED_FUSES, [FuseV1Options.EnableNodeCliInspectArguments]: true };

/**
 * Flips `fuses` in the Electron at `electron`: the executable, or on macOS the
 * `.app`. A flipped macOS binary has lost its signature, so an ad-hoc one is
 * put back; a Developer ID build is signed after this, by the packager.
 */
export async function applyFuses(electron, { fuses = SHIPPED_FUSES, adHocSign = false } = {}) {
  await flipFuses(electron, { ...fuses, resetAdHocDarwinSignature: adHocSign });
}

/** Throws unless the Electron at `electron` has every fuse as `fuses` says, read back from the file itself. */
export async function assertFuses(electron, fuses = SHIPPED_FUSES) {
  const wire = await getCurrentFuseWire(electron);
  for (const [fuse, on] of Object.entries(fuses)) {
    if (fuse === "version") continue;
    // 48 is a disabled fuse's byte ('0'), 49 an enabled one's.
    if (wire[fuse] !== (on ? 49 : 48)) throw new Error(`${electron}: the ${FuseV1Options[fuse]} fuse is not ${on ? "on" : "off"} (state ${wire[fuse]})`);
  }
}
