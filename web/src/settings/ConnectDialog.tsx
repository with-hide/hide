// The two make dialogs of an outside connection (PRD external-connections B2,
// B3, B4, B24, D-43, final3.html ②): a bot connection, made from a bot's
// overview, and a full connection, made in Settings › 외부 연결. Both are one
// short shape: a picture of two scenes taking turns, drawn as the device
// cards draw (`deviceWays.css`), one line, one warning line and the name.
// Made, the dialog gives way to the sentence its AI runs, with the one-time
// code only this window gets (`accessCall.ts`). The core answers a make with
// the connection or why it made none (B4), which the dialog says under the
// name, making nothing.

import { useState } from "react";
import { callAccess, type MadeBot } from "../accessCall";
import type { Actions } from "../actions";
import { BotFace, type DeskBotFaceOf } from "../components/bot-mark";
import { Button } from "../components/ui/button";
import { Dialog, DialogBody, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Input } from "../components/ui/input";
import { BOT_NAME, createRefusal, sentenceText } from "../externalTools";
import { useInterfaceTranslation } from "../i18n/client";
import { useOnScreen } from "../lib/useOnScreen";
import type { AccessMode } from "../snapshot";
import { LABEL, pictureName } from "./DeviceWays";
import "./deviceWays.css";

/** The bot a bot connection is made for: its id, and its face and name as drawn. */
export type ConnectBot = { id: string; face: DeskBotFaceOf };

/**
 * Making a connection: `bot` makes a bot connection to that bot, none a full
 * connection. Once made it shows the sentence (`SentenceDialog`) until closed.
 */
export function ConnectDialog({ bot, machine, actions, onClose }: { bot: ConnectBot | null; machine: string; actions: Actions; onClose: () => void }) {
  const [made, setMade] = useState<MadeBot | null>(null);
  if (made) return <SentenceDialog made={made} botName={bot?.face.name ?? null} machine={machine} actions={actions} onClose={onClose} />;
  return <MakeDialog bot={bot} onClose={onClose} onMade={setMade} />;
}

function MakeDialog({ bot, onClose, onMade }: { bot: ConnectBot | null; onClose: () => void; onMade: (made: MadeBot) => void }) {
  const { t } = useInterfaceTranslation();
  const [name, setName] = useState("");
  const [refusal, setRefusal] = useState<ReturnType<typeof createRefusal> | null>(null);
  const [busy, setBusy] = useState(false);
  const ready = BOT_NAME.test(name) && !busy;
  const mode: AccessMode = bot ? { kind: "bot", bot: bot.id } : { kind: "full" };
  const kind = mode.kind;
  const make = async () => {
    if (!ready) return;
    setBusy(true);
    const answer = await callAccess({ call: "invite", name, mode });
    setBusy(false);
    if (answer.ok) onMade(answer.value);
    else setRefusal(createRefusal(answer.code));
  };
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent data-access-create-dialog={kind}>
        <DialogHeader>
          <DialogTitle className="flex min-w-0 items-center gap-sm">
            {bot ? <BotFace bot={bot.face} size="row" /> : null}
            <span className="min-w-0 break-words">{bot ? t("externalTools.dialog.bot.title", { bot: bot.face.name }) : t("externalTools.dialog.full.title")}</span>
          </DialogTitle>
          <DialogDescription className="sr-only">{t(`externalTools.dialog.${kind}.line`)}</DialogDescription>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-md">
          <div className="flex flex-col items-center gap-xs text-center">
            <ConnectPicture bot={bot} />
            <p className="break-keep text-body text-foreground" data-access-create-line={kind}>{t(`externalTools.dialog.${kind}.line`)}</p>
            <p className="break-keep text-body text-warning" data-access-create-warning={kind}>{t(`externalTools.dialog.${kind}.warning`)}</p>
          </div>
          <label className="flex flex-col gap-xs">
            <span className="text-body font-medium text-foreground">{t("externalTools.create.name")}</span>
            <Input
              value={name}
              maxLength={64}
              autoFocus
              spellCheck={false}
              autoCapitalize="off"
              autoComplete="off"
              aria-describedby="access-create-hint"
              onChange={(event) => { setName(event.target.value); setRefusal(null); }}
              onKeyDown={(event) => { if (event.key === "Enter") void make(); }}
              data-access-create-name="true"
            />
            <span id="access-create-hint" className="text-caption text-muted-foreground">{t("externalTools.create.nameHint")}</span>
            {refusal ? <span role="alert" className="text-body text-destructive" data-access-create-refusal="true">{t(refusal)}</span> : null}
          </label>
        </DialogBody>
        <DialogFooter>
          <Button variant="text" onClick={onClose}>{t("externalTools.create.cancel")}</Button>
          <Button disabled={!ready} onClick={() => void make()} data-access-create-submit={kind}>{t(`externalTools.dialog.${kind}.submit`)}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * The dialog's picture: Hide's outside on the left, Hide on the right, and
 * two scenes on the wire between. A bot connection: the work goes out to
 * the bot (`일을 맡겨요`), then the answer comes back (`답이 와요`). A full
 * connection: the command goes in (`명령해요`), then Hide's agents, missions
 * and panes light (`바로 실행돼요`). One image for a reader, named by what
 * both scenes say; a reduced-motion setting keeps the first scene.
 */
export function ConnectPicture({ bot }: { bot: ConnectBot | null }) {
  const { t } = useInterfaceTranslation();
  const [ref, playing] = useOnScreen<HTMLDivElement>();
  const label = bot ? t("externalTools.dialog.bot.picture", { bot: bot.face.name }) : t("externalTools.dialog.full.picture");
  return (
    <div ref={ref} className="dw-ways dw-scenes w-full" data-playing={playing ? "true" : "false"}>
      <svg viewBox="0 0 280 92" role="img" aria-label={label} className="mx-auto w-full max-w-(--size-device-way-picture)" data-access-picture={bot ? "bot" : "full"}>
        <text className="dw-phase dw-scene-a" x="144" y="12" textAnchor="middle" fontSize={LABEL}>{t(bot ? "externalTools.dialog.bot.ask" : "externalTools.dialog.full.command")}</text>
        <text className="dw-phase dw-scene-b" x="144" y="12" textAnchor="middle" fontSize={LABEL}>{t(bot ? "externalTools.dialog.bot.answer" : "externalTools.dialog.full.run")}</text>
        <rect className="dw-frame" x="10" y="22" width="92" height="40" rx="9" strokeWidth="1.3" />
        <text className="dw-name" x="56" y="45.5" textAnchor="middle" fontSize={LABEL}>{t(bot ? "externalTools.dialog.bot.ai" : "externalTools.dialog.full.program")}</text>
        <text className="dw-label" x="56" y="84" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.outside")}</text>
        <line className="dw-wire" x1="106" y1="40" x2="182" y2="40" strokeWidth="1.2" />
        {bot ? (
          <>
            <line className="dw-flow dw-scene-a" x1="106" y1="37" x2="182" y2="37" strokeWidth="2.4" />
            <line className="dw-flow dw-scene-b" x1="106" y1="43" x2="182" y2="43" strokeWidth="2.4" />
          </>
        ) : <line className="dw-flow dw-scene-a" x1="106" y1="40" x2="182" y2="40" strokeWidth="2.4" />}
        <rect className="dw-frame" x="186" y="16" width="88" height="52" rx="9" strokeWidth="1.3" />
        {bot ? (
          <>
            <foreignObject x="196" y="32" width="20" height="20">
              <BotFace bot={bot.face} size="row" />
            </foreignObject>
            <text className="dw-name" x="221" y="45.5" fontSize={LABEL}>{pictureName(bot.face.name)}</text>
            <text className="dw-label" x="230" y="84" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.hide")}</text>
          </>
        ) : (
          <>
            {(["agents", "missions", "panes"] as const).map((part, index) => (
              <g key={part}>
                <rect className="dw-pill" x="200" y={21 + index * 15} width="60" height="12" rx="6" strokeWidth="1" />
                <rect className="dw-pill-lit dw-scene-b" x="200" y={21 + index * 15} width="60" height="12" rx="6" />
                <text className="dw-pill-text" x="230" y={30 + index * 15} textAnchor="middle" fontSize={8.5}>{t(`externalTools.dialog.full.${part}`)}</text>
                <text className="dw-pill-lit-text dw-scene-b" x="230" y={30 + index * 15} textAnchor="middle" fontSize={8.5}>{t(`externalTools.dialog.full.${part}`)}</text>
              </g>
            ))}
            <text className="dw-label" x="230" y="84" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.full.side")}</text>
          </>
        )}
      </svg>
    </div>
  );
}

/** The made connection's sentence, ready to copy; shown once it is made or given a new code. */
export function SentenceDialog({ made, botName, machine, actions, onClose }: { made: MadeBot; botName: string | null; machine: string; actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const [copied, setCopied] = useState(false);
  const kind = made.mode.kind;
  const sentence = sentenceText(made.mode, botName, machine, made.code, t);
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent data-access-sentence={made.id}>
        <DialogHeader>
          <DialogTitle>{t(`externalTools.sentence.title.${kind}`)}</DialogTitle>
          <DialogDescription>{kind === "bot" ? t("externalTools.sentence.lead.bot", { machine, bot: botName ?? "" }) : t("externalTools.sentence.lead.full", { machine })}</DialogDescription>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-sm">
          <p className="select-text break-words rounded-md border border-border bg-card px-md py-sm text-body text-foreground" data-access-sentence-text="true">{sentence}</p>
          <span className="text-caption text-muted-foreground">{t("externalTools.sentence.note")}</span>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={() => void actions.copyText(sentence, "bot sentence").then(setCopied)} data-access-sentence-copy="true">
            {copied ? t("externalTools.sentence.copied") : t("externalTools.sentence.copy")}
          </Button>
          <Button onClick={onClose} data-access-sentence-close="true">{t("externalTools.sentence.close")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
