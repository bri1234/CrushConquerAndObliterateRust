//! Portable square battlefields with terrain, resources and initial placements.
use crate::{Error, Tile};
use serde::{Deserialize, Serialize};

/// Number of tiles on each side of a version-one battlefield.
pub const SIDE: u8 = 24;
/// Number of cells in a row-major visibility or navigation grid.
pub(crate) const AREA: usize = SIDE as usize * SIDE as usize;

/// Surface and traversal class. Deposits reserve the entire tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Sand,
    Rock,
    Water,
    Oil,
}

/// An initial settlement with a square footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base {
    pub owner: u8,
    pub at: Tile,
    pub size: u8,
}

/// Unit positions in stable ID order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spawn {
    pub owner: u8,
    pub at: Tile,
}

/// Row strings use ASCII IDs. Validate before starting a simulation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Map {
    version: u8,
    rows: Vec<String>,
    bases: Vec<Base>,
    spawns: Vec<Spawn>,
}

impl Tile {
    /// Index a previously checked battlefield coordinate.
    pub(crate) fn index(self) -> usize {
        usize::from(self.1) * usize::from(SIDE) + usize::from(self.0)
    }
    /// Convert a bounded grid offset to a coordinate.
    pub(crate) fn from_index(i: usize) -> Self {
        Self((i % usize::from(SIDE)) as u8, (i / usize::from(SIDE)) as u8)
    }
    /// Manhattan distance without byte overflow.
    pub(crate) fn distance(self, other: Self) -> u16 {
        u16::from(self.0.abs_diff(other.0)) + u16::from(self.1.abs_diff(other.1))
    }
    /// Test containment without overflowing at the edge.
    pub(crate) fn within(self, start: Self, size: u8) -> bool {
        self.0.checked_sub(start.0).is_some_and(|n| n < size)
            && self.1.checked_sub(start.1).is_some_and(|n| n < size)
    }
}

impl Map {
    /// Decode and validate an independently stored map.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let map: Self = serde_json::from_slice(bytes)?;
        map.validate()?;
        Ok(map)
    }

    /// Scatter obstacles on a seeded grid, preserving two connected spawn lanes.
    pub fn generate(mut seed: u64) -> Self {
        let mut rows = vec![];
        for y in 0..SIDE {
            let mut row = String::new();
            for x in 0..SIDE {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                row.push(
                    if (10..=13).contains(&y) || (8..=15).contains(&y) && !(10..=14).contains(&x) {
                        '.'
                    } else {
                        match seed >> 59 {
                            0 => 'o',
                            1..=3 => '#',
                            4..=6 => '~',
                            _ => '.',
                        }
                    },
                );
            }
            rows.push(row);
        }
        let bases = vec![
            Base {
                owner: 0,
                at: Tile(4, 10),
                size: 4,
            },
            Base {
                owner: 1,
                at: Tile(17, 10),
                size: 4,
            },
        ];
        let mut spawns = vec![];
        for owner in 0..=1 {
            for y in 10..=12 {
                spawns.push(Spawn {
                    owner,
                    at: Tile(if owner == 0 { 9 } else { 15 }, y),
                });
            }
        }
        Self {
            version: 1,
            rows,
            bases,
            spawns,
        }
    }

    /// Reject malformed terrain and overlapping or off-map actors.
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.version != 1
            || self.rows.len() != SIDE as usize
            || self
                .rows
                .iter()
                .any(|r| r.len() != SIDE as usize || !r.bytes().all(|c| b".#~o".contains(&c)))
        {
            return Err(Error::Schedule(
                "invalid map version, dimensions or terrain",
            ));
        }
        let mut occupied = [false; AREA];
        for (owner, Tile(x, y), size) in self
            .bases
            .iter()
            .map(|b| (b.owner, b.at, b.size))
            .chain(self.spawns.iter().map(|s| (s.owner, s.at, 1)))
        {
            if owner > 1 || size == 0 || size > SIDE || x > SIDE - size || y > SIDE - size {
                return Err(Error::Schedule("invalid owner or footprint"));
            }
            for j in y..y + size {
                for i in x..x + size {
                    let t = Tile(i, j);
                    if self.terrain(t) != Some(Terrain::Sand)
                        || std::mem::replace(&mut occupied[t.index()], true)
                    {
                        return Err(Error::Schedule("occupied or impassable spawn"));
                    }
                }
            }
        }
        if !(0..=1).all(|p| self.spawns.iter().any(|s| s.owner == p)) {
            return Err(Error::Schedule("missing player spawn"));
        }
        Ok(())
    }

    /// Read the terrain ID, returning None outside the grid.
    pub fn terrain(&self, t: Tile) -> Option<Terrain> {
        match self.rows.get(t.1 as usize)?.as_bytes().get(t.0 as usize)? {
            b'.' => Some(Terrain::Sand),
            b'#' => Some(Terrain::Rock),
            b'~' => Some(Terrain::Water),
            b'o' => Some(Terrain::Oil),
            _ => None,
        }
    }

    /// Static passability excludes all building footprints.
    pub fn passable(&self, t: Tile) -> bool {
        self.terrain(t) == Some(Terrain::Sand) && !self.bases.iter().any(|b| t.within(b.at, b.size))
    }

    /// Authored settlements in file order.
    pub fn bases(&self) -> &[Base] {
        &self.bases
    }
    /// Starting forces in entity ID order.
    pub fn spawns(&self) -> &[Spawn] {
        &self.spawns
    }
}

/// Atomic changes supported by the map editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Paint(Terrain),
    Base(u8, u8),
    Spawn(u8),
    Erase,
}

impl Map {
    /// Start a new editable copy of the bundled skirmish map.
    pub fn basin() -> Self {
        Self::parse(include_bytes!("world/basin.json")).expect("validated Basin map")
    }

    /// Save a complete standalone document in the shared map format.
    pub fn document(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("maps contain only JSON data")
    }

    /// Apply a single validated edit. Failure leaves the previous map intact.
    pub fn edit(&mut self, at: Tile, brush: Brush) -> Result<(), Error> {
        if self.terrain(at).is_none() {
            return Err(Error::Schedule("outside the map"));
        }
        let mut next = self.clone();
        match brush {
            Brush::Paint(t) => {
                let id = match t {
                    Terrain::Sand => ".",
                    Terrain::Water => "~",
                    Terrain::Oil => "o",
                    Terrain::Rock => "#",
                };
                let x = usize::from(at.0);
                next.rows[usize::from(at.1)].replace_range(x..x + 1, id);
            }
            Brush::Base(owner, size) => next.bases.push(Base { owner, at, size }),
            Brush::Spawn(owner) => next.spawns.push(Spawn { owner, at }),
            Brush::Erase => {
                next.bases.retain(|b| !at.within(b.at, b.size));
                next.spawns.retain(|s| s.at != at);
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Check the fixed service lanes, production pads and oil sources used in duel mode.
    pub fn validate_duel(&self) -> Result<(), Error> {
        self.validate()?;
        let original = Self::basin();
        if self.bases != original.bases || self.spawns != original.spawns {
            return Err(Error::Schedule(
                "duels require the original Basin bases and spawns",
            ));
        }
        for t in crate::Skirmish::default().reserved().into_iter().chain([
            Tile(1, 8),
            Tile(22, 15),
            Tile(8, 14),
            Tile(15, 9),
        ]) {
            if self.terrain(t) != original.terrain(t) {
                return Err(Error::Schedule(
                    "keep Basin wells, service lanes, pads and exits clear",
                ));
            }
        }
        Ok(())
    }
}
