//! Construction plans shared by the cursor preview and the authoritative tick.
use super::{World, domain::BuildingKind, navigation::Fog, skirmish::Skirmish};
use crate::{
    Product, ProductionBlockReason, ProductionKind, Tile,
    map::{Grid, distances},
};
use serde::Serialize;
use std::collections::VecDeque;

/// Rejected previews describe a recoverable condition without mutating state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlacementError {
    #[error("No match")]
    NoMatch,
    #[error("Unknown seat")]
    UnknownSeat,
    #[error("Invalid footprint")]
    InvalidFootprint,
    #[error("Site blocked or unseen")]
    Blocked,
    #[error("No visible supply route")]
    NoSupplyRoute,
    #[error("Blocks the crossing")]
    CutsCrossing,
    #[error("Factory needs an exit")]
    NoExit,
    #[error("product unavailable: {0:?}")]
    Unavailable(ProductionBlockReason),
}

/// A paid site replaces a default pad after completion. The service lane runs
/// from the converter dock to the well and stays clear of mobile units.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Site {
    #[serde(rename = "product")]
    pub kind: BuildingKind,
    pub at: Tile,
    pub lane: Vec<Tile>,
}

/// Enumerate cells of a validated square in row-major order.
fn square(Tile(x, y): Tile, size: u8) -> impl Iterator<Item = Tile> {
    (y..y + size).flat_map(move |j| (x..x + size).map(move |i| Tile(i, j)))
}

/// Preserve the original blue exit priority and rotate it for red.
fn exits(grid: Grid, at: Tile, p: u8) -> Vec<Tile> {
    [
        (2, 0),
        (2, 1),
        (1, -1),
        (0, -1),
        (-1, 0),
        (-1, 1),
        (0, 2),
        (1, 2),
    ]
    .into_iter()
    .filter_map(|(x, y)| {
        let (x, y) = if p == 0 { (x, y) } else { (1 - x, 1 - y) };
        let t = Tile(at.0.checked_add_signed(x)?, at.1.checked_add_signed(y)?);
        grid.contains(t).then_some(t)
    })
    .collect()
}

impl Skirmish {
    /// Actual footprint for a queued or finished structure, or its default pad.
    pub fn foundation(&self, p: u8, item: Product) -> Option<(Tile, u8)> {
        let side = self.sides.get(p as usize)?;
        if let Some(site) = side.building(item).map(|b| b.site()) {
            return Some((site.at, side.faction.product(item).size));
        }
        self.layout.foundation(p, side.faction, item)
    }

    /// The available factory perimeter follows the chosen site.
    pub fn exits(&self, p: u8) -> Vec<Tile> {
        self.foundation(p, Product::Factory)
            .map_or_else(Vec::new, |(at, _)| self.producer_exits(p, at))
    }

    /// Enumerate the exits of the specific producer bound to a prepaid job.
    pub(super) fn producer_exits(&self, p: u8, at: Tile) -> Vec<Tile> {
        exits(self.layout.grid(), at, p)
    }

    /// Preview the perimeter of the producer specified by the faction catalog.
    pub fn production_exits(&self, p: u8, item: Product) -> Vec<Tile> {
        let Some(side) = self.sides.get(p as usize) else {
            return vec![];
        };
        let ProductionKind::Mobile { producer, .. } = side.faction.product(item).production else {
            return vec![];
        };
        self.foundation(p, producer.into())
            .map_or_else(Vec::new, |(at, _)| self.producer_exits(p, at))
    }

    /// Keep a default pad clear until its replacement finishes, so cancellation
    /// can always restore the original build option without displacing units.
    fn reservations(&self, except: Option<(u8, Product)>) -> Vec<Tile> {
        let mut cells = Vec::new();
        for p in 0..=1 {
            let side = &self.sides[p as usize];
            for item in [Product::Converter, Product::Factory] {
                if except == Some((p, item)) {
                    continue;
                }
                let replaced = side.built(item) && side.building(item).is_some_and(|b| b.custom);
                if !replaced {
                    let (at, size) = self
                        .layout
                        .foundation(p, side.faction, item)
                        .expect("both basic structures have a default pad");
                    cells.extend(square(at, size));
                    if item == Product::Converter {
                        cells.extend((2..=4).map(|x| self.layout.lane(p, x)));
                    }
                }
            }
            for site in side.custom_sites() {
                cells.extend(square(site.at, side.faction.product(site.kind.into()).size));
                cells.extend_from_slice(&site.lane);
            }
        }
        cells
    }

    /// Exclusions for movement and production on the current battlefield.
    pub fn reserved(&self) -> Vec<Tile> {
        if self.sides.iter().all(|s| s.custom_sites().next().is_none()) {
            self.layout
                .reserved(self.sides.each_ref().map(|s| s.faction))
        } else {
            self.reservations(None)
        }
    }
}

/// Shortest visible tanker lane. Never traverse the oil or structure itself.
fn service(
    grid: Grid,
    well: Tile,
    at: Tile,
    size: u8,
    free: impl Fn(Tile) -> bool,
) -> Option<Vec<Tile>> {
    let mut previous = vec![None; grid.area()];
    previous[well.index(grid)] = Some(well);
    let mut queue = VecDeque::from([well]);
    while let Some(t) = queue.pop_front() {
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Tile(t.0.wrapping_add_signed(dx), t.1.wrapping_add_signed(dy));
            if !grid.contains(next) {
                continue;
            }
            if t != well && next.within(at, size) {
                let mut lane = vec![];
                let mut cursor = t;
                while cursor != well {
                    lane.push(cursor);
                    cursor = previous[cursor.index(grid)]?;
                }
                return Some(lane);
            }
            if previous[next.index(grid)].is_none() && free(next) {
                previous[next.index(grid)] = Some(t);
                queue.push_back(next);
            }
        }
    }
    None
}

impl World {
    /// Validate dependencies, cost, sight, clearance, supply and connectivity.
    /// No credits or cells change until the tick accepts the complete plan.
    pub fn plan_site(&self, p: u8, item: Product, at: Tile) -> Result<Site, PlacementError> {
        let battle = self.skirmish().ok_or(PlacementError::NoMatch)?;
        let side = battle
            .sides
            .get(p as usize)
            .ok_or(PlacementError::UnknownSeat)?;
        let spec = side.faction.product(item);
        let ProductionKind::Structure(kind) = spec.production else {
            return Err(PlacementError::InvalidFootprint);
        };
        let size = spec.size;
        let map = self.map().ok_or(PlacementError::NoMatch)?;
        let grid = map.grid();
        if !grid.fits(at, size) {
            return Err(PlacementError::InvalidFootprint);
        }
        if let Some(reason) = side.blocked(item) {
            return Err(PlacementError::Unavailable(reason));
        }

        let mut blocked = map.blocked();
        for t in battle.reservations(Some((p, item))) {
            blocked[t.index(grid)] = true;
        }
        let starts = [map.spawns()[0].at, map.spawns()[1].at];
        let clear = |t: Tile| {
            self.fog(p, t) == Fog::Visible
                && !starts.contains(&t)
                && !self.units.iter().any(|u| u.occupies(t))
        };
        for t in square(at, size) {
            if !clear(t)
                || blocked[t.index(grid)]
                || !map.terrain(t).is_some_and(crate::Terrain::buildable)
            {
                return Err(PlacementError::Blocked);
            }
            blocked[t.index(grid)] = true;
        }
        let lane = if item == Product::Converter {
            service(grid, battle.layout.well(p), at, size, |t| {
                clear(t) && !blocked[t.index(grid)]
            })
            .ok_or(PlacementError::NoSupplyRoute)?
        } else {
            vec![]
        };
        for t in &lane {
            blocked[t.index(grid)] = true;
        }
        let routes = distances(grid, starts[0], &blocked);
        if routes[starts[1].index(grid)] == u16::MAX {
            return Err(PlacementError::CutsCrossing);
        }
        for seat in 0..=1 {
            let perimeter = if seat == p && item == Product::Factory {
                exits(grid, at, p)
            } else {
                battle.exits(seat)
            };
            let reachable = |t: &Tile| routes[t.index(grid)] != u16::MAX;
            if !perimeter.iter().any(reachable) {
                return Err(PlacementError::NoExit);
            }
            let heavy = if seat == p && item == Product::MacroFactory {
                Some(at)
            } else {
                battle
                    .foundation(seat, Product::MacroFactory)
                    .map(|(at, _)| at)
            };
            if let Some(origin) = heavy
                && !exits(grid, origin, seat).iter().any(reachable)
            {
                return Err(PlacementError::NoExit);
            }
        }
        Ok(Site { kind, at, lane })
    }
}
