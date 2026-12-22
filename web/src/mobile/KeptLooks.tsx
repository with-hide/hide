// What this phone kept of a computer that is out of reach as the app opens (mission-177): only the computer says which Views an agent has,
// so with nothing from it on this page the kept ones stand on the list screen, and one opens in the viewer every View opens in.

import { useEffect, useState } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { openKept, readKeptRows } from "./connection";
import type { KeptRow } from "./keptStore";
import { LookItem, LookScreen } from "./Looks";
import { outOfReach, usePhone } from "./store";

/** The kept Views, newest first, while the computer is out of reach and sent no list since this page opened; nothing otherwise. */
export function KeptLooks() {
  const { t } = useInterfaceTranslation();
  const alone = usePhone((s) => outOfReach(s) && (s.groups === null || s.fromKept.includes("agents")));
  const room = usePhone((s) => s.room);
  const [kept, setKept] = useState<KeptRow[]>([]);
  useEffect(() => {
    if (!alone) {
      setKept([]);
      return undefined;
    }
    let live = true;
    void readKeptRows().then((rows) => { if (live) setKept(rows); });
    return () => { live = false; };
  }, [alone, room]);
  if (kept.length === 0) return null;
  return (
    <section className="px-xl pt-lg" data-phone-kept-looks={kept.length}>
      <h2 className="pb-xs text-subhead text-muted-foreground">{t("mobile.look.keptHere")}</h2>
      <ul className="divide-y divide-border border-b border-border">
        {kept.map((one) => (
          // Two agents may each have opened the View, and each keeps its own copy.
          <li key={`${JSON.stringify(one.scope)}|${one.row.id}`}>
            {/* What was kept was looked at, whatever its row said as it was opened. */}
            <LookItem row={{ ...one.row, unseen: false, at: one.at }} onPress={() => openKept(one)} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** A kept View over the list screen, back to it. */
export function KeptLookViewer() {
  const { t } = useInterfaceTranslation();
  const open = usePhone((s) => s.keptOpen);
  if (!open) return null;
  return (
    <main className="fixed inset-0 z-50 flex flex-col bg-background" data-phone-kept-look={open.look.row.id}>
      <LookScreen look={open.look} rows={[]} back={{ label: t("mobile.list"), tag: "kept" }} />
    </main>
  );
}
