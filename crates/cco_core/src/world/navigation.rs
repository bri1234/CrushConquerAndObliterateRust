//! Uniform-cost grid traversal and player-specific perception.
use super::{Health, PlayerId, Unit, UnitId, UnitKind, World};
use crate::{Map, Tile, map::Grid};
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
    pub airborne: bool,
    pub id: u32,
    pub owner: u8,
    pub at: Tile,
    /// Offset from the occupied tile center in signed eighths of a tile.
    pub offset: [i8; 2],
}

/// Persistent map and two independent exploration histories.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Field {
    pub(super) map: Map,
    fog: [Vec<Fog>; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) subcells: bool,
}

/// Find the first step of a shortest route. If the destination is blocked,
/// minimize remaining distance, then route length, then row-major index.
pub(super) fn route(
    grid: Grid,
    start: Tile,
    goal: Tile,
    blocked: &[bool],
    queue: &mut VecDeque<(Tile, Tile, u16)>,
) -> Tile {
    if start == goal || (start.distance(goal) == 1 && !blocked[goal.index(grid)]) {
        return goal;
    }
    queue.clear();
    queue.push_back((start, start, 0));
    let mut seen = blocked.to_vec();
    seen[start.index(grid)] = true;
    let mut best = (start.distance(goal), 0, start.index(grid));
    let mut step = start;
    while let Some((at, first, cost)) = queue.pop_front() {
        let score = (at.distance(goal), cost, at.index(grid));
        if score < best {
            best = score;
            step = first;
        }
        if at == goal {
            break;
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Tile(at.0.wrapping_add_signed(dx), at.1.wrapping_add_signed(dy));
            if grid.contains(next) && !seen[next.index(grid)] {
                seen[next.index(grid)] = true;
                queue.push_back((next, if cost == 0 { next } else { first }, cost + 1));
            }
        }
    }
    step
}

/// Add an inclusive circular sight radius to an existing visibility grid.
fn reveal(grid: Grid, fog: &mut [Fog], at: Tile, radius: u8) {
    for y in at.1.saturating_sub(radius)..=at.1.saturating_add(radius).min(grid.height - 1) {
        for x in at.0.saturating_sub(radius)..=at.0.saturating_add(radius).min(grid.width - 1) {
            if x.abs_diff(at.0).pow(2) + y.abs_diff(at.1).pow(2) <= radius.pow(2) {
                fog[Tile(x, y).index(grid)] = Fog::Visible;
            }
        }
    }
}

impl Field {
    /// Surviving watchtowers supplement normal unit and base vision.
    pub(super) fn watch(&mut self, player: usize, at: Tile, radius: u8) {
        reveal(self.map.grid(), &mut self.fog[player], at, radius);
    }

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
                self.map.grid(),
                &mut self.fog[base.owner as usize],
                Tile(base.at.0 + r, base.at.1 + r),
                6,
            );
        }
        for unit in units {
            reveal(
                self.map.grid(),
                &mut self.fog[unit.owner as usize],
                unit.cell(),
                6,
            );
        }
    }

    /// Resolve steps in ID order, immediately reserving each accepted tile.
    pub(super) fn advance(&mut self, units: &mut [Unit], reserved: &[Tile]) {
        if self.subcells {
            self.advance_subcells(units, reserved);
            self.update(units);
            return;
        }
        if !units.iter().any(|u| u.goal.is_some()) {
            return;
        }
        let grid = self.map.grid();
        let mut occupied = self.map.blocked();
        for t in reserved {
            occupied[t.index(grid)] = true;
        }
        for u in units.iter() {
            if !u.airborne() {
                occupied[u.cell().index(grid)] = true;
            }
        }
        // All actors move serially. The same allocation serves every search.
        let mut frontier = VecDeque::new();
        for u in units.iter_mut() {
            if u.flight.is_some() {
                continue;
            }
            let Some(goal) = u.goal else { continue };
            let start = u.cell();
            occupied[start.index(grid)] = false;
            let next = route(grid, start, goal, &occupied, &mut frontier);
            occupied[next.index(grid)] = true;
            u.position = next.into();
            u.finish_step(start, next, goal);
        }
        self.update(units);
    }
}

impl World {
    /// Only newly created games and recordings using ruleset 3 opt in.
    pub(crate) fn set_subcells(&mut self, enabled: bool) {
        if let Some(field) = &mut self.field {
            field.subcells = enabled;
        }
    }

    /// Whether this match supports four SysTech slots per cell.
    pub fn subcells(&self) -> bool {
        self.field.as_ref().is_some_and(|f| f.subcells)
    }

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
                crossing: None,
                goal: None,
                retries: None,
                pending: Default::default(),
                flight: None,
                boarding: None,
                health: Health(10),
            })
            .collect();
        let grid = map.grid();
        let mut field = Field {
            map,
            subcells: false,
            fog: std::array::from_fn(|_| vec![Fog::Unknown; grid.area()]),
        };
        field.update(&self.units);
        self.field = Some(field);
    }

    /// Check dynamic occupancy, identity and visibility against the original map.
    pub(crate) fn valid_field(&self, original: &Self) -> bool {
        let (Some(field), Some(expected)) = (&self.field, &original.field) else {
            return false;
        };
        let grid = expected.map.grid();
        if field.subcells != expected.subcells
            || field.map != expected.map
            || self.units.len() != expected.map.spawns().len()
            || field.fog.iter().any(|g| g.len() != grid.area())
        {
            return false;
        }
        let mut occupied = vec![false; grid.area()];
        for (u, s) in self.units.iter().zip(&original.units) {
            let at = u.cell();
            if u.owner != s.owner
                || u.id != s.id
                || u.flight.is_some()
                || u.boarding.is_some()
                || !u.valid_route(grid)
                || u.health != Health(10)
                || !field.map.passable(at)
                || !u.valid_crossing(field, &mut occupied)
                || std::mem::replace(&mut occupied[at.index(grid)], true)
            {
                return false;
            }
        }
        let mut check = Field {
            map: field.map.clone(),
            subcells: field.subcells,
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
        let Some(grid) = self.map().map(Map::grid) else {
            return Fog::Unknown;
        };
        if !grid.contains(at) {
            return Fog::Unknown;
        }
        self.field
            .as_ref()
            .and_then(|f| f.fog.get(player as usize))
            .map_or(Fog::Unknown, |g| g[at.index(grid)])
    }

    /// Shared source of visible contacts for rendering, input and radar.
    pub fn contacts(&self, player: u8) -> impl Iterator<Item = Contact> + '_ {
        self.units.iter().filter_map(move |u| {
            let at = u.cell();
            (self.fog(player, at) == Fog::Visible).then_some(Contact {
                id: u.id.0,
                owner: u.owner.into(),
                kind: u.kind,
                airborne: u.airborne(),
                at,
                offset: u.offset(),
            })
        })
    }

    /// Check every cell of a square foundation against terrain and live units.
    pub fn can_place(&self, at: Tile, size: u8) -> bool {
        let Some(map) = self.map() else { return false };
        map.grid().fits(at, size)
            && (at.1..at.1 + size).all(|y| {
                (at.0..at.0 + size).all(|x| {
                    map.passable(Tile(x, y))
                        && map
                            .terrain(Tile(x, y))
                            .is_some_and(crate::Terrain::buildable)
                })
            })
            && !self
                .battle
                .as_ref()
                .is_some_and(|b| b.reserved().iter().any(|t| t.within(at, size)))
            && !self
                .units
                .iter()
                .any(|u| u.ground_cells().any(|t| t.within(at, size)))
    }
}
