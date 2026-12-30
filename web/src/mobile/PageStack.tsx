// The phone's screens over one another: opening one slides it in over the one it was opened from, going back takes it off, and in the
// apps a finger from the left edge does it by hand (docs/ui-behavior/phone-app/shared-parts.md, Moving between screens). `stack.ts` says
// which screens there are, from the store; `slide.ts` moves two of them.

import { Activity, memo, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { backShown, closeLayers, followAppBack, layerOpen } from "./appBack";
import { appHost } from "./appHost";
import { followEdge, type Dragged } from "./edge";
import { Screens } from "./Screens";
import { glide, motionMs, place, run, standsOut, unplace, type Pair } from "./slide";
import { followStack, WAITING, type StackedPage } from "./stack";
import { DrawnFrom, livePhone, placesBack, usePhone } from "./store";

type Role = "top" | "under" | "leaving";

/** What stands over the page on view without being a screen of the stack: a View, a sent file. Its own back closes it, moving nothing. */
const viewerOpen = ({ detail, threadLooks, keptOpen, sentLook }: ReturnType<typeof usePhone.getState>): boolean => !!detail?.look || !!threadLooks || !!keptOpen || !!sentLook;

/** Whether the page on view has anything to go back from. */
const goesBack = (): boolean => {
  const state = usePhone.getState();
  return state.screen === "app" && (placesBack(state).length > 1 || viewerOpen(state));
};

/**
 * A covered screen is drawn once more, from what it held as it was covered, and hidden: React keeps its state and its place, and ends
 * its effects as if it had been closed, so it asks the computer for nothing, holds no timer and takes no keyboard until it is on view.
 */
const Page = memo(function Page({ page, role }: { page: StackedPage; role: Role }) {
  return (
    <div className="absolute inset-0 shadow-overlay" style={{ zIndex: LAYER[role] }} inert={role !== "top"} aria-hidden={role !== "top" || undefined} data-phone-page={role} data-phone-page-key={page.key}>
      <Activity mode={role === "top" ? "visible" : "hidden"}>
        <DrawnFrom.Provider value={page.from ?? livePhone}>
          <div className="h-full overflow-y-auto overscroll-y-contain bg-background" data-phone-scroller="">{page.key === WAITING ? <main className="min-h-full" /> : <Screens />}</div>
        </DrawnFrom.Provider>
      </Activity>
    </div>
  );
});

/** The screen under, the one on view and the one leaving stand over one another in this order; the dim stands under the front one of the two that move. */
const LAYER: Record<Role, number> = { under: 0, top: 2, leaving: 4 };

export function PageStack() {
  const [model] = useState(() => followStack());
  const stack = useSyncExternalStore(model.subscribe, model.read);
  const box = useRef<HTMLDivElement>(null);
  const dim = useRef<HTMLDivElement>(null);
  /**
   * The two screens that move, or are held by a finger, now, and what stops them where they are. `leaves`: a finger let the front one go,
   * which is on its way off, or `there`, before the store went back; `then` ends it once both are done.
   */
  type Moving = { pair: Pair; hide: () => void; stop: () => void; leaves?: { there: boolean; then: (() => void) | null } };
  const moving = useRef<Moving | null>(null);
  const { top, under, leaving, motion } = stack;

  useEffect(() => model.commit());

  /** The nearest screen of `role`, which is the first the page draws of it. */
  const drawn = (role: Role) => box.current?.querySelector<HTMLElement>(`:scope > [data-phone-page="${role}"]`) ?? null;

  const dimUnder = (front: HTMLElement) => { dim.current!.style.zIndex = String(Number(front.style.zIndex) - 1); };

  /** Readies `front` to pass over `back`, `out` of its place; the one of them that React hides is shown as it stood. */
  const pairUp = (front: HTMLElement, back: HTMLElement, hidden: HTMLElement, out: number): Moving => {
    dimUnder(front);
    const hide = show(hidden);
    const pair: Pair = { front, back, dim: dim.current! };
    place(pair, out);
    return (moving.current = { pair, hide, stop: (): void => undefined });
  };

  /** Ends what moves: the two stand where the page lays them out, and the covered one is hidden again. */
  const rest = () => {
    const now = moving.current;
    if (!now) return;
    moving.current = null;
    now.stop();
    unplace(now.pair);
    now.hide();
  };

  // What was open over the screen before, such as the sheet whose press opened this one, does not wait there for its return. A layer
  // of the new screen's own is not open yet.
  const over = useRef(top.id);
  useLayoutEffect(() => {
    if (over.current === top.id) return;
    over.current = top.id;
    closeLayers();
  }, [top.id]);

  useLayoutEffect(() => {
    if (!motion) return;
    const on = drawn("top")!;
    if (motion.kind === "tabs") {
      fade(on);
      model.settle(motion.id);
      return;
    }
    const front = motion.kind === "push" ? on : drawn("leaving")!;
    const back = motion.kind === "push" ? drawn("under")! : on;
    const now = moving.current;
    if (motion.kind === "pop" && now?.leaves && now.pair.front === front) {
      // Let go by a finger, it is on its way already and goes on, shown as it stood now that React hid it.
      dimUnder(front);
      const [hideBack, hideFront] = [now.hide, show(front)];
      now.hide = () => { hideBack(); hideFront(); };
      now.leaves.then = () => { rest(); model.settle(motion.id); };
      if (now.leaves.there) now.leaves.then();
      return;
    }
    // Turned halfway, it goes on from where it stands.
    const from = (moving.current?.pair.front === front ? standsOut(front) : null) ?? (motion.kind === "push" ? 1 : 0);
    rest();
    const moves = pairUp(front, back, motion.kind === "push" ? back : front, from);
    moves.stop = run(moves.pair, from, motion.kind === "push" ? 0 : 1, () => { rest(); model.settle(motion.id); });
  }, [motion?.id]);

  // Whatever else changed the screens while two of them moved: a page put in place of another, another computer.
  useLayoutEffect(() => {
    if (!motion && moving.current && moving.current.pair.front !== drawn("top")) rest();
  }, [top.id, motion]);

  useEffect(() => {
    if (!appHost()) return;
    const take = (): Dragged | null => {
      const now = model.read();
      if (layerOpen() || viewerOpen(usePhone.getState()) || now.under.length === 0 || !backShown() || (moving.current?.leaves && !now.motion)) return null;
      const out = now.motion?.kind === "push" ? standsOut(drawn("top")!) ?? 0 : 0;
      rest();
      if (now.motion) model.settle(now.motion.id);
      const front = drawn("top")!;
      const back = drawn("under")!;
      const held = pairUp(front, back, back, out);
      const width = front.offsetWidth || 1;
      let at = out;
      const settle = () => { if (moving.current === held) held.stop = run(held.pair, at, 0, () => { if (moving.current === held) rest(); }); };
      return {
        move(by) { at = Math.min(1, out + by / width); if (moving.current === held) place(held.pair, at); },
        stands: () => moving.current === held,
        end(goes) {
          if (!goes) return settle();
          // It goes off at once and the store goes back a frame later: the page takes longer than a frame to draw the screen under it
          // anew, which holds up nothing that moves already.
          const leaves: NonNullable<Moving["leaves"]> = { there: false, then: null };
          held.leaves = leaves;
          held.stop = run(held.pair, at, 1, () => { place(held.pair, 1); leaves.there = true; leaves.then?.(); });
          requestAnimationFrame(() => setTimeout(() => {
            const went = () => model.read().top.id !== now.top.id;
            // Something else went back, or on, in that frame.
            if (moving.current !== held || went() || (goes() && went())) return;
            // A page that stayed after all comes back to its place.
            held.stop();
            at = standsOut(front) ?? at;
            held.leaves = undefined;
            settle();
          }));
        },
      };
    };
    return followEdge(take);
  }, [model]);

  // The stack that goes in the middle of a motion leaves none of it to come.
  useEffect(() => () => {
    moving.current?.stop();
    moving.current = null;
  }, []);

  useEffect(() => (appHost() ? followAppBack(goesBack, (changed) => usePhone.subscribe(changed)) : undefined), []);

  const page = (one: StackedPage, role: Role) => <Page key={one.id} page={one} role={role} />;
  return (
    // While a screen comes in, a second press lands on neither it nor the one under it.
    <div ref={box} className="relative min-h-0 flex-1 overflow-hidden" style={motion?.kind === "push" ? { pointerEvents: "none" } : undefined} data-phone-moving={motion?.kind}>
      {/* One list, so a screen that is covered, or on view again, stays the same one. */}
      {[...(leaving ? [page(leaving, "leaving")] : []), page(top, "top"), ...under.map((one) => page(one, "under"))]}
      <div ref={dim} aria-hidden="true" className="pointer-events-none absolute inset-0 bg-scrim opacity-0" />
    </div>
  );
}

/** Shows what React hid of a covered screen while another passes over it, until the returned call hides it again. */
function show(page: HTMLElement): () => void {
  const inside = page.firstElementChild as HTMLElement;
  const drawn = () => { if (inside.style.display !== "block") inside.style.setProperty("display", "block", "important"); };
  drawn();
  // React hides it once more as it finishes drawing the covered screen from what it held, a moment after it was covered.
  const again = new MutationObserver(drawn);
  again.observe(inside, { attributeFilter: ["style"] });
  return () => {
    again.disconnect();
    // One that is on view by now is React's to show.
    if (page.dataset.phonePage === "top") inside.style.removeProperty("display");
    else inside.style.setProperty("display", "none", "important");
  };
}

/** Another list of the bar comes in as a short fade; the bar itself, the same on each, stands still. */
function fade(page: HTMLElement): void {
  const duration = motionMs("--motion-tab-fade");
  if (duration === 0) return;
  const parts = [...(page.querySelector("main")?.children ?? [])].filter((part) => !part.matches("[data-phone-tabs]"));
  for (const part of parts) part.animate([{ opacity: 0 }, { opacity: 1 }], { duration, easing: glide() });
}
