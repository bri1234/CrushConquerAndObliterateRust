//! Uniform-cost grid traversal and player-specific perception.
use super::{Health, PlayerId, Unit, UnitId, UnitKind, World};
use crate::{Map, SIDE, Tile, map::AREA};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Visibility of a map cell to one player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fog {
    Unknown,
    Explored,
    Visible,
}

/// A currently observable unit for the renderer and minimap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    pub kind: UnitKind,
    pub id: u32,
    pub owner: u8,
    pub at: Tile,
}

/// Persistent map and two independent exploration histories.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Field {
    pub(super) map: Map,
    fog: [Vec<Fog>; 2],
}

/// Find the first step of a shortest route. If the destination is blocked,
/// minimize remaining distance, then route length, then row-major index.
fn route(
    start: Tile,
    goal: Tile,
    blocked: &[bool; AREA],
    queue: &mut VecDeque<(Tile, Tile, u16)>,
) -> Tile {
    if start == goal || (start.distance(goal) == 1 && !blocked[goal.index()]) {
        return goal;
    }
    queue.clear();
    queue.push_back((start, start, 0));
    let mut seen = *blocked;
    seen[start.index()] = true;
    let mut best = (start.distance(goal), 0, start.index());
    let mut step = start;
    while let Some((at, first, cost)) = queue.pop_front() {
        let score = (at.distance(goal), cost, at.index());
        if score < best {
            best = score;
            step = first;
        }
        if at == goal {
            break;
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Tile(at.0.wrapping_add_signed(dx), at.1.wrapping_add_signed(dy));
            if next.0 < SIDE && next.1 < SIDE && !seen[next.index()] {
                seen[next.index()] = true;
                queue.push_back((next, if cost == 0 { next } else { first }, cost + 1));
            }
        }
    }
    step
}

/// Add an inclusive circular sight radius to an existing visibility grid.
fn reveal(fog: &mut [Fog], at: Tile, radius: u8) {
    for y in at.1.saturating_sub(radius)..=(at.1 + radius).min(SIDE - 1) {
        for x in at.0.saturating_sub(radius)..=(at.0 + radius).min(SIDE - 1) {
            if x.abs_diff(at.0).pow(2) + y.abs_diff(at.1).pow(2) <= radius.pow(2) {
                fog[Tile(x, y).index()] = Fog::Visible;
            }
        }
    }
}

impl Field {
    /// Retain discovered terrain and discard stale contacts.
    pub(super) fn update(&mut self, units: &[Unit]) {
        for grid in &mut self.fog {
            for tile in grid {
                if *tile == Fog::Visible {
                    *tile = Fog::Explored;
                }
            }
        }
        for base in self.map.bases() {
            let r = base.size / 2;
            reveal(
                &mut self.fog[base.owner as usize],
                Tile(base.at.0 + r, base.at.1 + r),
                6,
            );
        }
        for unit in units {
            reveal(&mut self.fog[unit.owner as usize], unit.position.tile(), 6);
        }
    }

    /// Resolve steps in ID order, immediately reserving each accepted tile.
    pub(super) fn advance(&mut self, units: &mut [Unit], reserved: &[Tile]) {
        if !units.iter().any(|u| u.goal.is_some()) {
            return;
        }
        let mut occupied = std::array::from_fn(|i| !self.map.passable(Tile::from_index(i)));
        for t in reserved {
            occupied[t.index()] = true;
        }
        for u in units.iter() {
            occupied[u.position.tile().index()] = true;
        }
        // All actors move serially. The same allocation serves every search.
        let mut frontier = VecDeque::new();
        for u in units.iter_mut() {
            let Some(goal) = u.goal else { continue };
            let start = u.position.tile();
            occupied[start.index()] = false;
            let next = route(start, goal, &occupied, &mut frontier);
            occupied[next.index()] = true;
            u.position = next.into();
            if next == start
                && next != goal
                && let Some(left) = &mut u.retries
                && *left > 0
            {
                *left -= 1;
                continue;
            }
            if next == goal || next == start {
                u.retries = None;
                u.goal = None;
            }
        }
        self.update(units);
    }
}

impl World {
    /// Bind an already validated map and initialize both players' views.
    pub(crate) fn populate(&mut self, map: Map) {
        self.units = map
            .spawns()
            .iter()
            .enumerate()
            .map(|(i, s)| Unit {
                id: UnitId(i as u32 + 1),
                owner: PlayerId::try_from(s.owner).expect("validated map owner"),
                kind: UnitKind::Scout,
                position: s.at.into(),
                goal: None,
                retries: None,
                health: Health(10),
            })
            .collect();
        let mut field = Field {
            map,
            fog: std::array::from_fn(|_| vec![Fog::Unknown; AREA]),
        };
        field.update(&self.units);
        self.field = Some(field);
    }

    /// Check dynamic occupancy, identity and visibility against the original map.
    pub(crate) fn valid_field(&self, original: &Self) -> bool {
        let (Some(field), Some(expected)) = (&self.field, &original.field) else {
            return false;
        };
        if field.map != expected.map
            || self.units.len() != expected.map.spawns().len()
            || field.fog.iter().any(|g| g.len() != AREA)
        {
            return false;
        }
        let mut occupied = [false; AREA];
        for (u, s) in self.units.iter().zip(&original.units) {
            let at = u.position.tile();
            if u.owner != s.owner
                || u.id != s.id
                || u.retries.is_some_and(|n| n > 12 || u.goal.is_none())
                || u.health != Health(10)
                || !field.map.passable(at)
                || u.position != at.into()
                || u.goal.is_some_and(|g| g.0 >= SIDE || g.1 >= SIDE)
                || std::mem::replace(&mut occupied[at.index()], true)
            {
                return false;
            }
        }
        let mut check = Field {
            map: field.map.clone(),
            fog: field.fog.clone(),
        };
        check.update(&self.units);
        check.fog == field.fog
    }

    /// Static battlefield, if this scenario uses one.
    pub fn map(&self) -> Option<&Map> {
        self.field.as_ref().map(|f| &f.map)
    }

    /// Query one cell without disclosing unseen terrain.
    pub fn fog(&self, player: u8, at: Tile) -> Fog {
        if at.0 >= SIDE || at.1 >= SIDE {
            return Fog::Unknown;
        }
        self.field
            .as_ref()
            .and_then(|f| f.fog.get(player as usize))
            .map_or(Fog::Unknown, |g| g[at.index()])
    }

    /// Shared source of visible contacts for rendering, input and radar.
    pub fn contacts(&self, player: u8) -> impl Iterator<Item = Contact> + '_ {
        self.units.iter().filter_map(move |u| {
            let at = u.position.tile();
            (self.fog(player, at) == Fog::Visible).then_some(Contact {
                id: u.id.0,
                owner: u.owner.into(),
                kind: u.kind,
                at,
            })
        })
    }

    /// Check every cell of a square foundation against terrain and live units.
    pub fn can_place(&self, at: Tile, size: u8) -> bool {
        let Some(map) = self.map() else { return false };
        size > 0
            && size <= SIDE
            && at.0 <= SIDE - size
            && at.1 <= SIDE - size
            && (at.1..at.1 + size).all(|y| (at.0..at.0 + size).all(|x| map.passable(Tile(x, y))))
            && !self
                .battle
                .as_ref()
                .is_some_and(|b| b.reserved().iter().any(|t| t.within(at, size)))
            && !self
                .units
                .iter()
                .any(|u| u.position.tile().within(at, size))
    }
}
