// Settings › Agents' profiles (PRD agent-profiles B1-B8, B26-B28, B30): each
// agent's profiles unfolded under its row, added and edited in a dialog,
// deleted after the core said what the delete meets. The list is the core's
// (`kit.profiles`); this keeps only which dialog is open, its draft and the
// one request it waits on.

import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Actions } from "../actions";
import { hostWays } from "../addProject";
import {
  addChange,
  agentProfilesView,
  answerRefusal,
  editChange,
  listedProfiles,
  ownAgentUsage,
  profileAnswer,
  profileDraft,
  profileRequestId,
  profilesMachine,
  sameDraft,
  signInStart,
  type ProfileChange,
  type Worded,
} from "../agentProfiles";
import { AccountSignInDialog, AddProfileButton, InlineProfiles, hasAccounts, ProfileDeleteDialog, ProfileFormDialog, ProfilesMachineNote, profileName, type ProfileDraft, type ProfileUse, type ProfileView, type SignInStep } from "../components/agent-profiles";
import { Note } from "../components/settings-rows";
import { agentAdapter, agentSignIn } from "../agentAdapters";
import { signedOutOnCore } from "../hideAi";
import { coreMachineAway, isCoreMachine } from "../screenMachine";
import { SignInCommand } from "./SignInCommand";
import { hostBridge } from "../host";
import { useInterfaceTranslation } from "../i18n/client";
import type { AgentProfileAnswer, Device, KitAgent } from "../snapshot";
import { PROVIDER_KINDS } from "../agentPicker";
import { startRequestId } from "../startAnswer";
import { startTargets } from "../startTargets";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";

type Open =
  | { kind: "add"; agent: string; draft: ProfileDraft }
  // `saved` is the machine's values once read (null before: nothing is saved
  // then, since an edit replaces every variable); `closing` holds a close
  // the operator asked for until the last draft is saved.
  | { kind: "edit"; agent: string; id: string; draft: ProfileDraft; saved: ProfileDraft | null; closing: boolean }
  // A new account's own sign-in: the core's slot of this request says where
  // it stands, `name` is what the operator typed over the email it offers,
  // and `skipped` keeps it out of `자동 계정 전환`.
  // `request` is the browser's sign-in; none while the way to add is still to be picked, and for an agent that
  // signs in on its own screen, which is named (`opens`) and opened once it is added.
  | { kind: "sign_in"; agent: string; request: string | null; opens?: boolean; name: string | null; skipped: boolean; shares: boolean }
  // `found` is what the core's last check, or a refused delete, says the
  // delete meets: kept while the delete itself is on its way.
  | { kind: "delete"; agent: string; id: string; found: Found | null };

type Found = { inUse: NonNullable<AgentProfileAnswer["in_use"]>; uses: ProfileUse[] };

/** What the core's check says uses the profile: the projects that start with it, then the mission candidates that name it (PRD agent-profiles-phase2 B22). */
function profileUses(answer: AgentProfileAnswer): ProfileUse[] {
  return [
    ...(answer.projects ?? []).map((name): ProfileUse => ({ kind: "project", name })),
    ...(answer.candidates ? [{ kind: "candidates", count: answer.candidates } as const] : []),
    ...(answer.hide_ai ? [{ kind: "hide_ai" } as const] : []),
  ];
}

type Sent = { id: string; change: ProfileChange; draft?: ProfileDraft };

/**
 * One machine's profiles for the Agents tab: `add(agent)` in the row of an
 * agent with one account, `inline(agent)` under each
 * installed agent's row, `overlay` once for the dialogs and the line a
 * refused change leaves when no dialog is open.
 */
export function useMachineProfiles(device: Device, live: boolean, actions: Actions, name: string): { add: (agent: KitAgent) => ReactNode; inline: (agent: KitAgent) => ReactNode; note: ReactNode; overlay: ReactNode } {
  const { t } = useInterfaceTranslation();
  const listed = listedProfiles(device);
  const machine = profilesMachine(device, live);
  // The folder chooser is this computer's, so only its own machine offers it (B30).
  const native = useShellStore((s) => hostWays(device.id, s.rest?.navigator?.devices, hostBridge() !== null).native);
  // Limits are read on this machine alone, for its own profiles (B23).
  const ownUsage = useShellStore((s) => (s.usage?.nodes[0]?.node === device.id ? s.usage : null));
  // The sign-in command runs on the core's machine, named when the operator sits at another computer.
  const signInMachine = useShellStore((s) => coreMachineAway(s.rest?.navigator?.devices, t));
  // An agent's own account is read as signed out only by Hide AI's probe, on the core's machine.
  const ai = useShellStore((s) => (isCoreMachine(s.rest?.navigator?.devices, device.id) ? s.rest?.status?.background_ai : undefined));
  const signedOut = (agent: string) => signedOutOnCore(ai, agent);
  const [open, setOpen] = useState<Open | null>(null);
  const [sent, setSent] = useState<Sent | null>(null);
  const answer = useShellStore((s) => profileAnswer(s.rest, sent?.id ?? null));
  const waiting = sent !== null && (answer === null || answer.state === "pending");

  const send = (change: ProfileChange, draft?: ProfileDraft) => {
    const id = profileRequestId();
    setSent({ id, change, draft });
    actions.changeAgentProfile(device.id, id, change);
  };

  // What the answer to the one request changes on screen. `open`, `view`
  // and `send` are this render's; the answer is what moves.
  useEffect(() => {
    if (!sent || !answer || answer.state === "pending" || !open) return;
    const { change } = sent;
    const done = answer.state === "done";
    if (open.kind === "edit") {
      let next = open;
      if (change.op === "values" && change.id === open.id && open.saved === null) {
        // Only a read gives the variables; what was typed meanwhile stays.
        if (done) {
          const values = answer.values ?? [];
          const saved = profileDraft(view(open.agent)?.profiles.find((row) => row.id === open.id) ?? null, values);
          next = { ...open, saved, draft: { ...open.draft, env: saved.env } };
        } else next = { ...open, closing: false };
      } else if (change.op === "edit" && change.id === open.id && sent.draft) {
        next = done ? { ...open, saved: sent.draft } : { ...open, closing: false };
      }
      // The last draft goes once the one before it is answered; a refused
      // one waits for the operator's next change.
      const dirty = next.saved !== null && !sameDraft(next.saved, next.draft) && next.draft.name.trim() !== "";
      if (done && dirty) {
        setOpen(next);
        send(editChange(next.id, next.draft), next.draft);
      } else if (done && next.closing && next.saved !== null) setOpen(null);
      else if (next !== open) setOpen(next);
      return;
    }
    if (change.op === "add" && done && (open.kind === "add" || open.kind === "sign_in")) {
      if (open.kind === "sign_in" && open.skipped && answer.added) actions.skipAutoSwitch(open.agent, answer.added, true);
      setOpen(null);
      if (open.kind === "sign_in" && open.opens && answer.added) signIn(open.agent, answer.added);
    }
    if (open.kind !== "delete") return;
    if (change.op === "remove_check" && done) setOpen({ ...open, found: { inUse: answer.in_use ?? [], uses: profileUses(answer) } });
    // An agent that started with it since the check refuses the delete: the
    // dialog lists it then, as the check would have.
    else if (change.op === "remove") setOpen(answer.code === "profile_in_use" ? { ...open, found: { inUse: answer.in_use ?? [], uses: [] } } : null);
  }, [sent?.id, answer?.state]);

  // The agent opens its page where it runs, so an operator who sits elsewhere opens it themselves.
  const here = useShellStore((s) => isCoreMachine(s.rest?.navigator?.devices, device.id)) && signInMachine === null;
  const away = here ? undefined : name;
  const request = open?.kind === "sign_in" ? open.request : null;
  const slot = useShellStore((s) => (request && s.rest?.status?.account_sign_in?.request_id === request ? s.rest.status.account_sign_in : null));
  // Once seen, a slot that is gone is one another window or a new start of Hide took.
  const [seen, setSeen] = useState<string | null>(null);
  useEffect(() => { if (slot) setSeen(slot.request_id); }, [slot]);
  // Leaving Settings ends a sign-in as its own `취소` does.
  const leaving = useRef<() => void>(() => {});
  useEffect(() => { leaving.current = () => { if (request) actions.endAccountSignIn(request); }; }, [request, actions]);
  useEffect(() => () => leaving.current(), []);
  const startSignIn = (agent: string) => {
    if (!waiting) setSent(null);
    const id = profileRequestId();
    setOpen({ kind: "sign_in", agent, request: id, name: null, skipped: false, shares: true });
    actions.startAccountSignIn(device.id, id, agent, signInMachine !== null);
  };
  const chooseWay = (agent: string) => {
    if (!waiting) setSent(null);
    setOpen({ kind: "sign_in", agent, request: null, name: null, skipped: false, shares: true });
  };
  const signInStep = (agent: string): SignInStep => {
    const own = agentAdapter(agent)?.new_account ?? null;
    if (open?.kind === "sign_in" && open.opens) return { step: "open", types: own?.types ?? null };
    if (request === null) return { step: "choose", opens: own !== null };
    if (!slot) return seen === request && !waiting ? { step: "failed", code: null } : { step: "waiting", address: null, elsewhere: { way: "type_code", code: null, checking: false, refused: null } };
    const who = slot.who ?? null;
    switch (slot.state) {
      case "waiting":
      case "checking": return {
        step: "waiting",
        address: slot.address ?? null,
        elsewhere: slot.elsewhere && { way: slot.elsewhere, code: slot.page_code ?? null, checking: slot.state === "checking", refused: slot.code ?? null },
      };
      case "signed_in": return { step: "named", who };
      case "same_account": {
        const same = view(agent)?.profiles.find((row) => row.id === slot.profile);
        return { step: "same", who, profile: same ? profileName(same, t) : t("agentProfiles.builtIn") };
      }
      case "failed": return { step: "failed", code: slot.code === "machine_unknown" ? "machine_unavailable" : (slot.code ?? null) };
    }
  };

  function view(agent: string) {
    const kit = device.kit?.agents.find((row) => row.id === agent);
    const shown = agentProfilesView(listed, agent, kit?.label ?? agent, ownUsage ? ownAgentUsage(ownUsage, agent) : null);
    if (!shown || !signedOut(agent)) return shown;
    return { ...shown, profiles: shown.profiles.map((row) => (row.builtIn ? { ...row, login: "signed_out" as const } : row)) };
  }

  const refusal = answerRefusal(answer);
  const word = ({ key, params }: Worded) => t(key as "agentProfiles.error.other", params);
  const errorText = refusal.line ? word(refusal.line) : null;
  const fieldRefusals = refusal.refusals.map((row) => ({ field: row.field, text: word(row), ...(row.envKey ? { envKey: row.envKey } : {}) }));
  const close = () => setOpen(null);
  /**
   * Closing an edit saves its last draft first (B26): the dialog stays,
   * saving, until the machine took it, and a refusal keeps it open with the
   * values and the reason. Values never read are not saved.
   */
  const requestClose = () => {
    if (open?.kind !== "edit") return close();
    // A nameless draft cannot be saved, as on leaving a field.
    const dirty = open.saved !== null && !sameDraft(open.saved, open.draft) && open.draft.name.trim() !== "";
    if (!dirty && !waiting) return close();
    setOpen({ ...open, closing: true });
    if (dirty && !waiting) send(editChange(open.id, open.draft), open.draft);
  };
  const openEdit = (agent: string, profile: ProfileView) => {
    if (profile.builtIn) {
      setOpen({ kind: "edit", agent, id: profile.id, draft: profileDraft(profile, []), saved: profileDraft(profile, []), closing: false });
      return;
    }
    setOpen({ kind: "edit", agent, id: profile.id, draft: profileDraft(profile), saved: null, closing: false });
    send({ op: "values", id: profile.id });
  };
  // A settings copy's follow-up asked for this profile (its keys are empty here): its edit opens once this machine lists it.
  const asked = useUiStore((s) => s.followUpRequested);
  const requested = asked?.kind === "profile" ? asked : null;
  const requestedProfile = requested && machine === "live" ? (view(requested.agent)?.profiles.find((row) => !row.builtIn && row.name === requested.name) ?? null) : null;
  useEffect(() => {
    if (!requested || !requestedProfile) return;
    useUiStore.getState().requestFollowUp(null);
    openEdit(requested.agent, requestedProfile);
  }, [requested, requestedProfile?.id]);
  const commit = (id: string, saved: ProfileDraft | null, draft: ProfileDraft) => {
    // Nothing is saved before the variables' values are read (an edit
    // replaces them all), and one on its way sends the latest draft when
    // it is answered.
    if (saved === null || waiting || sameDraft(saved, draft) || !draft.name.trim()) return;
    send(editChange(id, draft), draft);
  };
  const chooseFolder = async () => {
    const folder = await actions.pickFolder();
    if (folder) setOpen((now) => (now?.kind === "add" ? { ...now, draft: { ...now.draft, account: folder } } : now));
  };

  /**
   * Signing in happens in the agent the profile starts (B10): a new tab with it,
   * as the start panel would start it over Settings; the agent shows its own
   * sign-in. A device with no checkout opens the start panel instead, on that agent and profile.
   */
  const signIn = (agent: string, id: string) => {
    const ui = useUiStore.getState();
    const start = signInStart(startTargets(useShellStore.getState().rest, ui.screen, t, true), device.id, agent);
    const kind = PROVIDER_KINDS.find((each) => each === agentAdapter(agent)?.agent_cli);
    if (!start) return actions.openStartPanel(undefined, kind ? { agent: { kind, profile: id, deviceId: device.id } } : undefined);
    ui.closeOverlay("settings");
    actions.startAgent({ target: { checkoutPath: start.checkoutPath }, deviceId: device.id, provider: start.provider, launch: null, profile: id, requestId: startRequestId() });
  };

  const settings = useShellStore((s) => s.rest?.ui_state?.auto_switch);
  const autoSwitch = (agent: string) => (agentAdapter(agent)?.can_carry
    ? { on: settings?.agents.includes(agent) ?? false, skipped: (id: string) => settings?.skipped.includes(`${agent}/${id}`) ?? false }
    : undefined);

  /** Whether Hide makes the agent's account itself, by a sign-in in the browser or on the agent's own screen; the others are the form's alone. */
  const twoWays = (agent: string) => agentAdapter(agent)?.can_sign_in === true || (agentAdapter(agent)?.new_account ?? null) !== null;

  const canShare = (agent: string) => agentAdapter(agent)?.can_share === true;

  const openAdd = (agent: string) => {
    if (!waiting) setSent(null);
    setOpen({ kind: "add", agent, draft: profileDraft(null) });
  };

  const startAdd = (agent: string) => (live && twoWays(agent) ? chooseWay(agent) : openAdd(agent));

  const add = (agent: KitAgent) => {
    const shown = machine === "live" && agent.enabled ? view(agent.id) : null;
    return shown && !hasAccounts(shown) ? <AddProfileButton agent={agent.id} label={shown.label} short onAdd={() => startAdd(agent.id)} /> : null;
  };

  const inline = (agent: KitAgent) => {
    if (!machine || machine === "unsupported") return null;
    const shown = view(agent.id);
    if (!shown) return null;
    return (
      <InlineProfiles
        view={shown}
        machine={machine}
        off={!agent.enabled}
        signIn={signedOut(agent.id) && agentSignIn(agent.id) ? <SignInCommand agent={agent.id} machine={signInMachine} actions={actions} /> : undefined}
        autoSwitch={autoSwitch(agent.id)}
        onAutoSwitch={(on) => actions.setAutoSwitch(agent.id, on)}
        onAdd={() => startAdd(agent.id)}
        onOpen={(id) => {
          const profile = shown.profiles.find((row) => row.id === id);
          if (profile) openEdit(agent.id, profile);
        }}
        onAction={(id, action) => {
          if (action === "reinstall") send({ op: "reinstall", id });
          else if (action === "retry") send({ op: "remove", id });
          else signIn(agent.id, id);
        }}
      />
    );
  };

  const shown = open ? view(open.agent) : null;
  const profile = open && open.kind !== "add" && open.kind !== "sign_in" ? (shown?.profiles.find((row) => row.id === open.id) ?? null) : null;
  // A refusal is the open form's (its requests are the last ones sent), else a line under the list.
  const note =
    !open && answer?.state === "refused" && errorText ? (
      <Note tone="error" data-profiles-error={answer.code ?? "refused"}>
        {errorText}
      </Note>
    ) : machine === "unsupported" && device.kit?.agents.some((row) => agentProfilesView(null, row.id, row.label)) ? (
      <ProfilesMachineNote machine="unsupported" device={name} />
    ) : null;

  let overlay: ReactNode = null;
  // The core lets go of the slot as it answers the add: the dialog closes with that answer.
  const added = sent?.change.op === "add" && answer?.state === "done";
  if (open?.kind === "sign_in" && shown && !added) {
    const step = signInStep(open.agent);
    const name = open.name ?? (step.step === "named" ? step.who : null) ?? "";
    const end = () => { if (open.request) actions.endAccountSignIn(open.request); };
    overlay = (
      <AccountSignInDialog
        key={open.agent}
        view={shown}
        machine={away}
        step={step}
        name={name}
        refusal={fieldRefusals.find((row) => row.field === "name")?.text}
        error={fieldRefusals.some((row) => row.field === "name") ? null : errorText}
        busy={waiting}
        switchedTo={autoSwitch(open.agent)?.on ? !open.skipped : undefined}
        onName={(typed) => setOpen({ ...open, name: typed })}
        onSwitchedTo={(on) => setOpen({ ...open, skipped: !on })}
        shares={canShare(open.agent) ? open.shares : undefined}
        onShares={(on) => setOpen({ ...open, shares: on })}
        onCopy={(text) => actions.copyText(text, "sign_in_address")}
        onOpen={(address) => actions.openLink(address, true)}
        onCode={(code) => { if (open.request) actions.pasteAccountSignInCode(open.request, code); }}
        onBrowser={() => (agentAdapter(open.agent)?.new_account ? setOpen({ ...open, opens: true }) : startSignIn(open.agent))}
        onBack={() => { end(); chooseWay(open.agent); }}
        onClose={() => { end(); close(); }}
        onManual={() => { end(); openAdd(open.agent); }}
        onAgain={() => startSignIn(open.agent)}
        onSubmit={() => open.opens ? send({ ...addChange(open.agent, { name, account: "", program: "", env: [] }), new_account: true }) : slot?.folder && send({ ...addChange(open.agent, { name, account: slot.folder, program: "", env: [] }), shares: canShare(open.agent) && open.shares })}
      />
    );
  } else if (open && open.kind !== "sign_in" && shown && (open.kind === "add" || profile)) {
    if (open.kind === "delete" && profile) {
      const found = open.found;
      overlay = (
        <ProfileDeleteDialog
          of={{ agent: open.agent, id: open.id }}
          open={found !== null}
          onOpenChange={(next) => !next && close()}
          profile={profile.name}
          location={profile.account ?? profile.program ?? ""}
          inUse={(found?.inUse ?? []).map((agent) => ({ id: agent.pane_id, title: agent.title, place: agent.place, asleep: agent.asleep, starting: agent.starting }))}
          uses={found?.uses ?? []}
          busy={waiting}
          onConfirm={() => send({ op: "remove", id: profile.id })}
          onShow={(pane) => {
            close();
            useUiStore.getState().closeOverlay();
            actions.openListedAgent(pane);
          }}
        />
      );
    } else if (open.kind !== "delete") {
      const editing = open.kind === "edit" ? open : null;
      overlay = (
        <ProfileFormDialog
          open
          onOpenChange={(next) => !next && requestClose()}
          onBack={open.kind === "add" && live && twoWays(open.agent) ? () => chooseWay(open.agent) : undefined}
          view={shown}
          mode={open.kind}
          profile={profile ?? undefined}
          draft={open.draft}
          refusals={fieldRefusals}
          error={errorText}
          busy={waiting || editing?.closing === true}
          envLoading={editing?.saved === null}
          canChoose={native}
          onChooseFolder={() => void chooseFolder()}
          onDraft={(draft) => setOpen((now) => (now && now.kind !== "delete" && now.kind !== "sign_in" ? { ...now, draft } : now))}
          onCommit={(draft) => editing && commit(editing.id, editing.saved, draft)}
          onSubmit={() => send(addChange(open.agent, open.draft))}
          switchedTo={editing && autoSwitch(open.agent)?.on ? !autoSwitch(open.agent)?.skipped(editing.id) : undefined}
          onSwitchedTo={(on) => editing && actions.skipAutoSwitch(open.agent, editing.id, !on)}
          shares={canShare(open.agent) && profile?.account ? profile.shares : undefined}
          onShares={(on) => profile && !waiting && send({ op: "share", id: profile.id, on })}
          onMakeDefault={() => send({ op: "default", kind: open.agent, id: open.kind === "edit" ? open.id : "" })}
          onDelete={() => {
            if (open.kind !== "edit") return;
            setOpen({ kind: "delete", agent: open.agent, id: open.id, found: null });
            send({ op: "remove_check", id: open.id });
          }}
        />
      );
    }
  }
  return { add, inline, note, overlay };
}
