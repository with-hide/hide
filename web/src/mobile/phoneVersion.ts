/** App message contract, independent of relay envelope version. Raised only for a change an older side would misread, never for an addition (docs/ARCHITECTURE.md). Retain old bundles on deploy. */
export const PHONE_PROTOCOL = 6;
/**
 * The HTTPS port of a computer's tailnet name its direct door answers on (mission-127). The phone's content policy
 * names it and the `hello` names only the host, so the daemon pins the same number (`hided/src/mobile/direct.rs`,
 * whose test reads this line) and the release check reads it here (`scripts/phone-release.mjs`).
 */
export const DIRECT_PORT = 47443;
