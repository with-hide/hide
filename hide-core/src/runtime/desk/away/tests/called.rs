//! A bot of another device called with `@` from a room answers in the room as
//! a bot of this machine does (ADR 0071, Called from the room).

use super::*;

const ROOM: u64 = hide_kit::layout::DESK_CONVERSATION_BASE;

/// The answers that stand in the MacBook's room: who wrote each, and its words.
fn answers(pair: &Pair) -> Vec<(Option<String>, String)> {
    let items = pair.mac.items(ROOM);
    replies(
        &items
            .into_iter()
            .filter(DeskItem::called_answer)
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .map(|(bot, text, _)| (bot, text))
    .collect()
}

/// Its first answer stands in the room while work it left running goes on
/// there, the finished result after it, and no turn of the room's bot goes.
#[test]
fn a_bot_of_another_device_answers_in_the_room_and_again_when_its_work_is_done() {
    let pair = Pair::start();
    pair.paired(true, true, true);
    let (thread, turn, seat, _) = pair.at_work("@빌드 로그인 버그 고쳐 줘");
    assert!(pair.mac.row(thread).in_room.unwrap().answers.is_empty());
    pair.mini.runs_behind(seat, 1);
    pair.mini
        .ends(seat, &turn, "원인을 찾아 고칠게요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(
        answers(&pair),
        [(Some(build()), "원인을 찾아 고칠게요.".into())]
    );
    // The MacBook judges the thread at rest while the work goes on there.
    pair.mac.with(|runtime| {
        runtime.compose_desk();
        runtime.tick_desk_results(u64::MAX)
    });
    pair.mini.wakes(seat, 900);
    pair.mini.runs_behind(seat, 0);
    pair.mini
        .ends_tag(seat, 900, "고쳐서 합쳤어요.", TurnOutcome::Done);
    pair.carry();
    pair.mac.with(|runtime| {
        runtime.compose_desk();
        runtime.tick_desk_results(u64::MAX)
    });
    let said = answers(&pair);
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(said[1].1, "고쳐서 합쳤어요.");
    assert!(pair.mac.row(thread).in_room.unwrap().current);
    assert_eq!(pair.mac.turns(), 0, "no bot of this machine is woken");
}
