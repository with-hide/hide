// A thread of a bot as a page over its conversation (contract B5; drawings 14-3 and 14-4; PRD Hide Bot 2 B36, B37, B40, B46, B49):
// the message it started from as a quote, who opened it, its messages and a box to reply (`BotTalk`). Back returns where it was
// opened from, the conversation where it was read. Its head's second line draws what its sessions made as the core decided it on
// its row (`made`): `뷰 N`, which opens the thread's 볼 것 as an agent's detail lists and opens its own (`LooksList`, `LookScreen`),
// the missions and the pull requests, which open their phone pages; `작업공간 ↗` and `파일` stay off, as a session opens nothing
// on the phone (B40). A new thread not sent yet (`BotStart`) is the same page with its quote and its box alone.

import { useEffect, useMemo, useRef, useState } from "react";
import { ViewsChipFace } from "../components/desk/output-shelf";
import { OpeningWords, OriginQuote } from "../components/desk/origin-quote";
import { MadeParts } from "../components/made-parts";
import { MissionChipOf } from "../components/mission-chip";
import { AgentPrMark } from "../components/pr-mark";
import { Button } from "../components/ui/button";
import { useInterfaceTranslation } from "../i18n/translator";
import { missionListed } from "../notices";
import type { SessionPull } from "../snapshot";
import { threadTabName } from "../threadTabs";
import { BotTalk, useBotPage } from "./BotTalk";
import { deskItemsOf, deskRowOf, firstPostOf, newerRow, startFrom, startOf } from "./botDesk";
import { openThreadPage, pageItems } from "./botThreads";
import { closeThreadLooks, goBack, openPrPage, openThreadLooks } from "./connection";
import { FindButton } from "./FindBar";
import { PageHead } from "./layout";
import { LooksList, LookScreen } from "./Looks";
import { PhoneChip } from "./parts";
import type { PhoneBot, PhoneThreadMade } from "./protocol";
import { closeOverTalk, heldRow, openAutomation, openMission, showInTalk, usePhone } from "./store";
import { automationOfThread } from "../autoCard";
import { AutomationThreadBand } from "../components/desk/auto-card";
import { ThreadAutoMark } from "../components/desk/thread-face";
import { TalkFace, useTalkNames } from "../components/desk/bot-talk";
import { asksIn, boxWords, headFaceBot, headWords, seatBot } from "../botTalk";
import { deviceLine, seatAway } from "../deviceBots";

const NO_NOTICES = { items: [] };

export function BotThread({ bot, thread }: { bot: PhoneBot; thread: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const listed = usePhone((s) => s.bots?.rows.find((row) => row.number === thread) ?? null);
  const read = usePhone((s) => heldRow(s, thread));
  const asked = usePhone((s) => s.bots?.asks?.some((ask) => asksIn(ask, thread)) ?? false);
  const host = usePhone((s) => s.room);
  const connected = usePhone((s) => s.connected);
  const held = usePhone((s) => (s.botPage?.thread === thread ? s.botPage.page : null));
  // The newer of the frame's and the page's copy: a talk's count and question move on both, each at its own time.
  const row = newerRow(listed, held?.row) ?? read;
  // A page outside the frame follows the bot's revision, even when its ask has left the list.
  const page = useBotPage(thread, listed?.rev ?? null, listed ? null : (bot.rows_rev ?? Number(asked)), row?.unread === true);
  const title = row?.title ?? "";
  // Who an `@`-less message goes to, while more than its room's bot takes part (PRD bot-to-bot-talk 3).
  const names = useTalkNames(row);
  const placed = useTalkNames(row, true);
  const talkRow = row ? deskRowOf(row) : null;
  const away = talkRow ? seatAway(talkRow, seatBot(talkRow)) : null;
  const talkTo = away !== null ? deviceLine("box", away, t, i18n.language) : talkRow ? boxWords(talkRow, names, t) : null;
  const headFace = talkRow ? headFaceBot(talkRow) : null;
  const headSays = talkRow ? headWords(talkRow, placed, t, i18n.language) : null;
  // What its sessions made, from the same row its title and replies come from: the listed row, else the page's own (a thread
  // opened by its address outside the latest rows), else the room's older rows.
  const made = row?.made;
  const looksUp = usePhone((s) => s.threadLooks?.thread === thread);
  // While its 볼 것 is up, a View its sessions opened, closed or looked at moves the row, and a connection that came back
  // may have missed it: the list is read again then, and only then, as `뷰 N` asked for the first read.
  const viewsKey = `${connected}|${(made?.outputs ?? []).map((output) => `${output.id}:${Number(output.seen)}`).join(" ")}`;
  const askedKey = useRef<string | null>(null);
  useEffect(() => {
    if (!looksUp) {
      askedKey.current = null;
      return;
    }
    if (askedKey.current === viewsKey) return;
    const first = askedKey.current === null;
    askedKey.current = viewsKey;
    if (!first && connected) openThreadLooks(thread);
  }, [connected, looksUp, thread, viewsKey]);
  const box = useMemo(() => ({ kind: "reply" as const, thread }), [thread]);
  const finds = usePhone((s) => s.finds);
  const [finding, setFinding] = useState(false);
  const back = { label: t("common.back"), onClick: () => goBack(closeOverTalk), tag: "thread" };
  if (page?.state === "gone") {
    return (
      <main data-phone-bot-thread={thread}>
        <PageHead back={back} title={<span className="break-keep whitespace-normal" data-phone-bot-page="gone">{t("desk.panel.gone")}</span>} />
      </main>
    );
  }
  if (looksUp) return <ThreadLooksPage thread={thread} back={threadTabName(thread, title)} />;
  const origin = row?.origin ?? null;
  return (
    <main className="flex h-full flex-col" data-phone-bot-thread={thread}>
      <PageHead
        back={back}
        // The bot taking its messages, and who answers, called or joined, while more than its room's bot takes part (PRD bot-to-bot-talk 3).
        lead={headFace !== null ? <TalkFace bot={headFace} row={talkRow} size="line" /> : undefined}
        title={<span data-phone-thread-title={thread}><span className="text-muted-foreground">#{thread}</span> <ThreadAutoMark thread={thread} className="mr-xxs inline align-[-0.125em]" />{title}</span>}
        action={finds ? <FindButton open={finding} onPress={() => setFinding(!finding)} /> : undefined}
        line={made || headSays ? <>{headSays ? <span className="min-w-0 truncate text-body text-muted-foreground" data-desk-thread-with="true">{headSays}</span> : null}{made ? <ThreadMadeChips thread={thread} made={made} /> : null}</> : null}
      />
      <ThreadAutomationBand thread={thread} />
      <BotTalk
        onFindClose={finds && finding ? () => setFinding(false) : null}
        bot={bot} thread={thread} row={row} page={page} box={box} scrollKey={`phone:${host ?? ""}:thread:${thread}`}
        lead={origin && page?.page ? (
          <>
            <OriginQuote size="phone" message={startOf(page.page)} opened={origin.opened_by} bot={bot.name} onShow={() => showInTalk(bot.id, origin.conversation, origin.item)} />
            {page.page.head.author?.kind === "bot" && page.page.head.text && !row?.talk ? <OpeningWords size="phone" head={{ item: page.page.head.item, text: page.page.head.text, mentions: [] }} bot={bot.name} /> : null}
          </>
        ) : null}
        placeholder={talkTo ?? (title ? t("desk.talk.toThreadTitle", { title }) : t("desk.panel.reply"))} label={t("desk.panel.replyLabel", { number: thread })}
      />
    </main>
  );
}

/** The band under an automation's thread's head, to its automation's page, as the desktop's (round-3, automation and thread both ways). */
function ThreadAutomationBand({ thread }: { thread: number }) {
  const items = usePhone((s) => s.automations);
  const zone = usePhone((s) => s.automationsZone);
  const automation = useMemo(() => (items ? automationOfThread(thread, items) : null), [items, thread]);
  return automation ? <AutomationThreadBand automation={automation} zone={zone} size="phone" onOpen={() => openAutomation(automation.id)} /> : null;
}

/**
 * A new thread from message `item` of the bot's conversation, not sent yet (contract B6; drawing 14-3): that message, what the
 * thread will start knowing, and its box, whose words stay under the message as its dashed line until they are sent or cleared.
 */
export function BotStart({ bot, conversation, item }: { bot: PhoneBot; conversation: number; item: number }) {
  const { t } = useInterfaceTranslation();
  const talk = usePhone((s) => (s.botTalk?.thread === conversation ? s.botTalk : null));
  const connected = usePhone((s) => s.connected);
  // The conversation it was opened from holds the message; opened again by the back record, its page is read first.
  useEffect(() => {
    if (connected && !talk) openThreadPage(conversation, bot.conversation?.rev ?? null, false, true);
  }, [connected, talk === null, conversation]);
  const message = useMemo(() => {
    if (!talk?.page) return null;
    return startFrom(deskItemsOf(pageItems(talk)).items, firstPostOf(talk.page, talk.olderMore ?? talk.page.more, true), item, bot);
  }, [talk, item, bot]);
  const box = useMemo(() => ({ kind: "start" as const, bot: bot.id, start: { conversation, item } }), [bot.id, conversation, item]);
  return (
    <main className="flex h-full flex-col" data-phone-bot-start={item}>
      <PageHead back={{ label: t("common.back"), onClick: () => goBack(closeOverTalk), tag: "start" }} title={t("desk.talk.new")} />
      <BotTalk
        bot={bot} thread={null} row={null} page={null} box={box} scrollKey={`phone:start:${bot.id}:${item}`}
        empty={<OriginQuote size="phone" message={message} opened={null} bot={bot.name} onShow={() => showInTalk(bot.id, conversation, item)} />}
        placeholder={t("desk.talk.toNew")} label={t("desk.talk.toNew")}
      />
    </main>
  );
}

/** `뷰 N` sits inside a press area of a touch target's height, as an agent's detail's chips do, so the row stays light. */
const VIEWS_PRESS = "-my-sm h-auto min-h-(--size-touch-target) max-w-full px-none py-none font-normal hover:bg-transparent";

/**
 * What the thread's sessions made, as the core decided it, under the head's title in the pane head's order (`MadeParts`): `뷰 N`
 * with the 볼 것 mark, the desktop's face in the phone's chip, opening the thread's 볼 것; each mission the phone holds as the
 * desktop's chip (`MissionChipOf`) and the pull requests its PR list holds as the desktop's PR mark (`AgentPrMark`), at the phone's
 * size as the replies draw them, opening their pages. What the phone does not hold is not drawn, as it opens nothing.
 */
function ThreadMadeChips({ thread, made }: { thread: number; made: PhoneThreadMade }) {
  const { t } = useInterfaceTranslation();
  const missions = usePhone((s) => s.missions);
  const notices = usePhone((s) => s.notices ?? NO_NOTICES);
  const prs = usePhone((s) => s.prs?.items ?? null);
  const views = made.outputs ?? [];
  const unseen = views.some((output) => !output.seen);
  const held = useMemo(() => (made.missions ?? []).flatMap((id) => missions?.find((one) => one.id === id) ?? []), [made.missions, missions]);
  const pulls = useMemo(() => (made.pulls ?? []).filter((pull) => prs?.some((pr) => pr.url === pull.url)), [made.pulls, prs]);
  const openPull = (pull: SessionPull) => {
    const pr = prs?.find((one) => one.url === pull.url);
    if (!pr) throw new Error(`pull request ${pull.url} is not one the phone holds`);
    openPrPage(pr.key);
  };
  return (
    <MadeParts
      views={views.length > 0 ? (
        <Button variant="ghost" className={VIEWS_PRESS} aria-label={unseen ? `${t("desk.views.chip", { count: views.length })}, ${t("desk.outputs.unseen")}` : t("desk.views.chip", { count: views.length })} data-phone-thread-views={views.length} data-phone-thread-views-unseen={unseen ? "true" : undefined} onClick={() => openThreadLooks(thread)}>
          <PhoneChip className="text-subtle-foreground">
            <ViewsChipFace count={views.length} unseen={unseen} icon="size-(--size-icon) shrink-0" />
          </PhoneChip>
        </Button>
      ) : null}
      work={held.map((mission) => <MissionChipOf key={mission.id} mission={mission} listed={missionListed(notices, mission.id)} lines={1} size="phone" onOpen={openMission} />)}
      pr={pulls.length > 0 ? <AgentPrMark agent={null} pulls={pulls} size="phone" onOpen={openPull} /> : null}
    />
  );
}

/**
 * A conversation's 볼 것 (mission-135): the Views of what its sessions and its bot made, listed as an agent's detail lists its own
 * (`LooksList`), its back to the conversation (`back`, its name); a press opens one full screen (`LookScreen`), whose back is to the
 * list, or to the conversation when it was pressed there. Hided reads none while Hide Bot is off or for a thread it does not hold, which the page says.
 */
export function ThreadLooksPage({ thread, back }: { thread: number; back: string }) {
  const { t } = useInterfaceTranslation();
  const shown = usePhone((s) => (s.threadLooks?.thread === thread ? s.threadLooks : null));
  if (!shown) return null;
  if (shown.look) {
    return (
      <main className="flex h-full flex-col" data-phone-thread-looks={thread}>
        <LookScreen look={shown.look} rows={shown.looks?.rows ?? []} back={shown.direct ? { label: back, tag: "thread" } : { label: t("mobile.tab.looks"), tag: "looks" }} />
      </main>
    );
  }
  return (
    <main className="flex h-full flex-col" data-phone-thread-looks={thread}>
      <PageHead back={{ label: back, onClick: closeThreadLooks, tag: "thread" }} title={t("mobile.tab.looks")} data-phone-thread-looks-head={thread} />
      {shown.refused ? <p className="px-lg pt-md text-body text-muted-foreground" data-phone-thread-looks-refused="true">{t("mobile.look.refused")}</p> : <LooksList looks={shown.looks} scrollKey={`thread:${thread}`} />}
    </main>
  );
}
