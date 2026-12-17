//! Score the match once after all work for this tick has completed.
use super::{Event, Outcome, Skirmish};

impl Skirmish {
    /// Equal HQ integrity at timeout or simultaneous destruction means a draw.
    pub(super) fn check_outcome(&mut self, completed_ticks: u32, events: &mut Vec<Event>) {
        let [a, b] = &self.sides;
        if a.hq == 0 || b.hq == 0 || completed_ticks >= crate::BATTLE_TICKS {
            for p in 0..=1 {
                if self.sides[p as usize].hq == 0 {
                    events.push(Event::Blast(self.layout.home(p)));
                }
            }
            let outcome = match a.hq.cmp(&b.hq) {
                std::cmp::Ordering::Greater => Outcome::Winner(0),
                std::cmp::Ordering::Less => Outcome::Winner(1),
                std::cmp::Ordering::Equal => Outcome::Draw,
            };
            self.result = Some(outcome);
            events.push(Event::Finished(outcome));
        }
    }
}
