// 볼 것 all, in a Hide Bot thread's left content (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page
// rDxwRPDU0I, frame 4): every View the thread's sessions and its bot opened, as picture cards (`PreviewTile`), those not
// looked at first, then those looked at, as `shelfViews` splits them, each with who opened it and when where Hide knows
// it. A card pressed opens its View as its line in the list does. The core's row keeps 12, and when it left older ones
// out the page says so rather than call these all.

import type { DeskOutput } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/client";
import { relativeActivity } from "../../projects";
import { useMinuteClock } from "../elapsed";
import { shelfViews } from "./output-shelf";
import { PreviewTile, tileOf } from "./preview-tile";

/** Who opened a View and when, as Hide's record of it says (`desk_jobs.glance.files`); none where it says nothing. */
export type ViewOrigin = { who: string | null; at: number | null };

export function ThreadViews({ outputs, more, origin, onOpen }: { outputs: readonly DeskOutput[]; /** The core's row left older Views out (it keeps 12): said under the cards, never drawn as all. */ more: boolean; origin: (output: DeskOutput) => ViewOrigin | null; onOpen: (output: DeskOutput) => void }) {
  const { t } = useInterfaceTranslation();
  const { toLook, seen } = shelfViews(outputs);
  return (
    <section className="flex min-h-0 min-w-0 flex-1 flex-col gap-md overflow-y-auto px-lg py-md" aria-label={t("desk.opened.allTitle", { count: outputs.length })} data-thread-views={outputs.length}>
      <h2 className="text-subhead font-semibold text-foreground">{t("desk.opened.allTitle", { count: outputs.length })}</h2>
      {toLook.length > 0 ? <Cards title={t("desk.opened.allUnseen", { count: toLook.length })} group="to_look" outputs={toLook} origin={origin} onOpen={onOpen} /> : null}
      {seen.length > 0 ? <Cards title={t("desk.opened.allSeen")} group="seen" outputs={seen} origin={origin} onOpen={onOpen} /> : null}
      {more ? <p className="text-caption text-muted-foreground" data-thread-views-older="true">{t("desk.views.older")}</p> : null}
    </section>
  );
}

function Cards({ title, group, outputs, origin, onOpen }: { title: string; group: string; outputs: readonly DeskOutput[]; origin: (output: DeskOutput) => ViewOrigin | null; onOpen: (output: DeskOutput) => void }) {
  return (
    <div className="flex flex-col gap-xs" data-thread-views-group={group}>
      <p className="text-caption text-muted-foreground">{title}</p>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(var(--size-desk-output-thumb),1fr))] gap-sm">
        {outputs.map((output) => <Card key={output.id} output={output} origin={origin(output)} onOpen={() => onOpen(output)} />)}
      </div>
    </div>
  );
}

function Card({ output, origin, onOpen }: { output: DeskOutput; origin: ViewOrigin | null; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const now = useMinuteClock();
  const when = origin?.at ? relativeActivity(origin.at, now, t) : null;
  return (
    <span className="flex min-w-0 flex-col gap-xxs" data-thread-views-card={output.id}>
      <PreviewTile file={tileOf(output)} fill named={false} unseen={!output.seen} onOpen={onOpen} />
      <span className="flex min-w-0 items-baseline gap-xxs text-caption">
        <span className="min-w-0 truncate text-foreground" title={output.label}>{output.label}</span>
        {[origin?.who, when].filter(Boolean).map((part) => (
          <span key={part} className="shrink-0 truncate text-muted-foreground">· {part}</span>
        ))}
      </span>
    </span>
  );
}
