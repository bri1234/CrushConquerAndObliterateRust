//! Resolve one group gesture into deterministic, individually reachable goals.
use super::World;
use crate::{SIDE, Tile, map::AREA};
use std::collections::VecDeque;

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
    let mut depth = [u16::MAX; AREA];
    depth[start.index()] = 0;
    let mut queue = VecDeque::from([start]);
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
        let mut members = vec![];
        for c in self.contacts(player) {
            if c.owner == player && ids.contains(&c.id) {
                members.push(c);
            } else {
                taken[c.at.index()] = true;
            }
        }
        // The leading units claim the central slots. Break ties by stable ID.
        members.sort_unstable_by_key(|u| (center.distance(u.at), u.id));
        let mut result = Vec::new();
        for unit in members {
            let depth = distances(unit.at, &blocked);
            if let Some(i) = (0..AREA)
                .filter(|&i| !taken[i] && depth[i] != u16::MAX)
                .min_by_key(|&i| (shape.rank(center, Tile::from_index(i)), depth[i], i))
            {
                taken[i] = true;
                result.push((unit, Tile::from_index(i), depth));
            }
        }
        // Uncross pairs before marching. In a one-cell corridor the leader
        // must continue to the far slot instead of trapping the rear rank.
        for i in 0..result.len() {
            for j in i + 1..result.len() {
                let (a, x, depth) = &result[i];
                let (b, y, _) = &result[j];
                let cost = |u: Tile, v: Tile| u.distance(v).pow(2);
                if cost(a.at, *y) + cost(b.at, *x) < cost(a.at, *x) + cost(b.at, *y)
                    && depth[y.index()] != u16::MAX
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
