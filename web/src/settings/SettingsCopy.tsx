// Settings of another computer this window shows: the header's one button
// that copies this window's computer's settings there, once (mission-121,
// docs/ui-behavior/settings.md, Copying settings from the window's computer).
// The core asks, compares and writes; this draws its copy
// (`status.settings_copy[<the window's computer's key>]`) as a preview, then
// as what came of it and what is left to do on the server.

import { useState } from "react";
import type { Actions } from "../actions";
import { agentProductName } from "../agentAdapters";
import { hostLook } from "../codeHost";
import { Status, Note } from "../components/settings-rows";
import { Button } from "../components/ui/button";
import { Checkbox } from "../components/ui/checkbox";
import { Dialog, DialogBody, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "../components/ui/dialog";
import { useInterfaceTranslation } from "../i18n/client";
import {
  chosenItems,
  copyGroups,
  copyingPeer,
  copyOutcome,
  failedWords,
  firstChoice,
  followUpLines,
  itemLabel,
  nameList,
  rowFollowUp,
  sameNote,
  rowWords,
  type CopiedSettings,
  type SettingsCopy as Copy,
  type SettingsCopyItem,
  type SettingsCopyRow,
} from "../settingsCopy";
import { useShellStore } from "../store";
import type { FollowUpTarget } from "../ui";
import { FixCommand } from "./FixCommand";
import { SignInCommand } from "./SignInCommand";
import { useAgentsDemand } from "./useAgentsDemand";

/**
 * `<computer>에서 설정 복사` at the right of the Settings header, on a screen of
 * another computer whose Hide copies: none on a computer's own window and none
 * when either side runs a build without the copy. `server` is the computer
 * this screen is, as the window names it.
 */
export function SettingsCopyButton({ actions, server, onOpenFollowUp }: { actions: Actions; server: string; onOpenFollowUp: (target: FollowUpTarget) => void }) {
  const { t } = useInterfaceTranslation();
  const peer = useShellStore((s) => copyingPeer(s.rest?.navigator?.peers, s.viewerKey));
  const copy = useShellStore((s) => (s.viewerKey ? (s.rest?.status?.settings_copy?.[s.viewerKey] ?? null) : null));
  // The dialog is a preview until the operator copies, then the result: a retry keeps the result in front.
  const [open, setOpen] = useState<"preview" | "result" | null>(null);
  if (!peer) return null;
  const ask = () => {
    actions.askSettingsCopy();
    setOpen("preview");
  };
  return (
    <>
      <Button variant="secondary" size="sm" onClick={ask} data-settings-copy-open={peer.key}>
        {t("settingsCopy.button", { machine: peer.name })}
      </Button>
      {open ? (
        <Dialog open onOpenChange={(next) => !next && setOpen(null)}>
          <DialogContent data-settings-copy={open} data-settings-copy-state={copy?.state ?? "asking"}>
            {open === "result" && copy?.from ? (
              <CopyResult copy={copy} server={server} actions={actions} onClose={() => setOpen(null)} onOpenFollowUp={(target) => { setOpen(null); onOpenFollowUp(target); }} />
            ) : (
              <CopyPreview
                copy={copy}
                from={peer.name}
                server={server}
                onAsk={ask}
                onCancel={() => setOpen(null)}
                onCopy={(items) => {
                  actions.applySettingsCopy(items);
                  setOpen("result");
                }}
              />
            )}
          </DialogContent>
        </Dialog>
      ) : null}
    </>
  );
}

/**
 * Before the copy: each item the window's computer has, those already the same
 * dimmed and left out, those finished on the server with their follow-up in its
 * color, and one line of what is never copied. While the settings are asked
 * for, or could not be read, the dialog says only that.
 */
function CopyPreview({ copy, from, server, onAsk, onCancel, onCopy }: { copy: Copy | null; from: string; server: string; onAsk: () => void; onCancel: () => void; onCopy: (items: SettingsCopyItem[]) => void }) {
  const { t } = useInterfaceTranslation();
  const offered = copy?.state === "offered" && copy.from ? copy : null;
  const [chosen, setChosen] = useState<Set<SettingsCopyItem> | null>(null);
  // The first offer chooses every item not already the same; the operator's choice is kept after that.
  const picked = chosen ?? new Set(offered ? firstChoice(offered.rows) : []);
  const items = offered ? chosenItems(offered.rows, picked) : [];
  const same = offered ? offered.rows.filter((row) => row.same).map((row) => itemLabel(row.item, t)) : [];
  const toggle = (item: SettingsCopyItem, on: boolean) => {
    const next = new Set(picked);
    if (on) next.add(item);
    else next.delete(item);
    setChosen(next);
  };
  return (
    <>
      <DialogHeader>
        <DialogTitle>{t("settingsCopy.title", { from, to: server })}</DialogTitle>
        <DialogDescription>{t("settingsCopy.description", { machine: server })}</DialogDescription>
      </DialogHeader>
      <DialogBody>
        {copy?.state === "failed" ? (
          <Note tone="error" data-settings-copy-failed="true">{t("settingsCopy.askFailed", { machine: from })}</Note>
        ) : !offered ? (
          <Status tone="pending" data-settings-copy-asking="true">{t("settingsCopy.asking", { machine: from })}</Status>
        ) : (
          <PreviewGroups rows={offered.rows} from={offered.from!} server={server} picked={picked} onToggle={toggle} />
        )}
      </DialogBody>
      <DialogFooter>
        {same.length > 0 ? (
          <span className="min-w-0 flex-1 text-caption text-muted-foreground" data-settings-copy-same-note="true">
            {sameNote(same, t)}
          </span>
        ) : null}
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
        {copy?.state === "failed" ? (
          <Button onClick={onAsk} data-settings-copy-ask-again="true">
            {t("common.retry")}
          </Button>
        ) : (
          <Button disabled={items.length === 0} onClick={() => onCopy(items)} data-settings-copy-apply={items.length}>
            {t("settingsCopy.apply", { count: items.length })}
          </Button>
        )}
      </DialogFooter>
    </>
  );
}

function PreviewGroups({ rows, from, server, picked, onToggle }: { rows: SettingsCopyRow[]; from: CopiedSettings; server: string; picked: ReadonlySet<SettingsCopyItem>; onToggle: (item: SettingsCopyItem, on: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  const { asIs, finish } = copyGroups(rows);
  // One grid for both groups, so their names line up in one column.
  const group = (title: string, rows: SettingsCopyRow[], key: string) =>
    rows.length === 0 ? null : (
      <div className="col-span-3 grid grid-cols-subgrid gap-y-sm" data-settings-copy-group={key}>
        <h3 className="col-span-3 text-caption font-medium text-muted-foreground">{title}</h3>
        {rows.map((row) => (
          <PreviewRow key={row.item} row={row} from={from} server={server} checked={!row.same && picked.has(row.item)} onToggle={onToggle} />
        ))}
      </div>
    );
  return (
    <div className="grid grid-cols-[auto_auto_minmax(0,1fr)] items-baseline gap-x-md gap-y-lg">
      {group(t("settingsCopy.group.asIs"), asIs, "as_is")}
      {group(t("settingsCopy.group.finish", { machine: server }), finish, "finish")}
      <section className="col-span-3 flex flex-col gap-xs" data-settings-copy-group="not_copied">
        <h3 className="text-caption font-medium text-muted-foreground">{t("settingsCopy.group.notCopied")}</h3>
        <p className="text-body text-subtle-foreground">{t("settingsCopy.notCopied")}</p>
        <p className="text-caption text-muted-foreground">{t("settingsCopy.notCopiedWhy")}</p>
      </section>
    </div>
  );
}

/** One item: its box, its name and what lands on the server; an item already the same is dimmed, says so and cannot be chosen. */
function PreviewRow({ row, from, server, checked, onToggle }: { row: SettingsCopyRow; from: CopiedSettings; server: string; checked: boolean; onToggle: (item: SettingsCopyItem, on: boolean) => void }) {
  const { t } = useInterfaceTranslation();
  const id = `settings-copy-${row.item}`;
  const followUp = rowFollowUp(row, from, server, t);
  return (
    <div className={`col-span-3 grid grid-cols-subgrid items-baseline ${row.same ? "opacity-(--opacity-dimmed)" : ""}`} data-settings-copy-row={row.item} data-settings-copy-same={String(row.same)}>
      <Checkbox id={id} className="translate-y-xxs self-start" checked={checked} disabled={row.same} onCheckedChange={(next) => onToggle(row.item, next === true)} />
      <label htmlFor={id} className="text-body text-foreground">
        {itemLabel(row.item, t)}
      </label>
      <span className="flex min-w-0 flex-col gap-xxs">
        <span className="break-words break-keep text-body text-subtle-foreground">
          {rowWords(row.item, from, t)}
          {row.same ? <span className="text-muted-foreground">{` · ${t("settingsCopy.same")}`}</span> : null}
        </span>
        {followUp ? <span className="break-keep text-caption text-warning" data-settings-copy-follow-up={row.item}>{followUp}</span> : null}
      </span>
    </div>
  );
}

/**
 * After the copy: one line for what was copied, each failed item with Retry
 * and why it failed, and what is left to do on the server, each with what to
 * run there or the profile or MCP server to open.
 */
function SignInDemand({ actions }: { actions: Actions }) {
  useAgentsDemand(actions, false);
  return null;
}

function CopyResult({ copy, server, actions, onClose, onOpenFollowUp }: { copy: Copy; server: string; actions: Actions; onClose: () => void; onOpenFollowUp: (target: FollowUpTarget) => void }) {
  const { t } = useInterfaceTranslation();
  const { copied, failed } = copyOutcome(copy.rows);
  const applying = copy.state === "applying";
  // The first copy says it is under way in its title; a retry keeps the result and adds one pending line.
  const first = applying && copied.length === 0 && failed.length === 0;
  const lines = followUpLines(copy.follow_ups);
  return (
    <>
      <DialogHeader>
        <DialogTitle>{first ? t("settingsCopy.applying", { machine: server }) : t("settingsCopy.done", { machine: server })}</DialogTitle>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-lg">
        <div className="flex flex-col gap-sm">
          {applying && !first ? <Status tone="pending" data-settings-copy-applying="true">{t("settingsCopy.applyingLine")}</Status> : null}
          {copied.length > 0 ? (
            <div className="flex flex-col gap-xxs" data-settings-copy-copied={copied.length}>
              <Status tone="ok">{t("settingsCopy.copied", { count: copied.length })}</Status>
              <span className="pl-lg text-caption text-muted-foreground">{nameList(copied.map((item) => itemLabel(item, t)), t)}</span>
            </div>
          ) : null}
          {failed.map((item) => (
            <div key={item} className="flex items-center gap-sm" data-settings-copy-failed-item={item}>
              <span className="flex min-w-0 flex-1 flex-col gap-xxs">
                <Status tone="error">{itemLabel(item, t)}</Status>
                <span className="flex flex-col break-keep pl-lg text-caption text-muted-foreground" data-settings-copy-failed-why={item}>
                  {failedWords(copy.rows.find((row) => row.item === item)!, copy.from, server, t).map((line) => (
                    <span key={line}>{line}</span>
                  ))}
                </span>
              </span>
              <Button variant="secondary" size="sm" disabled={applying} onClick={() => actions.applySettingsCopy([item])} data-settings-copy-retry={item}>
                {t("common.retry")}
              </Button>
            </div>
          ))}
        </div>
        {/* An agent's sign-in is read by the provider probe, which runs only while something on the page reads it: the line goes by itself once the agent signs in there. */}
        {lines.some((line) => line.kind === "agent_sign_in") ? <SignInDemand actions={actions} /> : null}
        {lines.length > 0 ? (
          <section className="flex flex-col gap-sm" data-settings-copy-group="follow_ups">
            <h3 className="text-caption font-medium text-muted-foreground">{t("settingsCopy.group.todo", { machine: server })}</h3>
            {lines.map((line) => {
              if (line.kind === "agent_sign_in") {
                const agent = agentProductName(line.agent);
                return (
                  <div key={`sign-in-${line.agent}`} className="flex flex-col gap-xxs" data-settings-copy-todo="agent_sign_in" data-agent={line.agent}>
                    <Status tone="warn">{t("settingsCopy.todo.signIn", { agent })}</Status>
                    <span className="pl-lg">
                      <SignInCommand agent={line.agent} machine={server} actions={actions} />
                    </span>
                  </div>
                );
              }
              if (line.kind === "code_host_sign_in") {
                return (
                  <div key={`host-${line.host}`} className="flex flex-col gap-xxs" data-settings-copy-todo="code_host_sign_in" data-host={line.host}>
                    <Status tone="warn">{t("settingsCopy.todo.signIn", { agent: hostLook(line.host).name })}</Status>
                    <span className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs pl-lg">
                      <span className="text-body text-muted-foreground">{t("settings.fixOn", { machine: server })}</span>
                      <FixCommand command={line.command} what={`${line.host} sign-in command`} actions={actions} />
                    </span>
                  </div>
                );
              }
              if (line.kind === "mcp") {
                return (
                  <div key={`mcp-${line.server}`} className="flex items-center gap-sm" data-settings-copy-todo="mcp_key" data-mcp={line.server}>
                    <span className="flex min-w-0 flex-1 flex-col gap-xxs">
                      <Status tone="warn">{t("settingsCopy.todo.mcpKeys", { server: line.server })}</Status>
                      <code className="break-all pl-lg font-mono text-caption text-muted-foreground">{line.keys.join(", ")}</code>
                    </span>
                    <Button variant="secondary" size="sm" onClick={() => onOpenFollowUp({ kind: "mcp", server: line.server })} data-settings-copy-open-mcp={line.server}>
                      {t("settingsCopy.todo.openMcp")}
                    </Button>
                  </div>
                );
              }
              return (
                <div key={`profile-${line.agent}-${line.profile}`} className="flex items-center gap-sm" data-settings-copy-todo="profile_variable" data-profile={line.profile}>
                  <span className="flex min-w-0 flex-1 flex-col gap-xxs">
                    <Status tone="warn">{t("settingsCopy.todo.profileKeys", { profile: line.profile })}</Status>
                    <code className="break-all pl-lg font-mono text-caption text-muted-foreground">{line.variables.join(", ")}</code>
                  </span>
                  <Button variant="secondary" size="sm" onClick={() => onOpenFollowUp({ kind: "profile", agent: line.agent, name: line.profile })} data-settings-copy-open-profile={line.profile}>
                    {t("settingsCopy.todo.openProfile")}
                  </Button>
                </div>
              );
            })}
          </section>
        ) : null}
      </DialogBody>
      <DialogFooter>
        <Button variant="secondary" onClick={onClose} data-settings-copy-close="true">
          {t("common.close")}
        </Button>
      </DialogFooter>
    </>
  );
}
