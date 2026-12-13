//! Resolve one group gesture into deterministic, individually reachable goals.
use super::World;
use crate::{
    Tile,
    map::{Grid, distances, search},
};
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
    fn rank(self, center: Tile, at: Tile) -> (u16, u16) {
        let x = u16::from(center.0.abs_diff(at.0));
        let y = u16::from(center.1.abs_diff(at.1));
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
        grid: Grid,
        shape: Formation,
        center: Tile,
        from: Tile,
        blocked: &[bool],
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
            .then(|| search(grid, from, blocked, frontier));
        let (index, _) = self
            .candidates
            .iter()
            .enumerate()
            .rev()
            .take_while(|&(_, &at)| shape.rank(center, at) == rank)
            .min_by_key(|&(_, &at)| {
                let cost = depth
                    .as_ref()
                    .map_or_else(|| from.distance(at), |d| d[at.index(grid)]);
                (cost, at.index(grid))
            })?;
        Some(self.candidates.swap_remove(index))
    }
}

impl World {
    /// Choose destinations for owned units. Compact SysTech groups share cells. Only visible contacts can
    /// displace a slot. Input order and duplicates do not affect the result.
    pub fn formation(
        &self,
        player: u8,
        ids: &[u32],
        center: Tile,
        shape: Formation,
    ) -> Vec<(u32, Tile)> {
        let Some(map) = self.map() else { return vec![] };
        let grid = map.grid();
        if player > 1 || !grid.contains(center) {
            return vec![];
        }
        let mut blocked = map.blocked();
        if let Some(b) = self.skirmish() {
            for at in b.reserved() {
                if self.fog(player, at) == crate::Fog::Visible {
                    blocked[at.index(grid)] = true;
                }
            }
        }
        let mut taken = blocked.clone();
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
                taken[c.at.index(grid)] = true;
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
                taken[t.index(grid)] = true;
            }
            for flyer in flyers {
                if let Some(i) = (0..grid.area()).filter(|&i| !taken[i]).min_by_key(|&i| {
                    let at = grid.tile(i);
                    (shape.rank(center, at), flyer.at.distance(at), i)
                }) {
                    taken[i] = true;
                    slots.push((flyer.id, grid.tile(i)));
                }
            }
            slots.sort_unstable_by_key(|&(id, _)| id);
            return slots;
        }
        // The leading units claim the central slots. Break ties by stable ID.
        members.sort_unstable_by_key(|u| (center.distance(u.at), u.id));
        if self.subcells()
            && shape == Formation::Compact
            && !members.is_empty()
            && members.iter().all(|u| u.kind == crate::UnitKind::SysTech)
        {
            // Reserve capacity for unselected friendly technicians. A full-size
            // unit or an opponent always excludes the entire cell.
            let mut used = vec![0u8; grid.area()];
            for c in self.contacts(player).filter(|c| !c.airborne) {
                if c.owner == player && selected.binary_search(&c.id).is_ok() {
                    continue;
                }
                let count = &mut used[c.at.index(grid)];
                if c.owner == player && c.kind == crate::UnitKind::SysTech {
                    *count += 1;
                } else {
                    *count = 4;
                }
            }
            let mut slots = Vec::with_capacity(members.len());
            for unit in members {
                let depth = distances(grid, unit.at, &blocked);
                if let Some(i) = (0..grid.area())
                    .filter(|&i| used[i] < 4 && depth[i] != u16::MAX)
                    .min_by_key(|&i| (shape.rank(center, grid.tile(i)), depth[i], i))
                {
                    used[i] += 1;
                    slots.push((unit.id, grid.tile(i)));
                }
            }
            slots.sort_unstable_by_key(|&(id, _)| id);
            return slots;
        }
        // A single click does not need region labels or a sorted slot list.
        if let [unit] = members.as_slice() {
            let depth = distances(grid, unit.at, &blocked);
            if !taken[center.index(grid)] && depth[center.index(grid)] != u16::MAX {
                return vec![(unit.id, center)];
            }
            return (0..grid.area())
                .filter(|&i| !taken[i] && depth[i] != u16::MAX)
                .min_by_key(|&i| (shape.rank(center, grid.tile(i)), depth[i], i))
                .map(|i| (unit.id, grid.tile(i)))
                .into_iter()
                .collect();
        }
        let mut result = Vec::with_capacity(members.len());
        let mut labels = vec![usize::MAX; grid.area()];
        let mut regions = Vec::new();
        let mut frontier = VecDeque::new();
        for unit in members {
            let start = unit.at.index(grid);
            if labels[start] == usize::MAX {
                // Reachability is symmetric on the static four-neighbor grid.
                let depth = search(grid, unit.at, &blocked, &mut frontier);
                let mut candidates = Vec::new();
                for (i, d) in depth.into_iter().enumerate() {
                    if d != u16::MAX {
                        labels[i] = regions.len();
                        if !taken[i] {
                            candidates.push(grid.tile(i));
                        }
                    }
                }
                candidates.sort_unstable_by_key(|&at| Reverse(shape.rank(center, at)));
                regions.push(Region { candidates });
            }
            let region = labels[start];
            if let Some(at) =
                regions[region].claim(grid, shape, center, unit.at, &blocked, &mut frontier)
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
                let cost = |u: Tile, v: Tile| u32::from(u.distance(v)).pow(2);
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
