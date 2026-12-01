// The window after an update and the update history (PRD whats-new), drawn
// from the releases file built into the app (`web/src/releases.json`), so a
// draft the release skill adds there is previewed exactly as the app
// will draw it (B27). `version` picks the version (the newest when absent);
// `state` picks what is drawn:
//   dialog       the window for that version
//   dialog-more  the same with its changes and fixes open
//   dialog-skip  the window after skipping from `from` (the third newest when absent)
//   history      the history at that version, the version in use
//   history-empty  the history of a version the file has nothing up to
//   scene        one scene (`drawing`) at the window's stage size, at the
//                moment `at` (ms into its loop), else its still moment
// `feed=draft` adds the draft version (`whatsNewDraft.ts`) to the file's, so
// a release's window is reviewed before its entry is written.
import { useLayoutEffect } from "react";
import { WhatsNewDialogBody, UpdateHistoryBody, historyRows } from "../components/whats-new";
import { Dialog, DialogContent } from "../components/ui/dialog";
import { TooltipProvider } from "../components/ui/tooltip";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { SCENES, type SceneName } from "../components/whats-new-scenes";
import { historyVersions, parseReleaseFeed, whatsNewOffer } from "../releases";
import releases from "../releases.json";
import { DRAFT_ENTRY } from "./whatsNewDraft";

export function WhatsNewScene({ params }: { params: URLSearchParams }) {
  const language = requireInterfaceLanguage(params.get("lang") ?? "ko");
  useFollowInterfaceLanguage(language);
  const theme = params.get("theme") === "light" ? "light" : "dark";
  useLayoutEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
  }, [theme]);
  const file = releases as { versions: unknown[] };
  const { feed, dropped } = parseReleaseFeed(params.get("feed") === "draft" ? { ...file, versions: [DRAFT_ENTRY, ...file.versions] } : file);
  // A draft the app would not read is said here, not shown as an older version.
  if (dropped.length > 0) throw new Error(`whats-new gallery: dropped ${JSON.stringify(dropped)}`);
  const newest = feed.versions.find((row) => row.highlights.length > 0)?.version ?? feed.versions[0]?.version ?? "0.0.0";
  const version = params.get("version") ?? newest;
  const state = params.get("state") ?? "dialog";
  const noop = () => undefined;
  let body = null;
  if (state === "scene") {
    const name = (params.get("drawing") ?? "conversation") as SceneName;
    const scene = SCENES[name];
    const at = params.has("at") ? Number(params.get("at")) : scene.stillAt;
    body = (
      <div className="w-(--size-onboarding-dialog-w) p-lg">
        <div className="overflow-hidden rounded-md border border-border" data-whats-new-stage={name} data-scene-at={at}>
          <scene.Draw at={at} />
        </div>
      </div>
    );
  } else if (state.startsWith("dialog")) {
    const from = params.get("from") ?? feed.versions[feed.versions.findIndex((row) => row.version === version) + 2]?.version ?? null;
    const result = whatsNewOffer(feed, version, { shown: state === "dialog-skip" ? from : (feed.versions[feed.versions.findIndex((row) => row.version === version) + 1]?.version ?? null), seen: null, opened: [] });
    body = result.kind === "show" ? (
      <Dialog open>
        <WhatsNewDialogBody offer={result.offer} language={language} auto={false} open={state === "dialog-more"} onTry={noop} onSettings={noop} onLink={noop} onHistory={noop} onClose={noop} />
      </Dialog>
    ) : (
      <p className="p-lg text-body text-muted-foreground" data-whats-new-scene-empty>{`${version}: ${result.kind}`}</p>
    );
  } else {
    const app = version;
    const record = { shown: app, seen: feed.versions[feed.versions.findIndex((row) => row.version === app) + 1]?.version ?? null, opened: [] };
    const rows = state === "history-empty" ? [] : historyRows(historyVersions(feed, app), record);
    body = (
      <Dialog open>
        <DialogContent className="h-(--size-settings-sheet-h) w-(--size-settings-sheet-w) p-0" showCloseButton>
          <UpdateHistoryBody
            rows={rows}
            appVersion={app}
            chosen={app}
            language={language}
            onChoose={noop}
            onTry={noop}
            onSettings={noop}
            onLink={noop}
          />
        </DialogContent>
      </Dialog>
    );
  }
  return (
    <TooltipProvider>
      <div className="h-full bg-background" data-gallery-scene="whats-new">{body}</div>
    </TooltipProvider>
  );
}
