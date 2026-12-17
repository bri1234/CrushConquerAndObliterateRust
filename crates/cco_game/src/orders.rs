//! One submission per player gesture. Only the network adapter builds wire packets.
use crate::{Match, Phase};
use cco_core::{Action, Replay, Tile};
use cco_network::{Intent, Session};

/// Borrow the resolved selection so offline groups can use the bulk replay methods.
pub(crate) enum Orders<'a> {
    Actions(&'a [Action]),
    March(&'a [(u32, Tile)]),
    Waypoint(&'a [(u32, Tile)]),
    Stop(&'a [u32]),
}

impl Match {
    /// Submit live player input. The simulation checks gameplay legality at execution.
    /// On failure the caller must keep the selection and any placement preview.
    pub(crate) fn submit(&mut self, orders: Orders<'_>) -> bool {
        if self.playback || self.phase != Phase::Running || self.replay.finished() {
            return false;
        }
        if let Some(link) = &mut self.network {
            if !orders.queue(&mut link.session) {
                self.feedback = "Order batch full".into();
                return false;
            }
        } else {
            orders.record(&mut self.replay);
        }
        true
    }
}

impl Orders<'_> {
    /// Blue is the local player in the sandbox, scripted games and offline duels.
    fn record(self, replay: &mut Replay) {
        match self {
            Self::Actions(actions) => {
                for &action in actions {
                    replay.command(action);
                }
            }
            Self::March(slots) => replay.march(0, slots),
            Self::Waypoint(slots) => replay.waypoint(0, slots),
            Self::Stop(ids) => replay.stop(0, ids),
        }
    }

    /// The session assigns the seat and accepts or rejects the entire group at once.
    fn queue(self, session: &mut Session) -> bool {
        let batch: Vec<_> = match self {
            Self::Actions(actions) => actions.iter().copied().map(Intent::Action).collect(),
            Self::March(slots) => slots
                .iter()
                .map(|&(unit, to)| Intent::March { unit, to })
                .collect(),
            Self::Waypoint(slots) => slots
                .iter()
                .map(|&(unit, to)| Intent::Waypoint { unit, to })
                .collect(),
            Self::Stop(ids) => ids.iter().map(|&unit| Intent::Stop { unit }).collect(),
        };
        session.queue(&batch)
    }
}
