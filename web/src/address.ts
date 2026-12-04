// What a typed target names, read from its spelling alone: the rule `hide browser open` (hided/src/browser_cli.rs,
// `address`) and the View's address field share for a target that names its scheme. Plain text with no imports, so the
// phone's conversation reads it too.

/** A host and its port with no scheme (`localhost:3000`), which loads as a web address. */
const HOST_PORT = /^[^/\\:\s]+:\d+(?:[/?#]|$)/u;

/**
 * Whether `text` names its scheme (`https:`, `file:`, `about:`), to load as written: two letters or more before `:`, so
 * a Windows drive (`C:/site`) is not one, and never a host and its port.
 */
export function hasScheme(text: string): boolean {
  return /^[a-z][a-z0-9+.-]+:/iu.test(text) && !HOST_PORT.test(text);
}

/** The extensions of an HTML file, which opens in a View as the page it is: the core's `HTML_EXTENSIONS` (`hide_platform::path`). */
export const HTML_EXTENSIONS: readonly string[] = ["html", "htm", "xhtml"];

/** Whether a file is a page: its extension is one of `HTML_EXTENSIONS`, in any case. */
export function isHtmlFile(path: string): boolean {
  const name = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
  const dot = name.lastIndexOf(".");
  return dot > 0 && HTML_EXTENSIONS.includes(name.slice(dot + 1).toLowerCase());
}

/**
 * The HTML file a page shows, read from its `file:` address as the core reads
 * it (`view_layout::file_of_page`): a Windows drive is `file:///C:/a`, so the
 * path is `C:/a`. Null for a web page, another host's file and a file that is
 * not HTML.
 */
export function filePageOf(url: string): string | null {
  if (!/^file:/i.test(url)) return null;
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  if (parsed.host !== "" && parsed.host.toLowerCase() !== "localhost") return null;
  let path: string;
  try {
    path = decodeURIComponent(parsed.pathname);
  } catch {
    return null;
  }
  if (/^\/[A-Za-z]:\//.test(path)) path = path.slice(1);
  return isHtmlFile(path) ? path : null;
}
