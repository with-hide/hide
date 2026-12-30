// What a browser display's page says it is (docs/browser-displays/page-behavior.md,
// The page and its limits): Electron's own user agent without its
// `Electron/<version>` token. Google sends a browser whose user agent carries
// that token down its embedded-browser sign-in, which ends at "this browser is
// no longer supported", and refuses one that claims to be plain Chrome at the
// email step; Hide's name and the Chromium version, kept, are what it is.

/**
 * The user agent a web page sends and reads: `agent`, Electron's default
 * (`app.userAgentFallback`), with its one `Electron/<version>` token taken
 * out. An agent with no such token, or more than one, throws: what is left
 * would not be Electron's words less the token.
 */
export function pageUserAgent(agent: string): string {
  const tokens = agent.match(/ Electron\/\S+(?= )/g) ?? [];
  if (tokens.length !== 1) throw new Error(`expected one Electron token in the user agent: ${agent}`);
  return agent.replace(tokens[0]!, "");
}
