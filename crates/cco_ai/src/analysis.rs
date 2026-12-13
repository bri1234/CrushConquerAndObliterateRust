//! Grid analysis for the Basin production rules.
use cco_core::{Faction, MIRROR, Map, Product, SIDE, Skirmish, Terrain, Tile};
use std::collections::VecDeque;

/// Static routing and foundation information shared across strategies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Analysis {
    pub distance: u16,
    pub narrow: bool,
    pub pads: [bool; 2],
    pub home: Tile,
}

/// Grid distance without diagonal movement.
pub fn distance(a: Tile, b: Tile) -> u16 {
    u16::from(a.0.abs_diff(b.0)) + u16::from(a.1.abs_diff(b.1))
}

impl Analysis {
    /// Flood from the starting scout, excluding service lanes and pads.
    pub fn scan(map: &Map, p: u8) -> Result<Self, &'static str> {
        Self::for_factions(map, p, MIRROR)
    }

    /// Evaluate routes and construction using the selected factions' reservations.
    pub fn for_factions(map: &Map, p: u8, factions: [Faction; 2]) -> Result<Self, &'static str> {
        if p > 1 || map.validate_duel().is_err() {
            return Err("invalid Basin layout");
        }
        let reserved = Skirmish::reserved_for(factions);
        let open = |t| map.passable(t) && !reserved.contains(&t);
        let start = map.spawns()[p as usize].at;
        let end = map.spawns()[1 - p as usize].at;
        let mut depth = [[u16::MAX; SIDE as usize]; SIDE as usize];
        depth[start.1 as usize][start.0 as usize] = 0;
        let mut queue = VecDeque::from([start]);
        while let Some(t) = queue.pop_front() {
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = Tile(t.0.wrapping_add_signed(dx), t.1.wrapping_add_signed(dy));
                if !open(next) {
                    continue;
                }
                let d = depth[t.1 as usize][t.0 as usize] + 1;
                let slot = &mut depth[next.1 as usize][next.0 as usize];
                if *slot == u16::MAX {
                    *slot = d;
                    queue.push_back(next);
                }
            }
        }
        let reachable = |t: Tile| depth[t.1 as usize][t.0 as usize] != u16::MAX;
        let pads = [Product::Converter, Product::Factory].map(|item| {
            let (Tile(x, y), size) = factions[p as usize].foundation(item, p).unwrap();
            (x..x + size)
                .all(|i| (y..y + size).all(|j| map.terrain(Tile(i, j)) == Some(Terrain::Sand)))
        });
        if !reachable(end) || !reachable(if p == 0 { Tile(8, 14) } else { Tile(15, 9) }) {
            return Err("isolated scout or factory exit");
        }
        let narrow = (0..SIDE)
            .filter(|&y| reachable(Tile(11, y)) && reachable(Tile(12, y)))
            .count()
            < 4;
        let base = map.bases()[p as usize];
        Ok(Self {
            distance: depth[end.1 as usize][end.0 as usize],
            narrow,
            pads,
            home: Tile(base.at.0 + 1, base.at.1 + 1),
        })
    }
}
