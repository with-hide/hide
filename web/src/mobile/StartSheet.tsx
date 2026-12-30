// The phone's start sheet (PRD home-device-rail D-24, B42-B46; the approved
// mockups of 2026-12-24): where on the first line, what to do as bare words
// with the files that go with them, and one line under them, the `+`, who
// starts it, 🎤 and the round send. The project and branch lists and who
// starts slide over the words inside the same sheet (`SheetPages`), so no
// sheet stands on a sheet. The kind, model and effort start from the choice
// the desktop and every phone share. The text and the files stay until a
// start succeeds, so a refusal or a lost connection never costs them.

import { useLayoutEffect, useRef, type RefObject } from "react";
import { VoiceWords } from "../components/desk/voice-parts";
import { Sheet, SheetContent, SheetDescription, SheetTitle } from "../components/ui/sheet";
import { Textarea } from "../components/ui/textarea";
import { useInterfaceTranslation } from "../i18n/translator";
import { AgentPage, AgentRow } from "./AgentChoice";
import { AttachButton, ComposerFiles, FileNoticeLines } from "./Attachments";
import { closeStartSheet, editStartSheet, submitStart } from "./connection";
import { DictateButton, DictationBar, DictationLine, usePhoneDictation } from "./Dictation";
import { ConnectionLine } from "./OfflineText";
import { pickInto } from "./pickFiles";
import { noticeText } from "./protocol";
import { SheetPages } from "./SheetPages";
import { selectionOf, startFailure, startProblem, type StartChoice } from "./start";
import { PlaceList, WhereWords, type PlaceListName } from "./StartWords";
import { outOfReach, usePhone } from "./store";
import { removeFile, retryFile, START_BOX, useBoxFiles } from "./uploads";

export function StartSheet() {
  const { t } = useInterfaceTranslation();
  const open = usePhone((s) => s.startSheet.open);
  const text = useRef<HTMLTextAreaElement>(null);
  return (
    <Sheet open={open} onOpenChange={(next) => !next && closeStartSheet()}>
      <SheetContent side="bottom" data-phone-start-sheet="true" onOpenAutoFocus={(event) => {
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
  const takesFiles = usePhone((s) => s.takesFiles);
  const { files, notices } = useBoxFiles(START_BOX);
  const dictation = usePhoneDictation("phone:start", () => usePhone.getState().startSheet.text, (text) => editStartSheet({ text }));
  const listening = dictation?.session ?? null;
  // The field grows with what is written up to its own bound, where the browser does not do it alone.
  useLayoutEffect(() => {
    const element = field.current;
    if (!element) return;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight}px`;
  }, [sheet.text, field, listening === null]);

  const selection = selectionOf(catalog, sheet.choice);
  const { target } = selection;
  const problem = startProblem(sheet.text, files.length);
  const tooLong = problem === "too_long";
  const failure = tooLong ? startFailure("too_long") : sheet.error;
  const pending = sheet.pending !== null;
  // A computer from before a start took files says nothing of them, and a place that takes none says so.
  const attaches = takesFiles && target?.files !== undefined;
  const filesGo = files.length === 0 || (target?.files === true && files.every((file) => file.state === "ready"));
  const ready = !away && !pending && problem === null && target !== null && filesGo;
  const choose = (choice: StartChoice) => editStartSheet({ choice });
  return (
    <SheetPages<PlaceListName | "agent">
      field={field}
      words={(turn) => (
        <>
          <ConnectionLine box />
          <WhereWords selection={selection} disabled={pending || listening !== null} onOpen={turn} />
          {listening ? (
            <VoiceWords session={listening} className="min-h-[calc(2*var(--size-touch-target))] max-h-(--size-start-text-max) overflow-y-auto py-xs text-headline" />
          ) : (
            <Textarea
              ref={field}
              bare
              rows={4}
              value={sheet.text}
              onFocus={dictation?.warm}
              onChange={(event) => {
                dictation?.typed();
                editStartSheet({ text: event.target.value });
              }}
              placeholder={t("shell.instructionPrompt")}
              aria-label={t("mobile.start.task")}
              autoCorrect="off"
              data-phone-start-text="true"
              aria-invalid={tooLong || undefined}
              className="max-h-(--size-start-text-max) w-full resize-none overflow-y-auto px-none py-xs text-headline"
            />
          )}
          <ComposerFiles files={files} onRemove={removeFile} onRetry={retryFile} />
          <FileNoticeLines notices={notices} />
          {attaches && target?.files === false ? (
            <p role="status" className="break-keep text-body text-muted-foreground" data-phone-start-no-files="true">{t("mobile.start.noFiles", { device: target.device_label ?? "" })}</p>
          ) : null}
          {failure ? (
            <p role="alert" className="text-body text-destructive" data-phone-start-error="true">
              {noticeText(t, failure)}
            </p>
          ) : null}
          {listening ? <DictationBar dictation={dictation!} /> : (
            <AgentRow
              selection={selection}
              pending={pending}
              ready={ready}
              lead={attaches ? <AttachButton disabled={away || pending || target?.files !== true} onPick={() => pickInto(START_BOX)} /> : undefined}
              trail={dictation ? <DictateButton dictation={dictation} sending={pending} /> : undefined}
              onOpen={() => turn("agent")}
              onSend={() => submitStart()}
              send={t("mobile.start.submit")}
              name="start"
            />
          )}
          <DictationLine dictation={dictation} />
        </>
      )}
      page={(page, back) => page === "agent" ? (
        <AgentPage selection={selection} choice={sheet.choice} onChange={choose} onBack={back} name="start" />
      ) : (
        <PlaceList
          list={page}
          catalog={catalog}
          selection={selection}
          onPick={(id) => {
            choose({ ...sheet.choice, target: id });
            back();
          }}
          onBack={back}
        />
      )}
    />
  );
}
