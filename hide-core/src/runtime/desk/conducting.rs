//! A Hide Bot thread as the Conductor of the mission it made (PRD
//! bot-thread-conductor D-02, D-13, D-15): a thread is a session like any
//! other, so a mission it conducts takes the paths a pane Conductor's takes
//! (presence, rest, the operator's answer, the mission's events) and differs
//! only in the last step of delivery, its next turn's input, and where it is
//! drawn. The mission side asks here (`Runtime::conductor_present`,
//! `conductor_rests`, `conductor_takes_answers`), the one place a thread's
//! answers are judged.

use super::super::Runtime;
use crate::delivery::Actor;

impl Runtime {
    /// The Hide Bot thread of this machine that `actor` is, by its number:
    /// a mission it conducts is that thread's (D-02).
    pub(in crate::runtime) fn conductor_thread(&self, actor: &Actor) -> Option<u64> {
        actor
            .desk_thread_number()
            .filter(|_| actor.device_id == self.node.as_str())
    }

    /// Where a press on a thread Conductor goes: the thread, in its bot's
    /// room, whose face and name the Conductor wears (D-15, D-23).
    pub(in crate::runtime) fn conductor_thread_ref(
        &self,
        number: u64,
    ) -> crate::model::BotThreadRef {
        crate::model::BotThreadRef {
            bot: self
                .desk
                .threads
                .line(number)
                .and_then(|line| line.bot.clone()),
            thread: number,
        }
    }

    /// Whether thread `number` is there to conduct (D-13, B28, B30, B31):
    /// Hide Bot is on and the thread was not deleted, whether or not a seat
    /// holds its process now, since the next event opens one and loads its
    /// session. Before the threads' index is read, a thread is not taken for
    /// gone.
    pub(in crate::runtime) fn desk_conducts(&self, number: u64) -> bool {
        self.desk.stored.settings.enabled
            && (!self.desk.threads.known() || self.desk.threads.line(number).is_some())
    }

    /// Whether thread `number`, there to conduct, rests (D-13, B29): no turn
    /// of its runs, whether it waits for a seat, for its agent's sign-in or
    /// behind a stop the operator pressed.
    pub(in crate::runtime) fn desk_conductor_rests(&self, number: u64) -> bool {
        self.desk_conducts(number)
            && self.desk.seats.of(number).is_none_or(|seat| {
                self.desk
                    .seats
                    .get(seat)
                    .is_none_or(|held| held.turn.is_none())
            })
    }
}
