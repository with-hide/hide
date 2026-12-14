// A bot overview makes a one-time code. Only this window receives its sentence.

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

export function ConnectDialog({ bot, machine, actions, onClose }: { bot: ConnectBot; machine: string; actions: Actions; onClose: () => void }) {
  const [made, setMade] = useState<MadeBot | null>(null);
  if (made) return <SentenceDialog made={made} botName={bot.face.name} machine={machine} actions={actions} onClose={onClose} />;
  return <MakeDialog bot={bot} onClose={onClose} onMade={setMade} />;
}

function MakeDialog({ bot, onClose, onMade }: { bot: ConnectBot; onClose: () => void; onMade: (made: MadeBot) => void }) {
  const { t } = useInterfaceTranslation();
  const [name, setName] = useState("");
  const [refusal, setRefusal] = useState<ReturnType<typeof createRefusal> | null>(null);
  const [busy, setBusy] = useState(false);
  const ready = BOT_NAME.test(name) && !busy;
  const mode: AccessMode = { kind: "bot", bot: bot.id };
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
      <DialogContent data-access-create-dialog="bot">
        <DialogHeader>
          <DialogTitle className="flex min-w-0 items-center gap-sm">
            <BotFace bot={bot.face} size="row" />
            <span className="min-w-0 break-words">{t("externalTools.dialog.bot.title", { bot: bot.face.name })}</span>
          </DialogTitle>
          <DialogDescription className="sr-only">{t("externalTools.dialog.bot.line")}</DialogDescription>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-md">
          <div className="flex flex-col items-center gap-xs text-center">
            <ConnectPicture bot={bot} />
            <p className="break-keep text-body text-foreground" data-access-create-line="bot">{t("externalTools.dialog.bot.line")}</p>
            <p className="break-keep text-body text-warning" data-access-create-warning="bot">{t("externalTools.dialog.bot.warning")}</p>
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
          <Button disabled={!ready} onClick={() => void make()} data-access-create-submit="bot">{t("externalTools.dialog.bot.submit")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ConnectPicture({ bot }: { bot: ConnectBot }) {
  const { t } = useInterfaceTranslation();
  const [ref, playing] = useOnScreen<HTMLDivElement>();
  const label = t("externalTools.dialog.bot.picture", { bot: bot.face.name });
  return (
    <div ref={ref} className="dw-ways dw-scenes w-full" data-playing={playing ? "true" : "false"}>
      <svg viewBox="0 0 280 92" role="img" aria-label={label} className="mx-auto w-full max-w-(--size-device-way-picture)" data-access-picture="bot">
        <text className="dw-phase dw-scene-a" x="144" y="12" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.bot.ask")}</text>
        <text className="dw-phase dw-scene-b" x="144" y="12" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.bot.answer")}</text>
        <rect className="dw-frame" x="10" y="22" width="92" height="40" rx="9" strokeWidth="1.3" />
        <text className="dw-name" x="56" y="45.5" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.bot.ai")}</text>
        <text className="dw-label" x="56" y="84" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.outside")}</text>
        <line className="dw-wire" x1="106" y1="40" x2="182" y2="40" strokeWidth="1.2" />
        <line className="dw-flow dw-scene-a" x1="106" y1="37" x2="182" y2="37" strokeWidth="2.4" />
        <line className="dw-flow dw-scene-b" x1="106" y1="43" x2="182" y2="43" strokeWidth="2.4" />
        <rect className="dw-frame" x="186" y="16" width="88" height="52" rx="9" strokeWidth="1.3" />
        <foreignObject x="196" y="32" width="20" height="20">
          <BotFace bot={bot.face} size="row" />
        </foreignObject>
        <text className="dw-name" x="221" y="45.5" fontSize={LABEL}>{pictureName(bot.face.name)}</text>
        <text className="dw-label" x="230" y="84" textAnchor="middle" fontSize={LABEL}>{t("externalTools.dialog.hide")}</text>
      </svg>
    </div>
  );
}

/** The made connection's sentence, ready to copy; shown once it is made or given a new code. */
export function SentenceDialog({ made, botName, machine, actions, onClose }: { made: MadeBot; botName: string; machine: string; actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const [copied, setCopied] = useState(false);
  const sentence = sentenceText(botName, machine, made.code, t);
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent data-access-sentence={made.id}>
        <DialogHeader>
          <DialogTitle>{t("externalTools.sentence.title.bot")}</DialogTitle>
          <DialogDescription>{t("externalTools.sentence.lead.bot", { machine, bot: botName })}</DialogDescription>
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
