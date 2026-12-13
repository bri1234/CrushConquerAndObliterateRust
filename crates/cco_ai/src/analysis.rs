//! Grid analysis for skirmish production rules.
use cco_core::{Faction, MIRROR, Map, Product, Terrain, Tile};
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
        if p > 1 {
            return Err("invalid seat");
        }
        let layout = map.validate_duel().map_err(|_| "invalid skirmish layout")?;
        let reserved = layout.reserved(factions);
        let open = |t| map.passable(t) && !reserved.contains(&t);
        let start = map.spawns()[p as usize].at;
        let end = map.spawns()[1 - p as usize].at;
        let [width, height] = map.dimensions();
        let mut depth = vec![vec![u16::MAX; width as usize]; height as usize];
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
            let (Tile(x, y), size) = layout.foundation(p, factions[p as usize], item).unwrap();
            (x..x + size).all(|i| {
                (y..y + size).all(|j| map.terrain(Tile(i, j)).is_some_and(Terrain::buildable))
            })
        });
        if !reachable(end) || !reachable(layout.exits(p)[0]) {
            return Err("isolated scout or factory exit");
        }
        let narrow = (0..height)
            .filter(|&y| reachable(Tile(width / 2 - 1, y)) && reachable(Tile(width / 2, y)))
            .count()
            < 4;
        Ok(Self {
            distance: depth[end.1 as usize][end.0 as usize],
            narrow,
            pads,
            home: layout.home(p),
        })
    }
}
