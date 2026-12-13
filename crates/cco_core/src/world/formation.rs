//! Resolve one group gesture into deterministic, individually reachable goals.
use super::World;
use crate::{SIDE, Tile, map::AREA};
use std::{cmp::Reverse, collections::VecDeque};

/// Alignment in map coordinates. Compact grows in square rings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Formation {
    #[default]
    Compact,
    Line,
    Column,
}

impl Formation {
    /// Prefer the requested axis, spilling into adjacent ranks near edges.
    fn rank(self, center: Tile, at: Tile) -> (u8, u16) {
        let x = center.0.abs_diff(at.0);
        let y = center.1.abs_diff(at.1);
        (
            match self {
                Self::Compact => x.max(y),
                Self::Line => y * 6 + x,
                Self::Column => x * 6 + y,
            },
            center.distance(at),
        )
    }
}

/// Shortest static routes from one unit. Mobile actors never disconnect terrain.
pub(super) fn distances(start: Tile, blocked: &[bool; AREA]) -> [u16; AREA] {
    search(start, blocked, &mut VecDeque::new())
}

/// Each search visits a cell at most once. Reuse the frontier across a group.
fn search(start: Tile, blocked: &[bool; AREA], queue: &mut VecDeque<Tile>) -> [u16; AREA] {
    let mut depth = [u16::MAX; AREA];
    depth[start.index()] = 0;
    queue.clear();
    queue.push_back(start);
    while let Some(at) = queue.pop_front() {
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Tile(at.0.wrapping_add_signed(dx), at.1.wrapping_add_signed(dy));
            if next.0 < SIDE
                && next.1 < SIDE
                && !blocked[next.index()]
                && depth[next.index()] == u16::MAX
            {
                depth[next.index()] = depth[at.index()] + 1;
                queue.push_back(next);
            }
        }
    }
    depth
}

/// Sort candidate tiles once per connected region, best rank last. Removal
/// swaps only within the tied tail, so remaining ranks stay ordered.
struct Region {
    candidates: Vec<Tile>,
}

impl Region {
    /// Resolve ties by actual path length, then row-major order. On clear
    /// terrain the Manhattan metric already gives the exact cardinal cost.
    fn claim(
        &mut self,
        shape: Formation,
        center: Tile,
        from: Tile,
        blocked: &[bool; AREA],
        frontier: &mut VecDeque<Tile>,
    ) -> Option<Tile> {
        let last = *self.candidates.last()?;
        let rank = shape.rank(center, last);
        let n = self.candidates.len();
        if n == 1 || shape.rank(center, self.candidates[n - 2]) != rank {
            return self.candidates.pop();
        }
        let depth = blocked
            .contains(&true)
            .then(|| search(from, blocked, frontier));
        let (index, _) = self
            .candidates
            .iter()
            .enumerate()
            .rev()
            .take_while(|&(_, &at)| shape.rank(center, at) == rank)
            .min_by_key(|&(_, &at)| {
                let cost = depth
                    .as_ref()
                    .map_or_else(|| from.distance(at), |d| d[at.index()]);
                (cost, at.index())
            })?;
        Some(self.candidates.swap_remove(index))
    }
}

impl World {
    /// Choose a unique destination per owned unit. Only visible contacts can
    /// displace a slot. Input order and duplicates do not affect the result.
    pub fn formation(
        &self,
        player: u8,
        ids: &[u32],
        center: Tile,
        shape: Formation,
    ) -> Vec<(u32, Tile)> {
        let Some(map) = self.map() else { return vec![] };
        if player > 1 || center.0 >= SIDE || center.1 >= SIDE {
            return vec![];
        }
        let mut blocked = std::array::from_fn(|i| !map.passable(Tile::from_index(i)));
        if let Some(b) = self.skirmish() {
            for at in b.reserved() {
                if self.fog(player, at) == crate::Fog::Visible {
                    blocked[at.index()] = true;
                }
            }
        }
        let mut taken = blocked;
        let mut members = Vec::with_capacity(ids.len().min(self.units.len()));
        let mut flyers = Vec::new();
        let mut selected = ids.to_vec();
        selected.sort_unstable();
        for c in self.contacts(player) {
            if c.owner == player && selected.binary_search(&c.id).is_ok() {
                if c.kind == crate::UnitKind::Glider {
                    flyers.push(c);
                } else {
                    members.push(c);
                }
            } else if !c.airborne {
                taken[c.at.index()] = true;
            }
        }
        // Aircraft can reach a landing site across disconnected terrain.
        // Ground slots retain priority in a mixed selection.
        if !flyers.is_empty() {
            let mut slots = if members.is_empty() {
                vec![]
            } else {
                let ground: Vec<_> = members.iter().map(|u| u.id).collect();
                self.formation(player, &ground, center, shape)
            };
            for &(_, t) in &slots {
                taken[t.index()] = true;
            }
            for flyer in flyers {
                if let Some(i) = (0..AREA).filter(|&i| !taken[i]).min_by_key(|&i| {
                    let at = Tile::from_index(i);
                    (shape.rank(center, at), flyer.at.distance(at), i)
                }) {
                    taken[i] = true;
                    slots.push((flyer.id, Tile::from_index(i)));
                }
            }
            slots.sort_unstable_by_key(|&(id, _)| id);
            return slots;
        }
        // The leading units claim the central slots. Break ties by stable ID.
        members.sort_unstable_by_key(|u| (center.distance(u.at), u.id));
        // A single click does not need region labels or a sorted slot list.
        if let [unit] = members.as_slice() {
            let depth = distances(unit.at, &blocked);
            if !taken[center.index()] && depth[center.index()] != u16::MAX {
                return vec![(unit.id, center)];
            }
            return (0..AREA)
                .filter(|&i| !taken[i] && depth[i] != u16::MAX)
                .min_by_key(|&i| (shape.rank(center, Tile::from_index(i)), depth[i], i))
                .map(|i| (unit.id, Tile::from_index(i)))
                .into_iter()
                .collect();
        }
        let mut result = Vec::with_capacity(members.len());
        let mut labels = [usize::MAX; AREA];
        let mut regions = Vec::new();
        let mut frontier = VecDeque::new();
        for unit in members {
            let start = unit.at.index();
            if labels[start] == usize::MAX {
                // Reachability is symmetric on the static four-neighbor grid.
                let depth = search(unit.at, &blocked, &mut frontier);
                let mut candidates = Vec::new();
                for (i, d) in depth.into_iter().enumerate() {
                    if d != u16::MAX {
                        labels[i] = regions.len();
                        if !taken[i] {
                            candidates.push(Tile::from_index(i));
                        }
                    }
                }
                candidates.sort_unstable_by_key(|&at| Reverse(shape.rank(center, at)));
                regions.push(Region { candidates });
            }
            let region = labels[start];
            if let Some(at) = regions[region].claim(shape, center, unit.at, &blocked, &mut frontier)
            {
                result.push((unit, at, region));
            }
        }
        // Uncross pairs before marching. In a one-cell corridor the leader
        // must continue to the far slot instead of trapping the rear rank.
        for i in 0..result.len() {
            for j in i + 1..result.len() {
                let (a, x, region) = &result[i];
                let (b, y, other) = &result[j];
                let cost = |u: Tile, v: Tile| u.distance(v).pow(2);
                if region == other
                    && cost(a.at, *y) + cost(b.at, *x) < cost(a.at, *x) + cost(b.at, *y)
                {
                    let (left, right) = result.split_at_mut(j);
                    std::mem::swap(&mut left[i].1, &mut right[0].1);
                }
            }
        }
        result.sort_unstable_by_key(|(u, _, _)| u.id);
        result.into_iter().map(|(u, t, _)| (u.id, t)).collect()
    }
}
