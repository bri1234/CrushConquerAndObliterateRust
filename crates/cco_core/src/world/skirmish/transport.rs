//! One air layer above the ground grid. Only landed gliders exchange cargo.
use super::{BattleTick, Event, Health, PlayerId, Tile, Unit, UnitId, UnitKind, World};
use crate::world::navigation::route;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Capacity in places, matching the C# air transport contract.
pub const GLIDER_CAPACITY: u8 = 10;

impl UnitKind {
    /// Provisional costs for the Rust roster. Aircraft cannot board aircraft.
    pub fn places(self) -> Option<u8> {
        match self {
            Self::SysTech | Self::Seeder => Some(1),
            Self::Bulwark => Some(6),
            Self::Radiator => Some(4),
            Self::Scout => Some(3),
            Self::Striker => Some(4),
            Self::Reaper => Some(5),
            Self::Glider => None,
        }
    }
}

/// Passengers retain identity and hit points. Their owner is the carrier's seat.
#[derive(Debug, Serialize, Deserialize)]
struct Passenger {
    id: UnitId,
    kind: UnitKind,
    health: Health,
}

/// Cargo and pending landing request, saved only on gliders.
#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Flight {
    airborne: bool,
    unloading: bool,
    cargo: Vec<Passenger>,
}

impl Flight {
    /// True during transit, descent or a hover above obstructed ground.
    pub fn airborne(&self) -> bool {
        self.airborne
    }

    /// The request persists until the last passenger finds a free cell.
    pub fn unloading(&self) -> bool {
        self.unloading
    }

    /// Number of occupied places, independent of the number of passengers.
    pub fn used(&self) -> u8 {
        self.cargo.iter().filter_map(|p| p.kind.places()).sum()
    }

    /// Passenger identities in boarding order.
    pub fn passenger_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.cargo.iter().map(|p| p.id.0)
    }

    /// A new movement order supersedes an earlier unload request.
    pub(in crate::world) fn cancel_unload(&mut self) {
        self.unloading = false;
    }
}

impl Unit {
    /// A glider in flight does not occupy a ground cell.
    pub(in crate::world) fn airborne(&self) -> bool {
        self.flight.as_deref().is_some_and(Flight::airborne)
    }
}

impl World {
    /// Inspect a friendly carrier without exposing opposing cargo.
    pub fn flight(&self, player: u8, id: u32) -> Option<&Flight> {
        self.unit(UnitId(id))
            .filter(|u| u8::from(u.owner) == player)?
            .flight
            .as_deref()
    }

    /// Reserve capacity in command order. A distant actor follows the carrier
    /// until it lands. Replacement orders free its reservation immediately.
    pub(super) fn board(&mut self, player: u8, id: u32, carrier: u32) -> bool {
        let Some(flight) = self.flight(player, carrier) else {
            return false;
        };
        let Some(cost) = self.unit_kind(id).and_then(UnitKind::places) else {
            return false;
        };
        let reserved: u8 = self
            .units
            .iter()
            .filter(|u| u.boarding == Some(UnitId(carrier)) && u.id != UnitId(id))
            .filter_map(|u| u.kind.places())
            .sum();
        if flight.unloading || flight.used() + reserved + cost > GLIDER_CAPACITY {
            return false;
        }
        let Some(passenger) = self.owned_unit(player, id) else {
            return false;
        };
        passenger.redirect(None, false);
        passenger.boarding = Some(UnitId(carrier));
        true
    }

    /// An unload command can be issued in flight. Finish the current route first.
    pub(super) fn request_unload(&mut self, player: u8, carrier: u32) -> bool {
        let Some(flight) = self
            .owned_unit(player, carrier)
            .and_then(|u| u.flight.as_mut())
        else {
            return false;
        };
        if flight.cargo.is_empty() {
            return false;
        }
        flight.unloading = true;
        true
    }
}

impl BattleTick<'_> {
    /// Move aircraft, then ground actors. Resolve exchanges in stable ID order.
    pub(super) fn move_and_transfer(&mut self, reserved: &[Tile], events: &mut Vec<Event>) {
        if !self
            .units
            .iter()
            .any(|u| u.flight.is_some() || u.boarding.is_some())
        {
            self.field.advance(self.units, reserved);
            return;
        }
        let grid = self.field.map.grid();
        let mut ground = self.field.map.blocked();
        for &t in reserved {
            ground[t.index(grid)] = true;
        }
        let mut air = vec![false; grid.area()];
        for u in self.units.iter() {
            if u.airborne() {
                air[u.cell().index(grid)] = true;
            } else {
                for t in u.ground_cells() {
                    ground[t.index(grid)] = true;
                }
            }
        }
        self.fly(&mut ground, &mut air);
        self.approach();
        self.field.advance(self.units, reserved);
        self.collect_passengers(events);
        self.disembark(reserved, events);
    }

    /// Air routes ignore terrain and ground occupancy. Touch down one tick
    /// after arrival. A blocked landing cell keeps the glider hovering.
    fn fly(&mut self, ground: &mut [bool], air: &mut [bool]) {
        let grid = self.field.map.grid();
        let mut frontier = VecDeque::new();
        for u in self.units.iter_mut() {
            let at = u.cell();
            let Some(flight) = &mut u.flight else {
                continue;
            };
            if let Some(goal) = u.goal {
                if !flight.airborne && air[at.index(grid)] {
                    u.finish_step(at, at, goal);
                    continue;
                }
                if !flight.airborne {
                    ground[at.index(grid)] = false;
                }
                flight.airborne = true;
                air[at.index(grid)] = false;
                let next = route(grid, at, goal, air, &mut frontier);
                air[next.index(grid)] = true;
                u.position = next.into();
                u.finish_step(at, next, goal);
            } else if flight.airborne && !ground[at.index(grid)] {
                flight.airborne = false;
                ground[at.index(grid)] = true;
                air[at.index(grid)] = false;
            }
        }
    }

    /// Follow the latest position, even while the destination is airborne.
    fn approach(&mut self) {
        for i in 0..self.units.len() {
            let Some(target) = self.units[i].boarding else {
                continue;
            };
            let Ok(j) = self.units.binary_search_by_key(&target, |u| u.id) else {
                self.units[i].redirect(None, false);
                continue;
            };
            let at = self.units[j].cell();
            let u = &mut self.units[i];
            u.goal = (u.cell().distance(at) > 1).then_some(at);
        }
    }

    /// Remove boarded actors from vision, collision, repair and combat together.
    fn collect_passengers(&mut self, events: &mut Vec<Event>) {
        let mut i = 0;
        while i < self.units.len() {
            let u = &self.units[i];
            if u.crossing.is_none()
                && let Some(target) = u.boarding
                && let Ok(j) = self.units.binary_search_by_key(&target, |a| a.id)
                && u.cell().distance(self.units[j].cell()) <= 1
                && let Some(flight) = self.units[j].flight.as_deref()
                && !flight.airborne
                && !flight.unloading
            {
                let passenger = Passenger {
                    id: u.id,
                    kind: u.kind,
                    health: u.health,
                };
                events.push(Event::Boarded(u.owner.into(), u.id.0, target.0));
                self.units[j]
                    .flight
                    .as_mut()
                    .expect("checked above")
                    .cargo
                    .push(passenger);
                self.units.remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Allocate free adjacent cells in row order. Partial unloads retry on
    /// later ticks. Reinsert by original ID to preserve simulation ordering.
    fn disembark(&mut self, reserved: &[Tile], events: &mut Vec<Event>) {
        if !self
            .units
            .iter()
            .any(|u| u.flight.as_deref().is_some_and(Flight::unloading))
        {
            return;
        }
        let grid = self.field.map.grid();
        let mut occupied = vec![false; grid.area()];
        for &t in reserved {
            occupied[t.index(grid)] = true;
        }
        for u in self.units.iter().filter(|u| !u.airborne()) {
            for t in u.ground_cells() {
                occupied[t.index(grid)] = true;
            }
        }
        let mut returning = Vec::new();
        for carrier in self.units.iter_mut() {
            let Some(flight) = &mut carrier.flight else {
                continue;
            };
            if !flight.unloading || flight.airborne {
                continue;
            }
            let Tile(x, y) = carrier.position.tile();
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let at = Tile(x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    if flight.cargo.is_empty()
                        || !self.field.map.passable(at)
                        || occupied[at.index(grid)]
                    {
                        continue;
                    }
                    let passenger = flight.cargo.remove(0);
                    occupied[at.index(grid)] = true;
                    events.push(Event::Unloaded(
                        carrier.owner.into(),
                        passenger.id.0,
                        carrier.id.0,
                        at,
                    ));
                    returning.push(passenger.deploy(carrier.owner, at, self.field.subcells));
                }
            }
            flight.unloading = !flight.cargo.is_empty();
        }
        for u in returning {
            let index = self.units.partition_point(|other| other.id < u.id);
            self.units.insert(index, u);
        }
    }
}

impl Passenger {
    /// Disembark idle, with no route back to the loading point.
    fn deploy(self, owner: PlayerId, at: Tile, subcells: bool) -> Unit {
        Unit {
            id: self.id,
            owner,
            kind: self.kind,
            health: self.health,
            position: self.kind.spawn_position(at, subcells),
            crossing: None,
            goal: None,
            pending: VecDeque::new(),
            retries: None,
            boarding: None,
            flight: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scenario;

    /// A glider surrounded by four candidates with different place costs.
    fn assembly() -> World {
        let mut world = World::initial(Scenario::Skirmish, 9);
        world.units[0].position = Tile(9, 10).into();
        for (id, kind, at) in [
            (3, UnitKind::Glider, Tile(10, 10)),
            (4, UnitKind::Scout, Tile(10, 9)),
            (5, UnitKind::Striker, Tile(10, 11)),
            (6, UnitKind::SysTech, Tile(11, 10)),
        ] {
            let mut u = Passenger {
                id: UnitId(id),
                kind,
                health: Health(8),
            }
            .deploy(PlayerId::Blue, at, false);
            if kind == UnitKind::Glider {
                u.flight = Some(Box::default());
            }
            world.units.push(u);
        }
        world
    }

    #[test]
    fn reservations_and_loaded_places_share_the_same_limit() {
        let mut w = assembly();
        for id in [1, 4, 5] {
            assert!(w.board(0, id, 3));
        }
        assert!(!w.board(0, 6, 3));
        w.battle_view().unwrap().collect_passengers(&mut vec![]);
        assert_eq!(w.flight(0, 3).unwrap().used(), 10);
        assert!(!w.board(0, 6, 3));
        assert!(w.request_unload(0, 3));
        // Reserve every exit except one. Remaining passengers must wait.
        let blocked = [
            Tile(9, 9),
            Tile(10, 9),
            Tile(11, 9),
            Tile(9, 10),
            Tile(11, 10),
            Tile(9, 11),
            Tile(10, 11),
        ];
        w.battle_view().unwrap().disembark(&blocked, &mut vec![]);
        assert_eq!(w.tile(1), Some((11, 11)));
        let f = w.flight(0, 3).unwrap();
        assert_eq!(f.used(), 7);
        assert!(f.unloading());
        w.battle_view().unwrap().disembark(&[], &mut vec![]);
        assert_eq!(w.flight(0, 3).unwrap().used(), 0);
        assert_eq!(w.health(5), Some(8));
        assert_eq!(w.unit_kind(5), Some(UnitKind::Striker));
        assert!(w.units.windows(2).all(|pair| pair[0].id < pair[1].id));
    }

    #[test]
    fn loss_of_glider_removes_cargo_exactly_once() {
        let mut w = assembly();
        for id in [1, 4, 5] {
            assert!(w.board(0, id, 3));
        }
        w.battle_view().unwrap().collect_passengers(&mut vec![]);
        w.owned_unit(0, 6).unwrap().position = Tile(3, 3).into();
        w.owned_unit(1, 2).unwrap().position = Tile(11, 10).into();
        w.owned_unit(0, 3).unwrap().health = Health(1);
        let mut events = vec![];
        w.battle_view().unwrap().combat(&mut events);
        for id in [1, 3, 4, 5] {
            assert_eq!(w.unit_kind(id), None);
            assert_eq!(
                events
                    .iter()
                    .filter(|e| **e == Event::Destroyed(id))
                    .count(),
                1
            );
        }
    }
}
