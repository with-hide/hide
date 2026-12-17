import { useMemo, useState } from "react";
import type { Actions } from "../actions";
import { Button } from "../components/ui/button";
import { Dialog, DialogBody, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { Input } from "../components/ui/input";
import { deskSendRefusal } from "../deskBox";
import { useInterfaceTranslation } from "../i18n/client";
import { composingKey } from "../keys";
import { addAgentPrompt } from "../addedAgents";

/** The request's words with each `…` span drawn as code, as the mockup shows the commands it names. */
function PromptText({ text }: { text: string }) {
  return (
    <>
      {text.split("`").map((part, index) => (index % 2 === 1 ? <code key={index} className="font-mono">{part}</code> : <span key={index}>{part}</span>))}
    </>
  );
}

/**
 * Settings › Agents' `＋ 에이전트 추가` (mission-164, frame ②): one 이름 field and the request Hide Bot is asked, the name
 * filled in, which an agent that knows nothing of Hide follows to a definition file and its test. 프롬프트 복사 puts the
 * same words on the clipboard for another agent; Hide 봇에게 맡기기 sends them as a new thread of the operator's Hide
 * bot (`askHideBotInThread`), and that thread opens. A refusal stays in the dialog, under its buttons.
 */
export function AddAgentDialog({ actions, onClose }: { actions: Actions; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const [name, setName] = useState("");
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const ready = name.trim() !== "";
  const prompt = addAgentPrompt(ready ? name : t("agents.add.name"), t);
  // One press's retry key: the same words asked again converge on the thread the first ask made.
  const intent = useMemo(() => (prompt ? crypto.randomUUID() : ""), [prompt]);
  const send = async () => {
    if (!ready || busy) return;
    setBusy(true);
    setRefusal(null);
    const code = await actions.askHideBotInThread(prompt, intent);
    setBusy(false);
    if (code === null) onClose();
    else setRefusal(deskSendRefusal(code, null, t));
  };
  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose(); }}>
      <DialogContent data-agents-add-dialog="true">
        <DialogHeader>
          <DialogTitle>{t("agents.add.title")}</DialogTitle>
          <DialogDescription className="break-keep">{t("agents.add.lead")}</DialogDescription>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-md">
          <label className="flex flex-col gap-xs">
            <span className="text-body text-muted-foreground">{t("agents.add.name")}</span>
            <Input
              value={name}
              maxLength={64}
              autoFocus
              spellCheck={false}
              autoComplete="off"
              onChange={(event) => { setName(event.target.value); setCopied(false); setRefusal(null); }}
              // An Enter that confirms a Korean, Japanese or Chinese syllable is the input method's, not a send.
              onKeyDown={(event) => { if (event.key === "Enter" && !composingKey(event)) void send(); }}
              data-agents-add-name="true"
            />
          </label>
          <div className="flex flex-col gap-xs">
            <span className="text-body text-muted-foreground" id="agents-add-ask">{t("agents.add.ask")}</span>
            <p aria-labelledby="agents-add-ask" className="break-keep rounded-md bg-secondary p-md text-body text-foreground" data-agents-add-prompt="true">
              <PromptText text={prompt} />
            </p>
            <span className="break-keep text-caption text-muted-foreground">{t("agents.add.hint")}</span>
          </div>
          {refusal ? <p role="alert" className="break-keep text-body text-destructive" data-agents-add-refusal="true">{refusal}</p> : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={!ready} onClick={() => void actions.copyText(prompt, "add agent prompt").then(setCopied)} data-agents-add-copy="true">
            {copied ? t("agents.add.copied") : t("agents.add.copy")}
          </Button>
          <Button disabled={!ready || busy} onClick={() => void send()} data-agents-add-send="true">
            {t("agents.add.send")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
