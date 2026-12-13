//! Movement order lifecycle shared by navigation and faction matches.
use super::{Unit, UnitId, World};
use crate::{Tile, map::Grid};

/// The active destination counts towards the C# route limit.
pub const MAX_WAYPOINTS: usize = 32;
const RETRIES: u8 = 12;

impl Unit {
    /// Replacement and halt both discard any pending destinations.
    pub(super) fn redirect(&mut self, goal: Option<Tile>, march: bool) {
        self.boarding = None;
        if let Some(flight) = &mut self.flight {
            flight.cancel_unload();
        }
        self.pending.clear();
        self.goal = goal;
        self.retries = march.then_some(RETRIES);
    }

    /// Reject overflow without evicting an earlier command.
    pub(super) fn append(&mut self, to: Tile) -> bool {
        if self.goal.is_none() {
            self.redirect(Some(to), true);
        } else if self.pending.len() < MAX_WAYPOINTS - 1 {
            self.boarding = None;
            if let Some(flight) = &mut self.flight {
                flight.cancel_unload();
            }
            self.pending.push_back(to);
        } else {
            return false;
        }
        true
    }

    /// Apply identical blocked-step budgets to air and ground routes.
    pub(super) fn finish_step(&mut self, start: Tile, next: Tile, goal: Tile) {
        if next == start
            && next != goal
            && let Some(left) = &mut self.retries
            && *left > 0
        {
            *left -= 1;
            return;
        }
        if next == goal || next == start {
            self.next_leg();
        }
    }

    /// Complete a leg or skip it after all blocked retries. A following leg
    /// starts on the next tick with a fresh budget.
    fn next_leg(&mut self) {
        self.goal = self.pending.pop_front();
        self.retries = self.goal.map(|_| RETRIES);
    }

    /// Reject invalid queue states before restoring a navigation save.
    pub(super) fn valid_route(&self, grid: Grid) -> bool {
        self.pending.len() < MAX_WAYPOINTS
            && (self.goal.is_some() || (self.pending.is_empty() && self.retries.is_none()))
            && self.retries.is_none_or(|n| n <= RETRIES)
            && self
                .goal
                .iter()
                .chain(&self.pending)
                .all(|t| grid.contains(*t))
    }
}

impl World {
    /// Resolve ownership against the live state, including earlier commands in this tick.
    pub(super) fn owned_unit(&mut self, player: u8, id: u32) -> Option<&mut Unit> {
        let i = self
            .units
            .binary_search_by_key(&UnitId(id), |u| u.id)
            .ok()?;
        self.units
            .get_mut(i)
            .filter(|u| u8::from(u.owner) == player)
    }

    /// Expose the confirmed active and queued destinations to the owner only.
    pub fn waypoints(&self, player: u8, id: u32) -> impl Iterator<Item = Tile> + '_ {
        self.unit(UnitId(id))
            .filter(|u| u8::from(u.owner) == player)
            .into_iter()
            .flat_map(|u| u.goal.iter().chain(&u.pending).copied())
    }
}
