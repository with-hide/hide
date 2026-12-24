// The phone's start sheet (PRD home-device-rail D-24, B42-B46; the approved
// mockup of 2026-12-24): where on the first line, what to do as bare words,
// and under them who starts it with the round send. The agent, its model and
// its effort open menus in place; the project and branch lists, which have a
// search, slide over the words inside the same sheet, so no sheet stands on a
// sheet. The kind, model and effort start from the choice the desktop and
// every phone share. The text stays until a start succeeds, so a refusal or a
// lost connection never costs it.

import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { Sheet, SheetContent, SheetDescription, SheetTitle } from "../components/ui/sheet";
import { Textarea } from "../components/ui/textarea";
import { useInterfaceTranslation } from "../i18n/translator";
import { AgentRow } from "./AgentChoice";
import { closeStartSheet, editStartSheet, submitStart } from "./connection";
import { ConnectionLine } from "./OfflineText";
import { noticeText } from "./protocol";
import { selectionOf, startFailure, startProblem } from "./start";
import { PlaceList, WhereWords, type PlaceListName } from "./StartWords";
import { outOfReach, usePhone } from "./store";

export function StartSheet() {
  const { t } = useInterfaceTranslation();
  const open = usePhone((s) => s.startSheet.open);
  const text = useRef<HTMLTextAreaElement>(null);
  return (
    <Sheet open={open} onOpenChange={(next) => !next && closeStartSheet()}>
      <SheetContent side="bottom" className="phone-safe-bottom max-h-full gap-md overflow-y-auto rounded-t-xl px-lg pt-lg pb-lg" data-phone-start-sheet="true" onOpenAutoFocus={(event) => {
        // The words' field takes the keyboard, over the first control of the line above it.
        event.preventDefault();
        text.current?.focus();
      }}>
        <SheetTitle className="sr-only">{t("mobile.start.title")}</SheetTitle>
        <SheetDescription className="sr-only">{t("mobile.start.description")}</SheetDescription>
        <StartForm field={text} />
      </SheetContent>
    </Sheet>
  );
}

function StartForm({ field }: { field: RefObject<HTMLTextAreaElement | null> }) {
  const { t } = useInterfaceTranslation();
  const sheet = usePhone((s) => s.startSheet);
  const catalog = usePhone((s) => s.startCatalog);
  const away = usePhone(outOfReach);
  const [list, setList] = useState<PlaceListName | null>(null);
  // The list keeps being drawn while the sheet slides back from it, and each turn to one starts its search over.
  const [shown, setShown] = useState<{ list: PlaceListName; turn: number } | null>(null);
  const words = useRef<HTMLDivElement>(null);
  const places = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);
  // The sheet is as tall as the side it shows, and moves between the two heights as it slides.
  useLayoutEffect(() => {
    const side = (list ? places : words).current!;
    const fit = () => { box.current!.style.height = `${side.offsetHeight}px`; };
    fit();
    const watch = new ResizeObserver(fit);
    watch.observe(side);
    return () => watch.disconnect();
  }, [list]);
  // Turned back, the words can take the keyboard again, inside the press that turned them.
  const turned = shown !== null;
  useLayoutEffect(() => {
    if (turned && list === null) field.current?.focus({ preventScroll: true });
  }, [turned, list, field]);
  // The field grows with what is written up to its own bound, where the browser does not do it alone.
  useLayoutEffect(() => {
    const element = field.current;
    if (!element) return;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight}px`;
  }, [sheet.text, field]);

  const selection = selectionOf(catalog, sheet.choice);
  const problem = startProblem(sheet.text);
  const tooLong = problem === "too_long";
  const failure = tooLong ? startFailure("too_long") : sheet.error;
  const pending = sheet.pending !== null;
  const ready = !away && !pending && problem === null && selection.target !== null;
  const turn = (next: PlaceListName | null) => {
    if (next) setShown((was) => ({ list: next, turn: (was?.turn ?? 0) + 1 }));
    setList(next);
  };
  return (
    <div ref={box} className="phone-slide" data-phone-start-side={list ? "list" : "words"}>
      <div ref={words} inert={list !== null} className="phone-slide-words flex flex-col gap-xs">
        <ConnectionLine box />
        <WhereWords selection={selection} disabled={pending} onOpen={turn} />
        <Textarea
          ref={field}
          bare
          rows={4}
          value={sheet.text}
          onChange={(event) => editStartSheet({ text: event.target.value })}
          placeholder={t("shell.instructionPrompt")}
          aria-label={t("mobile.start.task")}
          autoCorrect="off"
          data-phone-start-text="true"
          aria-invalid={tooLong || undefined}
          className="max-h-(--size-start-text-max) w-full resize-none overflow-y-auto px-none py-xs text-headline"
        />
        {failure ? (
          <p role="alert" className="text-body text-destructive" data-phone-start-error="true">
            {noticeText(t, failure)}
          </p>
        ) : null}
        <AgentRow selection={selection} choice={sheet.choice} pending={pending} ready={ready} onChange={(choice) => editStartSheet({ choice })} onSend={() => submitStart()} send={t("mobile.start.submit")} name="start" />
      </div>
      <div ref={places} inert={list === null} className="phone-slide-list">
        {shown ? (
          <PlaceList
            key={shown.turn}
            list={shown.list}
            catalog={catalog}
            selection={selection}
            onPick={(target) => {
              editStartSheet({ choice: { ...sheet.choice, target } });
              turn(null);
            }}
            onBack={() => turn(null)}
          />
        ) : null}
      </div>
    </div>
  );
}
