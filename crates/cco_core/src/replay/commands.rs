//! Canonical tick, seat and sequence order for recorded and interactive commands.
use super::{Error, Input, Replay};
use crate::{Command, Scenario};

impl Input {
    /// Validate the complete schedule before sorting and checking for duplicate keys.
    pub(super) fn canonicalize_commands(&mut self) -> Result<(), Error> {
        if self
            .commands
            .iter()
            .any(|c| c.tick >= self.ticks || c.player > 1)
        {
            return Err(Error::Schedule("unknown player or out-of-range tick"));
        }
        let key = |c: &Command| (c.tick, c.player, c.sequence);
        self.commands.sort_unstable_by_key(key);
        if self.commands.windows(2).any(|p| key(&p[0]) == key(&p[1])) {
            return Err(Error::Schedule("duplicate command key"));
        }
        Ok(())
    }

    /// Return the contiguous group executed on one simulation tick.
    pub(super) fn commands_at(&self, tick: u32) -> &[Command] {
        let start = self.commands.partition_point(|c| c.tick < tick);
        let end = self.commands.partition_point(|c| c.tick <= tick);
        &self.commands[start..end]
    }
}

impl Replay {
    /// Submit an external command without enabling red orders in scripted matches.
    pub fn issue(&mut self, player: u8, action: crate::Action) {
        if self.input.scenario == Scenario::Duel && player <= 1 && !self.finished() {
            self.enqueue(player, [crate::Order::Action(action)]);
        }
    }

    /// Queue one human economy or assault order for the next tick.
    pub fn command(&mut self, action: crate::Action) {
        if self.world.skirmish().is_none() || self.finished() {
            return;
        }
        self.enqueue(0, [crate::Order::Action(action)]);
    }

    /// Record resolved formation slots. The remote seat is legal only in duels.
    pub fn march(&mut self, player: u8, slots: &[(u32, crate::Tile)]) {
        self.movement(
            player,
            slots
                .iter()
                .map(|&(unit, to)| crate::Order::March { unit, to }),
        );
    }

    /// Append resolved slots without disturbing active movement.
    pub fn waypoint(&mut self, player: u8, slots: &[(u32, crate::Tile)]) {
        self.movement(
            player,
            slots
                .iter()
                .map(|&(unit, to)| crate::Order::Waypoint { unit, to }),
        );
    }

    /// Stop selected actors on the next confirmed tick.
    pub fn stop(&mut self, player: u8, ids: &[u32]) {
        self.movement(player, ids.iter().map(|&unit| crate::Order::Stop { unit }));
    }

    /// Only external duels allow red input. Record the resolved destinations.
    fn movement(&mut self, player: u8, orders: impl IntoIterator<Item = crate::Order>) {
        if !self.finished()
            && self.world.map().is_some()
            && (player == 0 || (player == 1 && self.input.scenario == Scenario::Duel))
        {
            self.enqueue(player, orders);
        }
    }

    /// Append local orders to a live, open-ended navigation recording.
    pub fn move_group(&mut self, ids: &[u32], to: crate::Tile) {
        if self.finished() || self.world.map().is_none() {
            return;
        }
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        self.enqueue(
            0,
            ids.into_iter().map(|unit| crate::Order::Move { unit, to }),
        );
    }

    /// Order only owned actors through the same validated move path as the client.
    pub fn direct(&mut self, player: u8, ids: &[u32], to: crate::Tile) {
        if self.input.scenario == Scenario::Duel && player <= 1 && !self.finished() {
            self.enqueue(
                player,
                ids.iter().map(|&unit| crate::Order::Move { unit, to }),
            );
        }
    }

    /// Keep newly inserted orders in canonical player and sequence order.
    fn enqueue(&mut self, player: u8, orders: impl IntoIterator<Item = crate::Order>) {
        let start = self
            .input
            .commands
            .partition_point(|c| (c.tick, c.player) <= (self.world.tick(), player));
        for (index, order) in (start..).zip(orders) {
            let sequence = match index.checked_sub(1).map(|i| &self.input.commands[i]) {
                Some(c) if c.tick == self.world.tick() && c.player == player => {
                    let Some(next) = c.sequence.checked_add(1) else {
                        break;
                    };
                    next
                }
                _ => 0,
            };
            self.input.commands.insert(
                index,
                Command {
                    tick: self.world.tick(),
                    player,
                    sequence,
                    order,
                },
            );
        }
    }
}
