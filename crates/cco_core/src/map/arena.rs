//! Skirmish terrain and settlement positions.
use super::{Base, Grid, Map, SIDE, Spawn, Terrain};
use crate::{Error, Faction, MIRROR, Product, Tile};
use serde::{Deserialize, Serialize};

/// Validated supply and production coordinates for both seats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deployment(Layout);

/// Keep the original scalar in old checkpoints. Other grids need two origins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum Layout {
    River(i8),
    Camps {
        homes: [Tile; 2],
        dimensions: [u8; 2],
    },
}

impl Default for Deployment {
    fn default() -> Self {
        Self(Layout::River(0))
    }
}

/// Rotate a cell about the center of the grid.
fn opposite(Tile(x, y): Tile) -> Tile {
    Tile(SIDE - 1 - x, SIDE - 1 - y)
}

impl Deployment {
    /// Omit the zero offset from legacy state hashes and snapshots.
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Convert a reference coordinate in the blue camp to a world tile.
    fn at(self, seat: u8, x: u8, y: u8) -> Tile {
        let home = match self.0 {
            Layout::River(offset) => {
                let t = Tile(
                    x,
                    y.checked_add_signed(offset).expect("bounded camp offset"),
                );
                return if seat == 0 { t } else { opposite(t) };
            }
            Layout::Camps { homes, .. } => homes[seat as usize],
        };
        let sign = if seat == 0 { 1 } else { -1 };
        Tile(
            home.0.wrapping_add_signed(sign * (x as i8 - 4)),
            home.1.wrapping_add_signed(sign * (y as i8 - 11)),
        )
    }

    pub(crate) fn grid(self) -> Grid {
        let [width, height] = match self.0 {
            Layout::River(_) => [SIDE; 2],
            Layout::Camps { dimensions, .. } => dimensions,
        };
        Grid { width, height }
    }

    /// Target of an assault and center of the headquarters footprint.
    pub fn home(self, seat: u8) -> Tile {
        self.at(seat, 4, 11)
    }

    /// Source at the outer end of the service lane.
    pub fn well(self, seat: u8) -> Tile {
        self.at(seat, 1, 8)
    }

    /// One of three exclusive cells between the well and converter.
    pub(crate) fn lane(self, seat: u8, x: u8) -> Tile {
        self.at(seat, x, 8)
    }

    /// Northwest footprint corner after rotation. Compact pumps touch the lane.
    pub fn foundation(self, seat: u8, faction: Faction, item: Product) -> Option<(Tile, u8)> {
        let size = faction.product(item).size;
        let (x, y) = match item {
            Product::Converter => (5, 9 - size),
            Product::Factory => (6, 14),
            _ => return None,
        };
        let corner = if seat == 0 { 0 } else { size - 1 };
        Some((self.at(seat, x + corner, y + corner), size))
    }

    /// Factory deployment in priority order, beginning at the required exit.
    pub fn exits(self, seat: u8) -> [Tile; 8] {
        [
            (8, 14),
            (8, 15),
            (7, 13),
            (6, 13),
            (5, 14),
            (5, 15),
            (6, 16),
            (7, 16),
        ]
        .map(|(x, y)| self.at(seat, x, y))
    }

    /// Permanent exclusions shared by movement, construction and AI planning.
    pub fn reserved(self, factions: [Faction; 2]) -> Vec<Tile> {
        let mut tiles = Vec::with_capacity(22);
        for p in 0..=1 {
            for product in [Product::Converter, Product::Factory] {
                let (Tile(x, y), size) = self.foundation(p, factions[p as usize], product).unwrap();
                for i in x..x + size {
                    for j in y..y + size {
                        tiles.push(Tile(i, j));
                    }
                }
            }
            tiles.extend((2..=4).map(|x| self.lane(p, x)));
        }
        tiles
    }

    /// Keep blue first to preserve scout IDs across edit, play and replay.
    pub(super) fn bases(self) -> [Base; 2] {
        [0, 1].map(|owner| {
            let Tile(x, y) = self.home(owner);
            Base {
                owner,
                at: Tile(x - 1, y - 1),
                size: 3,
            }
        })
    }

    /// Scouts start on the open approach to each headquarters.
    pub(super) fn spawns(self) -> [Spawn; 2] {
        [0, 1].map(|owner| Spawn {
            owner,
            at: self.at(owner, 7, 11),
        })
    }
}

impl Map {
    /// Validate both settlements and recover their layout from the map alone.
    /// The largest footprints must fit even if a player switches factions later.
    pub fn validate_duel(&self) -> Result<Deployment, Error> {
        self.validate()?;
        let [blue, red] = self.bases.as_slice() else {
            return Err(Error::Schedule("expected two headquarters"));
        };
        if blue.size != 3 || red.size != 3 {
            return Err(Error::Schedule("expected 3 by 3 headquarters"));
        }
        let dimensions = self.dimensions();
        let homes = [blue, red].map(|b| Tile(b.at.0 + 1, b.at.1 + 1));
        let layout = Deployment::camps(dimensions, homes)?;
        if self.bases != layout.bases() || self.spawns != layout.spawns() {
            return Err(Error::Schedule("check headquarters and scout positions"));
        }
        for p in 0..=1 {
            for product in [Product::Converter, Product::Factory] {
                let (Tile(x, y), size) = layout.foundation(p, MIRROR[p as usize], product).unwrap();
                for j in y..y + size {
                    for i in x..x + size {
                        if !self.terrain(Tile(i, j)).is_some_and(Terrain::buildable) {
                            return Err(Error::Schedule("unbuildable production pad"));
                        }
                    }
                }
            }
        }
        if layout
            .reserved(MIRROR)
            .into_iter()
            .any(|t| !self.passable(t))
            || (0..=1).any(|p| {
                self.terrain(layout.well(p)) != Some(Terrain::Oil)
                    || !self.passable(layout.exits(p)[0])
            })
        {
            return Err(Error::Schedule(
                "check wells, service lanes, pads and exits",
            ));
        }
        Ok(layout)
    }
}

/// SplitMix64 with wrapping arithmetic for identical results in every build.
struct Stream(u64);

impl Stream {
    /// Select a value in 0..limit for a terrain feature.
    fn pick(&mut self, limit: u8) -> u8 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % u64::from(limit)) as u8
    }
}

impl Map {
    /// Generate a complete duel from any seed without retries or external data.
    /// Every obstacle and clearing is paired by rotation, including the fords.
    pub fn arena(seed: u64) -> Self {
        let mut rng = Stream(seed);
        let layout = Deployment(Layout::River(rng.pick(9) as i8 - 4));
        let mut grid = [['.'; SIDE as usize]; SIDE as usize];
        let mut paint = |t, terrain| {
            for Tile(x, y) in [t, opposite(t)] {
                grid[y as usize][x as usize] = terrain;
            }
        };

        // Small lakes and rocky ridges along the banks.
        for _ in 0..18 {
            let at = Tile(rng.pick(11), rng.pick(SIDE));
            let radius = 1 + rng.pick(2);
            let surface = if rng.pick(4) == 0 { '~' } else { '#' };
            for y in at.1.saturating_sub(radius)..=(at.1 + radius).min(SIDE - 1) {
                for x in at.0.saturating_sub(radius)..=at.0 + radius {
                    if Tile(x, y).distance(at) <= radius.into() {
                        paint(Tile(x, y), surface);
                    }
                }
            }
        }
        // Keep the channel continuous until the crossings are carved.
        for y in 0..SIDE {
            for x in 10 - rng.pick(2)..=11 {
                paint(Tile(x, y), '~');
            }
        }
        // Clear all pads, tanker cells, exit alternatives and the scout approach.
        for y in 7..=16 {
            for x in 1..=8 {
                paint(layout.at(0, x, y), '.');
            }
        }
        paint(layout.well(0), 'o');

        // Both factories connect to the same two north-south roads. Each ford
        // spans both roads, so the two scouts can always reach the opposing HQ.
        let ford = 3 + rng.pick(7);
        let width = 1 + rng.pick(3);
        for y in ford.min(7)..=20 {
            for x in 8..=9 {
                paint(Tile(x, y), '.');
            }
        }
        for y in ford..ford + width {
            for x in 8..=15 {
                paint(Tile(x, y), '.');
            }
        }
        if rng.pick(2) == 0 {
            for x in 8..=15 {
                paint(Tile(x, 11), '.');
            }
        }

        Self {
            version: 1,
            landmarks: vec![],
            rows: grid
                .into_iter()
                .map(|row| row.into_iter().collect())
                .collect(),
            bases: layout.bases().into(),
            spawns: layout.spawns().into(),
        }
    }
}

impl Deployment {
    /// Evaluate one orientation in a bounded eight by ten cell envelope.
    /// The second camp is a placeholder until the pair passes validation.
    pub(super) fn candidate(dimensions: [u8; 2], home: Tile) -> Self {
        Self(Layout::Camps {
            homes: [home; 2],
            dimensions,
        })
    }

    /// Each camp needs an 8 by 10 envelope. Red faces the opposite direction.
    pub(super) fn camps(dimensions: [u8; 2], homes: [Tile; 2]) -> Result<Self, Error> {
        let [width, height] = dimensions.map(i16::from);
        let [a, b] = homes;
        let x = i16::from(a.0) - 3;
        let y = i16::from(a.1) - 4;
        let u = i16::from(b.0) - 4;
        let v = i16::from(b.1) - 5;
        if x.min(u) < 0
            || y.min(v) < 0
            || x.max(u) + 8 > width
            || y.max(v) + 10 > height
            || (x.abs_diff(u) < 8 && y.abs_diff(v) < 10)
        {
            return Err(Error::Schedule("camp outside the map or overlapping"));
        }
        if dimensions == [SIDE; 2] && a.0 == 4 && (7..=15).contains(&a.1) && b == opposite(a) {
            return Ok(Self(Layout::River(a.1 as i8 - 11)));
        }
        Ok(Self(Layout::Camps { homes, dimensions }))
    }
}

impl Map {
    /// A seeded rectangular skirmish with clear camp approaches and a
    /// connecting east-west road. The original generator keeps its own seeds.
    pub fn rectangle(seed: u64, width: u8, height: u8) -> Result<Self, Error> {
        if width < 18 || height < 10 {
            return Err(Error::Schedule(
                "rectangular generator requires at least 18 by 10 tiles",
            ));
        }
        let mut rng = Stream(seed);
        let y = 4 + rng.pick(height - 9);
        let layout = Deployment::camps(
            [width, height],
            [Tile(3, y), Tile(width - 4, y.max(5).min(height - 5))],
        )?;
        let mut rows = vec![];
        for j in 0..height {
            let mut row = String::new();
            for i in 0..width {
                let t = Tile(i, j);
                row.push(if t == layout.well(0) || t == layout.well(1) {
                    'o'
                } else if i < 8 || i >= width - 8 || j.abs_diff(y) <= 2 {
                    '.'
                } else {
                    match rng.pick(16) {
                        0 => '~',
                        1 => '#',
                        _ => '.',
                    }
                });
            }
            rows.push(row);
        }
        let map = Self {
            version: 1,
            landmarks: vec![],
            rows,
            bases: layout.bases().into(),
            spawns: layout.spawns().into(),
        };
        map.validate_duel()?;
        Ok(map)
    }
}
