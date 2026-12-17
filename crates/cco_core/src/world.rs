//! Authoritative state and deterministic transitions for the baseline scenarios.
mod compatibility;
pub(crate) mod domain;
pub(crate) mod formation;
mod motion;
pub(crate) mod navigation;
mod orders;
pub(crate) mod placement;
pub(crate) mod skirmish;
use super::{Command, Order, Position, SIZE, Scenario, Tile};
use crate::Product;
use domain::{Health, PlayerId, Tick, UnitId, UnitKind};
pub use orders::MAX_WAYPOINTS;
use serde::{Deserialize, Serialize};
use skirmish::{Outcome, Skirmish};

/// A stable unit identity with an optional movement destination.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    id: UnitId,
    owner: PlayerId,
    #[serde(skip)]
    kind: UnitKind,
    position: Position,
    /// Holds the source and destination until the second half-step commits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crossing: Option<motion::Crossing>,
    goal: Option<Tile>,
    /// Remaining blocked steps for a formation order. Legacy moves stop immediately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retries: Option<u8>,
    /// Pending legs only. The current waypoint remains in goal.
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    pending: std::collections::VecDeque<Tile>,
    health: Health,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flight: Option<Box<skirmish::transport::Flight>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boarding: Option<UnitId>,
}

/// Outcomes from the last transition. Events are external to authoritative state.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The order was illegal when its turn came.
    Rejected {
        player: u8,
        sequence: u32,
    },
    /// A target was removed during this tick.
    Destroyed(u32),
    /// A purchase joined the faction's queue.
    Ordered(u8, Product),
    /// The newest order was withdrawn and refunded.
    Cancelled(u8, Product),
    /// A building or unit became operational.
    Ready(u8, Product, Tile),
    /// Oil has been loaded at a well.
    Loaded(u8),
    /// The converter credited the delivery.
    Delivered(u8, u16),
    /// A visible combat trace from source to impact.
    Impact(Tile, Tile),
    /// A unit or headquarters was removed.
    Blast(Tile),
    /// An actor leaves ground play or returns with its original identity.
    Boarded(u8, u32, u32),
    Unloaded(u8, u32, u32, Tile),
    /// End of a skirmish.
    Finished(Outcome),
}

/// State at a tick boundary. Collections retain creation order.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    pub(super) seed: u64,
    pub(super) scenario: Scenario,
    tick: Tick,
    units: Vec<Unit>,
    buildings: Vec<Tile>,
    credits: u16,
    deposit: u8,
    cargo: u8,
    delivered: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field: Option<navigation::Field>,
    // Only non-battle checkpoints deserialize directly. Battles rebuild from replay.
    #[serde(skip)]
    battle: Option<Skirmish>,
}

impl World {
    /// Spawn the independent M0 fixtures with stable IDs starting at one.
    pub(super) fn initial(scenario: Scenario, seed: u64) -> Self {
        let mut world = Self {
            seed,
            scenario,
            tick: Tick(0),
            units: vec![],
            buildings: vec![],
            credits: 100,
            deposit: if scenario == Scenario::Collection {
                14
            } else {
                0
            },
            cargo: 0,
            delivered: 0,
            field: None,
            battle: None,
        };
        let mut spawn = |id, owner, at: Tile| {
            world.units.push(Unit {
                id: UnitId(id),
                owner: PlayerId::try_from(owner).expect("known baseline owner"),
                kind: UnitKind::Scout,
                position: at.into(),
                crossing: None,
                goal: None,
                retries: None,
                pending: Default::default(),
                flight: None,
                boarding: None,
                health: Health(10),
            })
        };
        match scenario {
            Scenario::Movement | Scenario::Collection => spawn(1, 0, Tile(1, 1)),
            Scenario::Visibility => {
                spawn(1, 0, Tile(2, 2));
                spawn(2, 1, Tile(4, 2));
            }
            Scenario::Combat => spawn(1, 1, Tile(3, 3)),
            Scenario::Skirmish => world
                .populate_duel(crate::Map::basin())
                .expect("validated Basin map"),
            Scenario::Construction | Scenario::Navigation | Scenario::Duel => {}
        }
        world
    }

    /// Index of the next command batch, starting at zero.
    pub fn tick(&self) -> u32 {
        self.tick.0
    }

    /// Creation order is stable. Production appends and removal preserves order.
    fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units
            .binary_search_by_key(&id, |u| u.id)
            .ok()
            .map(|i| &self.units[i])
    }

    /// Missing and destroyed units have no role.
    pub fn unit_kind(&self, id: u32) -> Option<UnitKind> {
        self.unit(UnitId(id)).map(|u| u.kind)
    }

    /// Current tile of a live unit.
    pub fn tile(&self, id: u32) -> Option<(u8, u8)> {
        let Tile(x, y) = self.unit(UnitId(id))?.cell();
        Some((x, y))
    }

    /// Remaining health, or None after removal.
    pub fn health(&self, id: u32) -> Option<u8> {
        self.unit(UnitId(id)).map(|u| u.health.0)
    }

    /// Remaining construction budget and number of successful placements.
    pub fn construction(&self) -> (u16, usize) {
        (self.credits, self.buildings.len())
    }

    /// Remaining deposit, carried amount and delivered amount.
    pub fn resources(&self) -> (u8, u8, u8) {
        (self.deposit, self.cargo, self.delivered)
    }

    /// Inclusive two-tile Euclidean sight for the baseline scout.
    pub fn visible(&self, observer: u32, target: u32) -> bool {
        let (Some((x, y)), Some((a, b))) = (self.tile(observer), self.tile(target)) else {
            return false;
        };
        u32::from(x.abs_diff(a)).pow(2) + u32::from(y.abs_diff(b)).pow(2) <= 4
    }

    /// Apply a sorted batch, then advance movement in stable entity order.
    pub(super) fn advance(&mut self, commands: &[Command]) -> Vec<Event> {
        let mut events = vec![];
        for command in commands {
            if !self.execute(command, &mut events) {
                events.push(Event::Rejected {
                    player: command.player,
                    sequence: command.sequence,
                });
            }
        }
        if self.battle.is_some() {
            self.battle_tick(&mut events);
            self.tick.0 += 1;
            return events;
        }
        if let Some(field) = &mut self.field {
            field.advance(&mut self.units, &[]);
            self.tick.0 += 1;
            return events;
        }
        for unit in &mut self.units {
            if let Some(goal) = unit.goal {
                unit.position = unit.position.step(goal);
                if unit.position.tile() == goal {
                    unit.goal = None;
                }
            }
        }
        self.tick.0 += 1;
        events
    }

    /// Check ownership and live state immediately before each mutation.
    fn execute(&mut self, command: &Command, events: &mut Vec<Event>) -> bool {
        let player = command.player;
        match command.order {
            Order::Action(action) if self.battle.is_some() => {
                return self.action(player, action, events);
            }
            Order::Stop { unit } if self.field.is_some() => {
                let Some(actor) = self.owned_unit(player, unit) else {
                    return false;
                };
                actor.redirect(None, false);
            }
            Order::Waypoint { unit, to } if self.map().is_some_and(|m| m.grid().contains(to)) => {
                return self
                    .owned_unit(player, unit)
                    .is_some_and(|actor| actor.append(to));
            }
            Order::Move { unit, to } | Order::March { unit, to }
                if (self.map().is_some_and(|m| m.grid().contains(to)))
                    || to.valid()
                        && matches!(
                            self.scenario,
                            Scenario::Movement | Scenario::Visibility | Scenario::Collection
                        ) =>
            {
                let march = matches!(command.order, Order::March { .. });
                if march && self.field.is_none() {
                    return false;
                }
                let Some(actor) = self.owned_unit(player, unit) else {
                    return false;
                };
                actor.redirect(Some(to), march);
            }
            Order::Build { at }
                if player == 0
                    && self.scenario == Scenario::Construction
                    && self.credits >= 40
                    && at.0 < SIZE - 1
                    && at.1 < SIZE - 1
                    && !self
                        .buildings
                        .iter()
                        .any(|b| b.0.abs_diff(at.0) < 2 && b.1.abs_diff(at.1) < 2) =>
            {
                self.credits -= 40;
                self.buildings.push(at);
            }
            Order::Load
                if self.scenario == Scenario::Collection
                    && player == 0
                    && self.tile(1) == Some((1, 1)) =>
            {
                let amount = self.deposit.min(10 - self.cargo);
                if amount == 0 {
                    return false;
                }
                self.deposit -= amount;
                self.cargo += amount;
            }
            Order::Deliver
                if self.scenario == Scenario::Collection
                    && player == 0
                    && self.tile(1) == Some((2, 1))
                    && self.cargo > 0 =>
            {
                self.delivered += self.cargo;
                self.cargo = 0;
            }
            Order::Hit { target } if self.scenario == Scenario::Combat && player == 0 => {
                let Some(i) = self
                    .units
                    .iter()
                    .position(|u| u.id == UnitId(target) && u8::from(u.owner) != player)
                else {
                    return false;
                };
                let unit = &mut self.units[i];
                unit.health.damage(4);
                if unit.health.0 == 0 {
                    self.units.remove(i);
                    events.push(Event::Destroyed(target));
                }
            }
            _ => return false,
        }
        true
    }
}

impl World {
    /// Validate bounded arithmetic and identity invariants before restoring a save.
    pub(super) fn valid(&self, original: &Self) -> bool {
        if self.battle.is_some() {
            return false;
        }
        if original.field.is_some() {
            return self.valid_field(original);
        }
        if self.field.is_some() {
            return false;
        }
        let initial = Self::initial(self.scenario, self.seed);
        let count_ok = self.units.len() == initial.units.len()
            || (self.scenario == Scenario::Combat && self.units.is_empty());
        count_ok
            && self.units.iter().zip(initial.units).all(|(u, expected)| {
                let tile = u.position.tile();
                u.id == expected.id
                    && u.owner == expected.owner
                    && (1..=10).contains(&u.health.0)
                    && tile.valid()
                    && Position::from(tile) == u.position
                    && u.crossing.is_none()
                    && u.flight.is_none()
                    && u.boarding.is_none()
                    && u.pending.is_empty()
                    && u.retries.is_none()
                    && u.goal.is_none_or(Tile::valid)
            })
            && self.buildings.len() <= 2
            && usize::from(self.credits) + 40 * self.buildings.len() == 100
            && self.buildings.iter().enumerate().all(|(i, b)| {
                b.0 < SIZE - 1
                    && b.1 < SIZE - 1
                    && self.buildings[..i]
                        .iter()
                        .all(|a| a.0.abs_diff(b.0) >= 2 || a.1.abs_diff(b.1) >= 2)
            })
            && self.cargo <= 10
            && u16::from(self.deposit) + u16::from(self.cargo) + u16::from(self.delivered)
                == u16::from(initial.deposit)
    }
}

impl World {
    /// Bind production handicaps to the replay state before the first tick.
    pub(crate) fn set_levels(&mut self, levels: [crate::Difficulty; 2]) {
        for (side, level) in self.battle.as_mut().unwrap().sides.iter_mut().zip(levels) {
            side.skill = Some(level);
        }
    }
}
