import { useState } from "react";
import type { Actions } from "../actions";
import { AgentMark } from "../AgentMark";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../components/ui/select";
import { Switch } from "../components/ui/switch";
import { Disclosure, Group, Note, Row, Status } from "../components/settings-rows";
import {
  NO_USAGE_LIMIT,
  fallbackItems,
  firstEnabledAgent,
  itemKey,
  itemRef,
  modelsFailed,
  nobodySignedIn,
  orderItem,
  parseItemKey,
  profileListsOf,
  runsOnChoices,
  runsOnItem,
  usageLimitChoices,
  usageLimitOf,
  usageLimitToValue,
  valueToUsageLimit,
} from "../hideAi";
import { useInterfaceTranslation } from "../i18n/client";
import { useShellStore } from "../store";
import { HideAiFallback } from "./HideAiFallback";
import { HideAiModel } from "./HideAiModel";
import { ProviderState, useHideAiWords } from "./hideAiParts";
import { SignInCommand } from "./SignInCommand";
import { useAgentsDemand } from "./useAgentsDemand";
import { coreErrorText } from "../coreError";
import { useErrorSince } from "../errorSince";

/**
 * Hide AI: the agent Hide uses behind the scenes and the features that use it
 * (PRD settings-cleanup D-14 to D-18, D-24). Everything shown is the core's
 * `background_ai` answer: which agents may be chosen, their sign-in state and
 * models, the fallback list and who is answering now. The "Worktree names"
 * value keeps its owner, the issue settings; this tab reads and writes it.
 */
export function HideAiTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const { name, refusal, signIn, coreMachine } = useHideAiWords();
  const ai = useShellStore((s) => s.rest?.status?.background_ai);
  const devices = useShellStore((s) => s.rest?.navigator?.devices);
  const kitAgents = devices?.find((device) => device.kind !== "remote")?.kit?.agents;
  const issueSettings = useShellStore((s) => s.rest?.ui_state?.issue_settings);
  const [changedAt, setChangedAt] = useState<number | null>(null);
  const aiError = useErrorSince(changedAt, ["ai_settings."]);
  const [namesAt, setNamesAt] = useState<number | null>(null);
  const namesError = useErrorSince(namesAt, ["issue_settings."]);
  useAgentsDemand(actions, false);
  const changed = () => setChangedAt(Date.now());
  const enabled = ai?.enabled ?? true;
  const lists = profileListsOf(devices);
  const selected = runsOnItem(ai, lists);
  const answering = ai?.refusal?.using ? orderItem(ai, lists, ai.refusal.using, ai.refusal.using_profile ?? null) : null;
  const refused = ai?.refusal ? orderItem(ai, lists, ai.refusal.provider, ai.refusal.profile ?? null) : null;
  const choices = ai ? runsOnChoices(ai, lists) : [];
  // Runs on's model is the core's (an older daemon keeps it on the agent's row only).
  const model = ai?.model ?? selected?.model ?? "";
  const usageLimit = usageLimitOf(ai);
  // Every item Hide AI would ask is past the limit: the line names the limit, not one item (B5).
  const listed = [selected, ...(ai?.fallback ?? []).map((entry) => orderItem(ai, lists, entry.provider, entry.profile ?? null))];
  const everyAgentPast = listed.length > 1 && listed.every((provider) => provider?.past_limit === true);
  const signInAgent = firstEnabledAgent(kitAgents);
  // The folded rows in one line: who stands in first, and the limit.
  const next = ai && selected ? fallbackItems(ai, lists)[0] : undefined;
  const details = [
    next ? t("hideAi.detailsFallback", { agent: name(next.item) }) : null,
    usageLimit === null ? t("hideAi.usageLimitNone") : t("hideAi.detailsLimit", { limit: usageLimit }),
  ].filter(Boolean).join(" · ");
  const agentLines = [
    aiError ? (
      <Note key="error" tone="error" data-ai-error="true" data-core-error={aiError.kind}>
        {coreErrorText(aiError, t, "hideAi.notSaved")}
      </Note>
    ) : null,
    ai?.refusal && !ai.refusal.using && refused ? (
      <Note key="paused" tone="warn" data-ai-paused="true">
        {ai.refusal.reason === "past_limit" && everyAgentPast
          ? t("hideAi.pausedAllPast", { limit: ai.refusal.limit ?? "" })
          : `${refusal(refused, ai.refusal)} · ${t("hideAi.paused", { agent: name(refused) })}`}
      </Note>
    ) : null,
    ai && !selected && nobodySignedIn(ai) ? (
      <div key="signin" className="flex flex-col gap-xs">
        <Note tone="warn" data-ai-sign-in="true">
          {signInAgent ? signIn(signInAgent.label) : t("hideAi.turnOnAgent")}
        </Note>
        {/* The agent's own sign-in command, where Hide AI runs it, as the GitHub row shows `gh auth login`. */}
        {signInAgent ? <SignInCommand agent={signInAgent.id} machine={coreMachine} actions={actions} /> : null}
      </div>
    ) : null,
  ].filter(Boolean);
  return (
    <div data-hide-ai-tab="true" data-ai-enabled={String(enabled)}>
      <Group data-settings-group="hide-ai-use">
        <Row
          label={
            <span className="flex min-w-0 flex-col gap-xxs">
              <span>{t("hideAi.use")}</span>
              <span className="text-body text-muted-foreground">{t("hideAi.useDescription")}</span>
            </span>
          }
        >
          <Switch
            checked={enabled}
            disabled={!ai}
            onCheckedChange={(next) => {
              changed();
              actions.setHideAiEnabled(next);
            }}
            aria-label={t("hideAi.use")}
            data-ai-use={String(enabled)}
          />
        </Row>
        <Row
          label={
            <span className="flex min-w-0 flex-col gap-xxs">
              <span>{t("hideAi.memory")}</span>
              <span className="text-body text-muted-foreground">{t("hideAi.memoryDescription")}</span>
            </span>
          }
        >
          <Switch
            checked={ai?.memory ?? true}
            disabled={!ai || !enabled}
            onCheckedChange={(next) => {
              changed();
              actions.setMemoryForAll(next);
            }}
            aria-label={t("hideAi.memory")}
            data-ai-memory={String(ai?.memory ?? true)}
          />
        </Row>
      </Group>
      {!ai ? <Note tone="pending">{t("hideAi.reading")}</Note> : null}
      {/* Off dims the rest and takes it out of reach; the values stay stored and come back as they were (B33). */}
      <div inert={!ai || !enabled} className={!ai || !enabled ? "opacity-(--opacity-dimmed)" : undefined} data-hide-ai-body="true">
        <Group title={t("hideAi.runsOn")} note={t("hideAi.runsOnNote")} data-settings-group="hide-ai-runs-on">
          <Row label={t("hideAi.agent")} detail={agentLines.length > 0 ? <div className="flex flex-col gap-xs">{agentLines}</div> : null}>
            <Select
              value={selected ? itemKey(selected) : undefined}
              disabled={choices.length === 0}
              onValueChange={(value) => {
                changed();
                actions.chooseAi(parseItemKey(value));
              }}
            >
              {/* A profile's or a device's item carries more than the agent's name (B11): the trigger grows to show it whole. */}
              <SelectTrigger className="w-auto min-w-(--size-settings-control-w)" aria-label={t("hideAi.agentAria")} data-ai-provider="true">
                <SelectValue placeholder={t("hideAi.choose")} />
              </SelectTrigger>
              <SelectContent>
                {choices.map((item) => (
                  // A missing profile stays shown as the choice it was, and cannot be chosen again (B21).
                  <SelectItem key={itemKey(item)} value={itemKey(item)} disabled={item.missing} data-ai-item={itemKey(item)}>
                    <AgentMark kind={item.agent} profile={item.profileName} />
                    {name(item)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            {selected && !selected.missing ? <ProviderState provider={selected} /> : null}
          </Row>
          {selected ? (
            <Row label={t("hideAi.model")} detail={modelsFailed(selected) ? <Note data-ai-models-failed="true">{t("hideAi.modelsFailed")}</Note> : ai && !ai.model_picked && !selected.cli_default ? <Note data-ai-model-auto="true">{t("hideAi.modelAutoNote")}</Note> : null}>
              <HideAiModel
                item={selected}
                model={model}
                label={t("hideAi.modelAria")}
                picked={ai?.model_picked ?? true}
                onAuto={() => {
                  changed();
                  actions.chooseAiModelAuto(itemRef(selected));
                }}
                onChoose={(next) => {
                  changed();
                  actions.chooseAi(itemRef(selected), next);
                }}
                data-ai-model="true"
              />
              {selected.models_fixed ? <Status tone="muted" data-ai-models-fixed="true">{t("hideAi.modelFixed")}</Status> : null}
            </Row>
          ) : null}
          {answering && refused && ai?.refusal ? (
            <Row
              label={
                <Status tone="warn" data-ai-using={itemKey(answering)}>
                  {t("hideAi.using", { using: name(answering), reason: refusal(refused, ai.refusal) })}
                </Status>
              }
            />
          ) : null}
        </Group>
        {/* What is looked at now and then: who answers in the agent's place, how much of a week it may use, and what it writes. */}
        <Group data-settings-group="hide-ai-details">
          <Disclosure title={t("hideAi.details")} summary={details} data-hide-ai-details="true">
        {ai ? <HideAiFallback ai={ai} lists={lists} actions={actions} onChange={changed} /> : null}
          <Row
            label={
              <span className="flex min-w-0 flex-col gap-xxs">
                <span>{t("hideAi.usageLimit")}</span>
                <span className="text-body text-muted-foreground" data-ai-usage-limit-summary="true">
                  {usageLimit === null ? t("hideAi.usageLimitNoneSummary") : t("hideAi.usageLimitSummary", { limit: usageLimit })}
                </span>
              </span>
            }
            detail={<Note>{t("hideAi.usageLimitNote")}</Note>}
          >
            {/* The shown value is the core's: a pick stays as it was until the core accepts it, so a refused change never looks saved. */}
            <Select
              value={usageLimitToValue(usageLimit)}
              disabled={!ai}
              onValueChange={(value) => {
                changed();
                actions.setAiUsageLimit(valueToUsageLimit(value));
              }}
            >
              <SelectTrigger aria-label={t("hideAi.usageLimit")} data-ai-usage-limit={usageLimitToValue(usageLimit)}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {usageLimitChoices(usageLimit).map((value) => (
                  <SelectItem key={value} value={value}>
                    {value === NO_USAGE_LIMIT ? t("hideAi.usageLimitNone") : `${value}%`}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Row>
          <div className="divide-y divide-border" data-settings-group="hide-ai-features">
          <Row label={t("hideAi.agentSummaries")} detail={<Note>{t("hideAi.agentSummariesDescription")}</Note>}>
            <Switch
              checked={ai?.agent_summary ?? true}
              disabled={!ai}
              onCheckedChange={(checked) => {
                changed();
                actions.setAgentSummary(checked);
              }}
              aria-label={t("hideAi.agentSummaries")}
              data-ai-agent-summary={String(ai?.agent_summary ?? true)}
            />
          </Row>
          <Row
            label={t("hideAi.worktreeNames")}
            detail={
              namesError ? (
                <Note tone="error" data-issue-settings-error="true" data-core-error={namesError.kind}>
                  {coreErrorText(namesError, t, "coreError.settings.notSaved")}
                </Note>
              ) : (
                <Note>{t("hideAi.worktreeNamesDescription")}</Note>
              )
            }
          >
            <Switch
              checked={issueSettings?.ai_worktree_name ?? true}
              disabled={!issueSettings}
              onCheckedChange={(checked) => {
                setNamesAt(Date.now());
                actions.setIssueSettings({ ai_worktree_name: checked });
              }}
              aria-label={t("hideAi.worktreeNames")}
              data-issue-ai-worktree-name={String(issueSettings?.ai_worktree_name ?? true)}
            />
          </Row>
          </div>
          </Disclosure>
        </Group>
      </div>
    </div>
  );
}
