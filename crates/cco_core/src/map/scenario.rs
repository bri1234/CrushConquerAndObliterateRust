//! Deterministic two-seat skirmishes on converted terrain. The source layout
//! stays an editor document. No simulation step needs a source file or converter.
use super::{Deployment, Map, Terrain, distances};
use crate::{
    Error, MIRROR, Product, Tile,
    landscape::{Kind, Landscape},
};

/// The most distant pair of recorded starts anchors the camps. With no
/// start markers (campaign terrain) prefer opposite corners.
fn anchors(starts: &[Tile], [width, height]: [u8; 2]) -> [Tile; 2] {
    let mut result = [Tile(0, 0), Tile(width - 1, height - 1)];
    if starts.is_empty() {
        return result;
    }
    // Manhattan extrema are extrema of x+y or x-y. Resolve ties in file order.
    result[0] = starts[0];
    let mut best = 0;
    for sign in [1, -1] {
        let project = |t: &&Tile| i16::from(t.0) + sign * i16::from(t.1);
        let a = *starts.iter().min_by_key(project).unwrap();
        let b = *starts.iter().min_by_key(|t| -project(t)).unwrap();
        if a.distance(b) > best {
            best = a.distance(b);
            result = [a, b];
        }
    }
    result
}

impl Landscape {
    /// Resolve camps, two supply points and the initial scouts. Only the
    /// resolved document enters an authoritative replay or map handshake.
    pub fn skirmish(&self) -> Result<Map, Error> {
        let dim = self.dimensions();
        let [w, h] = dim;
        if w < 8 || h < 10 || (w < 16 && h < 20) {
            return Err(Error::Schedule("not enough space for two 8 by 10 camps"));
        }
        let mut map = Map {
            version: 3,
            rows: (0..h)
                .map(|y| {
                    (0..w)
                        .map(|x| char::from(self.surface(Tile(x, y)).unwrap().code()))
                        .collect()
                })
                .collect(),
            landmarks: self.landmarks().to_vec(),
            bases: vec![],
            spawns: vec![],
        };
        let mut starts = vec![];
        for marker in self.landmarks() {
            let at = Tile((marker.at[0] / 256) as u8, (marker.at[1] / 256) as u8);
            match marker.kind {
                Kind::Start => starts.push(at),
                Kind::Oil => map.oil(at),
            }
        }
        let target = anchors(&starts, dim);
        let [blue, red] =
            [0u8, 1].map(|p| map.candidates(p, target[p as usize], !starts.is_empty()));
        let grid = map.grid();
        let ground = map.blocked();
        let (regions, _) = grid.regions(&ground);
        // Prefer well separated camps. Small islands may only admit a closer pair.
        let preferred = (u16::from(w) + u16::from(h)) / 4;
        for minimum in [preferred, 0] {
            for &a in &blue {
                let scout = Tile(a.0 + 3, a.1);
                for &b in &red {
                    if a.distance(b) < minimum
                        || regions[scout.index(grid)] != regions[Tile(b.0 - 3, b.1).index(grid)]
                    {
                        continue;
                    }
                    let Ok(camps) = Deployment::camps(dim, [a, b]) else {
                        continue;
                    };
                    if !map.connected(camps, &ground) {
                        continue;
                    }
                    map.bases = camps.bases().into();
                    map.spawns = camps.spawns().into();
                    for p in 0..=1 {
                        map.oil(camps.well(p));
                    }
                    map.validate_duel()?;
                    return Ok(map);
                }
            }
        }
        Err(Error::Schedule(
            "no connected pair of camps with usable scout and factory exits",
        ))
    }
}

impl Map {
    /// An oil marker reserves the containing cell, like a native deposit.
    fn oil(&mut self, Tile(x, y): Tile) {
        self.rows[y as usize].replace_range(x as usize..x as usize + 1, "o");
    }

    /// Rank legal sites by start proximity, supply availability and grid order.
    /// A synthetic well carries a distance penalty on maps with authored starts.
    fn candidates(&self, p: u8, goal: Tile, has_starts: bool) -> Vec<Tile> {
        let [w, h] = self.dimensions();
        let mut sites = Vec::new();
        let buildable = |t| self.terrain(t).is_some_and(Terrain::buildable);
        let pad =
            |Tile(x, y), size| (y..y + size).all(|j| (x..x + size).all(|i| buildable(Tile(i, j))));
        for y in 0..=h - 10 {
            for x in 0..=w - 8 {
                let home = Tile(x + 3 + p, y + 4 + p);
                let layout = Deployment::candidate([w, h], home);
                let well = layout.well(p);
                let extra = self.terrain(well) != Some(Terrain::Oil);
                if (extra && !buildable(well))
                    || !pad(layout.bases()[p as usize].at, 3)
                    || !self.passable(layout.spawns()[p as usize].at)
                    || !self.passable(layout.exits(p)[0])
                    || !(2..=4).all(|i| self.passable(layout.lane(p, i)))
                    || ![Product::Converter, Product::Factory]
                        .into_iter()
                        .all(|product| {
                            let (at, size) =
                                layout.foundation(p, MIRROR[p as usize], product).unwrap();
                            pad(at, size)
                        })
                {
                    continue;
                }
                let penalty = if has_starts { 12 } else { 512 };
                sites.push((home.distance(goal) + u16::from(extra) * penalty, home));
            }
        }
        sites.sort_unstable_by_key(|&(score, Tile(x, y))| (score, y, x));
        sites.into_iter().map(|(_, t)| t).collect()
    }

    /// Test the route after reserving both largest camps. No terrain is carved.
    fn connected(&self, camps: Deployment, ground: &[bool]) -> bool {
        let grid = self.grid();
        let mut blocked = ground.to_vec();
        for base in camps.bases() {
            for y in base.at.1..base.at.1 + base.size {
                for x in base.at.0..base.at.0 + base.size {
                    blocked[Tile(x, y).index(grid)] = true;
                }
            }
        }
        for t in camps
            .reserved(MIRROR)
            .into_iter()
            .chain([camps.well(0), camps.well(1)])
        {
            blocked[t.index(grid)] = true;
        }
        let [a, b] = camps.spawns();
        let reach = distances(grid, a.at, &blocked);
        [b.at, camps.exits(0)[0], camps.exits(1)[0]]
            .into_iter()
            .all(|t| reach[t.index(grid)] != u16::MAX)
    }
}
