// An outside file's tab body (PRD outside-path-in-hide): the file the desktop
// host granted this window, drawn read-only in the viewer its kind opens in,
// the same image, PDF and video viewers a checkout file uses, a page for HTML
// and a read-only text view for everything else. Shown, the tab wakes its
// file if it slept, and says so when the file is gone or changed since
// (`ExternalFiles.wake` in desktop/src/main/externalFiles.ts). Another
// window, which holds no grant, draws the file's name and nothing of it (B19), except another
// machine's screen, which shows a file an agent of that machine opened: an
// HTML file's page loaded from that machine's route, and an image, a PDF or
// a text file read whole from that machine by its View, in the same viewers
// (docs/BROWSER_DISPLAYS.md, Its outside files).

import { highlightSpecialChars, drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from "@codemirror/view";
import { Compartment, EditorState } from "@codemirror/state";
import { defaultKeymap } from "@codemirror/commands";
import { search, searchKeymap } from "@codemirror/search";
import { useEffect, useMemo, useRef } from "react";
import type { Actions } from "./actions";
import { AreaEmpty } from "./AreaEmpty";
import { ExternalPage } from "./BrowserDisplay";
import { browserBridge } from "./host";
import { Button } from "./components/ui/button";
import { lineOffset, takeLine } from "./editor/lineRequest";
import { languageLoader } from "./editor/languages";
import { editorPhrases } from "./editor/phrases";
import { baseTheme, scaleTheme } from "./editor/theme";
import { externalLineKey, outsideFromScreen, useExternalBytes, useExternalGrant, useExternalWake, useScreenOutsideBytes, useShownGrant, type ExternalBytes } from "./externalFiles";
import type { ExternalWakeFailure } from "./host";
import { useInterfaceTranslation } from "./i18n/client";
import type { ViewDisplaySnapshot } from "./snapshot";
import { useShellStore } from "./store";
import type { ViewWorkspace } from "./viewLayout";
import { ImageBody, PdfBody, VideoBody, ViewerNotice } from "./viewers/FileViewer";
import type { FileBytesState } from "./viewers/useFileBytes";

export function ExternalDisplay({ display, workspace, actions }: { display: ViewDisplaySnapshot; workspace: ViewWorkspace; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const file = display.external;
  const screen = outsideFromScreen(file);
  const held = useExternalGrant(file?.grant ?? "", !screen);
  const mine = Boolean(file && !screen && held);
  useShownGrant(mine && file ? file.grant : null);
  const wake = useExternalWake(file?.grant ?? "", display.load ?? 0, mine);
  if (file && screen) {
    if (file.kind !== "html") return <ScreenFile display={display} workspace={workspace} grant={file.grant} kind={file.kind} actions={actions} />;
    // An older app of the screen's own computer draws no page.
    if (!browserBridge()) return <AreaEmpty state="browser-host" text={t("documents.browserUpdateHere")} />;
    return <ExternalPage display={display} workspace={workspace} actions={actions} />;
  }
  if (!file || held === undefined) return <AreaEmpty state="external-opening" text={t("documents.view.openingNamed", { label: display.label })} />;
  if (held === null || (wake.status === "failed" && wake.reason === "gone")) return <AreaEmpty state="external-elsewhere" text={t("documents.external.elsewhere", { name: display.label })} />;
  if (wake.status === "waking") return <AreaEmpty state="external-opening" text={t("documents.view.openingNamed", { label: display.label })} />;
  if (wake.status === "failed") return <Unavailable display={display} state={`external-${wake.reason}`} text={wakeFailure(wake.reason, display.label, t)} actions={actions} />;
  if (file.kind === "html") return <ExternalPage display={display} workspace={workspace} actions={actions} />;
  return <GrantedFile display={display} grant={file.grant} kind={file.kind} actions={actions} />;
}

/** What a tab says when its asleep file could not be woken. */
function wakeFailure(reason: ExternalWakeFailure, label: string, t: ReturnType<typeof useInterfaceTranslation>["t"]): string {
  if (reason === "missing") return t("documents.external.missing");
  if (reason === "changed") return t("documents.external.changed");
  if (reason === "full") return t("documents.external.wakeFull");
  if (reason === "gone") return t("documents.external.elsewhere", { name: label });
  return t("documents.view.unavailable", { path: label });
}

/** A tab whose file cannot be shown: one line of why, and its Close. */
function Unavailable({ display, state = "view-unavailable", text, actions }: { display: ViewDisplaySnapshot; state?: string; text: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <AreaEmpty state={state} text={text}>
      <Button variant="secondary" data-keyboard-stays="true" onPointerDown={(event) => { event.preventDefault(); event.stopPropagation(); }} onClick={() => actions.closeView(display.id)} data-close-unavailable={display.id}>
        {t("documents.view.closeView")}
      </Button>
    </AreaEmpty>
  );
}

type FileKind = "text" | "image" | "pdf" | "video";

/** A file this window's host granted, read by its grant. */
function GrantedFile({ display, grant, kind, actions }: { display: ViewDisplaySnapshot; grant: string; kind: FileKind; actions: Actions }) {
  const read = useExternalBytes(grant, display.load ?? 0);
  return <ExternalFile display={display} grant={grant} kind={kind} read={read} actions={actions} />;
}

/** Another machine's file in its screen, read from that machine by its View. */
function ScreenFile({ display, workspace, grant, kind, actions }: { display: ViewDisplaySnapshot; workspace: ViewWorkspace; grant: string; kind: FileKind; actions: Actions }) {
  const read = useScreenOutsideBytes(workspace, display.id, display.load ?? 0);
  return <ExternalFile display={display} grant={grant} kind={kind} read={read} actions={actions} />;
}

function ExternalFile({ display, grant, kind, read, actions }: { display: ViewDisplaySnapshot; grant: string; kind: FileKind; read: ExternalBytes; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // The reason is in the host's log (B16); the tab says it cannot open.
  if (read.status === "failed") return <Unavailable display={display} text={t("documents.view.unavailable", { path: display.label })} actions={actions} />;
  if (read.status === "preview_only") return <ViewerNotice state="external-too-large" reason={t("documents.tooLarge")} />;
  const state = bytesState(read);
  // A name stands for the path the viewers name their file by: its type is in it, and nothing else is.
  if (kind === "image") return <ImageBody key={`${grant}:${display.load ?? 0}`} path={display.label} state={state} displayId={display.id} />;
  if (kind === "pdf") return <PdfBody key={`${grant}:${display.load ?? 0}`} path={display.label} state={state} displayId={display.id} />;
  if (kind === "video") return <VideoBody path={display.label} state={state} />;
  if (read.status !== "ready") return <AreaEmpty state="external-opening" text={t("documents.view.openingNamed", { label: display.label })} />;
  return <ExternalText key={`${grant}:${display.load ?? 0}`} grant={grant} name={display.label} bytes={read.bytes} />;
}

/** The language a file's name says, the way the core names a checkout document's (`hide-host` `language_for`). */
export function languageOfName(name: string): string | null {
  const lower = name.toLowerCase();
  const whole: Record<string, string> = { makefile: "makefile", gnumakefile: "makefile", dockerfile: "dockerfile", gemfile: "ruby", rakefile: "ruby", ".env": "ini", ".editorconfig": "ini" };
  if (whole[lower]) return whole[lower];
  const dot = lower.lastIndexOf(".");
  if (dot <= 0 || dot === lower.length - 1) return null;
  const extension = lower.slice(dot + 1);
  const named: Record<string, string> = {
    rs: "rust", js: "javascript", mjs: "javascript", cjs: "javascript", jsx: "javascript", ts: "typescript", tsx: "typescript",
    json: "json", jsonc: "json", jsonl: "json", md: "markdown", markdown: "markdown", mdown: "markdown",
    sh: "bash", bash: "bash", zsh: "bash", fish: "bash", toml: "ini", ini: "ini", cfg: "ini", py: "python", pyw: "python",
    htm: "html", scss: "css", sass: "css", less: "css",
  };
  return named[extension] ?? extension;
}

const language = new Compartment();

function bytesState(read: Exclude<ExternalBytes, { status: "preview_only" }>): FileBytesState {
  return read;
}

/**
 * An outside text file, read-only: line numbers, its language's colours and
 * Find, and a terminal link's line (`lineRequest.ts`), taken when it mounts:
 * a second click reads the file again and mounts a new view (B2, B10). It
 * holds no draft and saves nothing, since the file is not the checkout's (D-06).
 */
function ExternalText({ grant, name, bytes }: { grant: string; name: string; bytes: Uint8Array }) {
  const { t } = useInterfaceTranslation();
  const host = useRef<HTMLDivElement>(null);
  const scale = useShellStore((s) => s.rest?.ui_state?.editor_text_scale ?? 1);
  const text = useMemo(() => new TextDecoder().decode(bytes), [bytes]);
  useEffect(() => {
    if (!host.current) return undefined;
    const view = new EditorView({
      state: EditorState.create({
        doc: text,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          highlightSpecialChars(),
          drawSelection(),
          highlightActiveLine(),
          lineNumbers(),
          highlightActiveLineGutter(),
          search({ top: true }),
          keymap.of([...defaultKeymap, ...searchKeymap]),
          baseTheme(),
          editorPhrases(t),
          scaleTheme(scale),
          language.of([]),
        ],
      }),
      parent: host.current,
    });
    let live = true;
    const loader = languageLoader(languageOfName(name), name);
    if (loader) {
      void loader().then((pack) => {
        if (live) view.dispatch({ effects: language.reconfigure(pack) });
      }, () => undefined);
    }
    const asked = takeLine(externalLineKey(grant));
    if (asked) {
      const offset = lineOffset(view.state.doc, asked.line, asked.column);
      view.dispatch({ selection: { anchor: offset }, userEvent: "select", effects: EditorView.scrollIntoView(offset, { y: "center" }) });
    }
    return () => {
      live = false;
      view.destroy();
    };
    // One view per read: a second click remounts it by its key.
  }, [grant, name, text, scale, t]);
  return <div ref={host} className="min-h-0 min-w-0 flex-1 overflow-hidden [&_.cm-editor]:h-full" data-external-text={grant} />;
}
