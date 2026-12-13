//! Ruleset 3 ground movement. An edge takes two ticks. Its endpoints
//! remain reserved between ticks, even when a new order replaces the goal.
use super::{
    PlayerId, Position, Tile, Unit, UnitKind,
    navigation::{Field, route},
};
use crate::ONE;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// C# UnitSubCell fill order. A quadrant center sits one quarter tile from
/// the anchor on both axes. Coordinates at the northwest map edge can be negative.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum Slot {
    NorthWest,
    SouthEast,
    NorthEast,
    SouthWest,
}

impl Slot {
    const ORDER: [Self; 4] = [
        Self::NorthWest,
        Self::SouthEast,
        Self::NorthEast,
        Self::SouthWest,
    ];

    fn offset(self) -> (i64, i64) {
        let q = ONE / 4;
        match self {
            Self::NorthWest => (-q, -q),
            Self::SouthEast => (q, q),
            Self::NorthEast => (q, -q),
            Self::SouthWest => (-q, q),
        }
    }

    /// The low nibble belongs to blue, the high nibble to red.
    fn bit(self, owner: PlayerId) -> u8 {
        1 << (self as u8 + 4 * u8::from(owner))
    }
}

/// An uninterruptible edge. Stops and redirects take effect at its far end.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Crossing {
    from: Tile,
    to: Tile,
    slot: Option<Slot>,
}

impl Position {
    fn anchor(at: Tile, slot: Option<Slot>) -> Self {
        let Self(x, y) = at.into();
        let (dx, dy) = slot.map_or((0, 0), Slot::offset);
        Self(x + dx, y + dy)
    }

    /// Exact at 32.32 precision because every endpoint is a multiple of 1/4.
    fn halfway(self, other: Self) -> Self {
        Self((self.0 + other.0) / 2, (self.1 + other.1) / 2)
    }
}

impl UnitKind {
    /// Friendly ground personnel can share a destination quadrant.
    pub(super) fn small(self) -> bool {
        matches!(self, Self::SysTech | Self::Seeder)
    }

    pub(in crate::world) fn spawn_position(self, t: Tile, subcells: bool) -> Position {
        Position::anchor(t, (subcells && self.small()).then_some(Slot::NorthWest))
    }
}

impl Unit {
    /// Vision and combat use the departure cell until arrival. At rest,
    /// round the quadrant center to its containing tile, including tile zero.
    pub(super) fn cell(&self) -> Tile {
        if let Some(step) = self.crossing {
            return step.from;
        }
        if !self.kind.small() {
            return self.position.tile();
        }
        let round = |x: i64| ((x + ONE / 2) >> 32) as u8;
        Tile(round(self.position.0), round(self.position.1))
    }

    /// Exact renderer offset with no floating point conversion in the core.
    pub(super) fn offset(&self) -> [i8; 2] {
        let Position(x, y) = self.cell().into();
        [
            ((self.position.0 - x) / (ONE / 8)) as i8,
            ((self.position.1 - y) / (ONE / 8)) as i8,
        ]
    }

    /// Landing, unloading, production and building placement must respect
    /// both ends of a crossing, including before the movement phase runs.
    pub(super) fn ground_cells(&self) -> impl Iterator<Item = Tile> {
        (!self.airborne())
            .then(|| self.cell())
            .into_iter()
            .chain(self.crossing.map(|s| s.to))
    }

    pub(super) fn occupies(&self, t: Tile) -> bool {
        self.ground_cells().any(|cell| cell == t)
    }

    /// Navigation saves contain only whole-tile scouts. Skirmish saves
    /// are independently re-simulated and compared before installation.
    pub(super) fn valid_crossing(&self, field: &Field, occupied: &mut [bool]) -> bool {
        let Some(step) = self.crossing else {
            return self.position == self.cell().into();
        };
        field.subcells
            && step.slot.is_none()
            && step.from.distance(step.to) == 1
            && field.map.passable(step.to)
            && self.position == Position::from(step.from).halfway(step.to.into())
            && !std::mem::replace(&mut occupied[step.to.index(field.map.grid())], true)
    }

    /// The destination is already reserved when a unit reaches mid-edge.
    fn reservation(&self) -> (Tile, Option<Slot>) {
        if let Some(step) = self.crossing {
            return (step.to, step.slot);
        }
        let at = self.cell();
        let slot = if self.kind.small() {
            Slot::ORDER
                .into_iter()
                .find(|&s| Position::anchor(at, Some(s)) == self.position)
        } else {
            None
        };
        (at, slot)
    }
}

/// A nonzero mask is shareable only by personnel of the same owner.
fn available(mask: u8, owner: PlayerId) -> Option<Slot> {
    let own = 0x0f << (u8::from(owner) * 4);
    if mask & !own != 0 {
        return None;
    }
    Slot::ORDER.into_iter().find(|s| mask & s.bit(owner) == 0)
}

impl Field {
    /// Resolve arrivals and new claims in stable entity order. The occupancy
    /// pass uses the end of each committed crossing so a convoy can follow
    /// a departing vehicle but cannot swap through an oncoming one.
    pub(super) fn advance_subcells(&self, units: &mut [Unit], reserved: &[Tile]) {
        if !units
            .iter()
            .any(|u| u.flight.is_none() && (u.goal.is_some() || u.crossing.is_some()))
        {
            return;
        }
        let grid = self.map.grid();
        let mut blocked = self.map.blocked();
        let mut masks = vec![0u8; grid.area()];
        for &t in reserved {
            blocked[t.index(grid)] = true;
        }
        for u in units.iter().filter(|u| !u.airborne()) {
            let (at, slot) = u.reservation();
            let i = at.index(grid);
            blocked[i] = true;
            if let Some(s) = slot {
                masks[i] |= s.bit(u.owner);
            }
        }

        let mut frontier = VecDeque::new();
        for u in units.iter_mut().filter(|u| u.flight.is_none()) {
            if let Some(step) = u.crossing.take() {
                u.position = Position::anchor(step.to, step.slot);
                if let Some(goal) = u.goal {
                    u.finish_step(step.from, step.to, goal);
                }
                continue;
            }
            let Some(goal) = u.goal else {
                continue;
            };
            let from = u.cell();
            let end = goal.index(grid);
            let small = u.kind.small();
            // Share only the destination. Other occupied cells stay obstacles.
            let shared = small && masks[end] != 0 && available(masks[end], u.owner).is_some();
            if shared {
                blocked[end] = false;
            }
            let to = route(grid, from, goal, &blocked, &mut frontier);
            if shared {
                blocked[end] = true;
            }
            if to == from {
                u.finish_step(from, to, goal);
                continue;
            }
            let i = to.index(grid);
            let slot = if small {
                available(masks[i], u.owner)
            } else {
                None
            };
            if let Some(s) = slot {
                masks[i] |= s.bit(u.owner);
            }
            blocked[i] = true;
            u.crossing = Some(Crossing { from, to, slot });
            u.position = u.position.halfway(Position::anchor(to, slot));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Formation, Map, World};

    /// Isolate the allocator from production times and combat range.
    fn team() -> World {
        let map = serde_json::json!({"version":1,"rows":vec![".".repeat(24);24],"bases":[],
            "spawns":[{"owner":0,"at":[1,2]}, {"owner":0,"at":[3,2]},
            {"owner":0,"at":[2,1]}, {"owner":0,"at":[2,3]}, {"owner":0,"at":[4,4]},
            {"owner":1,"at":[20,20]}]});
        let mut w = World::initial(crate::Scenario::Navigation, 17);
        w.populate(Map::parse(&serde_json::to_vec(&map).unwrap()).unwrap());
        w.set_subcells(true);
        for u in &mut w.units {
            u.kind = UnitKind::SysTech;
            u.position = u.kind.spawn_position(u.cell(), true);
        }
        w
    }

    #[test]
    fn compact_group_shares_four_quadrants_and_spills_over() {
        let mut w = team();
        let target = Tile(2, 2);
        let plan = w.formation(0, &[5, 1, 2, 3, 4], target, Formation::Compact);
        assert_eq!(plan.len(), 5);
        assert_ne!(plan[4].1, target);
        for &(id, at) in &plan[..4] {
            assert_eq!(at, target);
            w.units[id as usize - 1].redirect(Some(at), true);
        }
        w.advance(&[]);
        assert!(!w.can_place(target, 1));
        w.advance(&[]);
        let offsets: Vec<_> = w.units[..4].iter().map(Unit::offset).collect();
        assert_eq!(offsets, [[-2, -2], [2, 2], [2, -2], [-2, 2]]);
        assert!(w.units[..4].iter().all(|u| u.cell() == target));
        assert_ne!(
            w.formation(0, &[5], target, Formation::Compact)[0].1,
            target
        );
        w.units[4].redirect(Some(target), true);
        for _ in 0..10 {
            w.advance(&[]);
        }
        assert_ne!(w.units[4].cell(), target);
    }

    #[test]
    fn opponents_and_vehicles_cannot_claim_free_quadrants() {
        for (kind, owner) in [
            (UnitKind::Scout, PlayerId::Blue),
            (UnitKind::SysTech, PlayerId::Red),
        ] {
            let mut w = team();
            let target = Tile(2, 2);
            w.units[0].redirect(Some(target), true);
            let u = &mut w.units[1];
            u.owner = owner;
            u.kind = kind;
            u.position = kind.spawn_position(Tile(3, 2), true);
            u.redirect(Some(target), true);
            for _ in 0..4 {
                w.advance(&[]);
            }
            assert_eq!(w.units[0].cell(), target);
            assert_eq!(w.units[1].cell(), Tile(3, 2));
        }
    }

    #[test]
    fn northwest_slot_at_zero_keeps_its_anchor() {
        let mut w = team();
        let u = &mut w.units[0];
        u.position = u.kind.spawn_position(Tile(0, 0), true);
        assert_eq!(u.cell(), Tile(0, 0));
        assert_eq!(u.offset(), [-2, -2]);
    }
}
