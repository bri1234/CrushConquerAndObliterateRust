//! Shared grid geometry, component labels and shortest ground distances.
use crate::Tile;
use std::collections::VecDeque;

/// Row-major dimensions shared by navigation, vision and command validation.
/// Both axes fit a byte. A complete path visits at most 65,025 cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    pub width: u8,
    pub height: u8,
}

impl Grid {
    /// Number of cells, including blocked terrain.
    pub fn area(self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }

    /// Test both axes before computing an offset.
    pub fn contains(self, Tile(x, y): Tile) -> bool {
        x < self.width && y < self.height
    }

    /// Check the exclusive upper bounds without wrapping at the last tile.
    pub fn fits(self, Tile(x, y): Tile, size: u8) -> bool {
        size > 0
            && x.checked_add(size).is_some_and(|end| end <= self.width)
            && y.checked_add(size).is_some_and(|end| end <= self.height)
    }

    /// Recover a tile from a row-major offset smaller than the area.
    pub fn tile(self, i: usize) -> Tile {
        let stride = usize::from(self.width);
        Tile((i % stride) as u8, (i / stride) as u8)
    }
    /// Label ground components once to discard unreachable pairs before
    /// considering building footprints. Zero is reserved for obstacles.
    pub fn regions(self, ground: &[bool]) -> (Vec<usize>, Vec<usize>) {
        let mut sizes = Vec::new();
        let mut labels = vec![0; self.area()];
        let mut pending = Vec::new();
        for start in 0..self.area() {
            if ground[start] || labels[start] != 0 {
                continue;
            }
            labels[start] = start + 1;
            let mut count = 0;
            pending.push(self.tile(start));
            while let Some(Tile(x, y)) = pending.pop() {
                count += 1;
                for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let t = Tile(x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    if !self.contains(t) {
                        continue;
                    }
                    let i = t.index(self);
                    if !ground[i] && labels[i] == 0 {
                        labels[i] = start + 1;
                        pending.push(t);
                    }
                }
            }
            sizes.push(count);
        }
        (labels, sizes)
    }
}

/// Shortest static routes from one unit. Mobile actors never disconnect terrain.
pub(crate) fn distances(grid: Grid, start: Tile, blocked: &[bool]) -> Vec<u16> {
    search(grid, start, blocked, &mut VecDeque::new())
}

/// Each search visits a cell at most once. Reuse the frontier across a group.
pub(crate) fn search(
    grid: Grid,
    start: Tile,
    blocked: &[bool],
    queue: &mut VecDeque<Tile>,
) -> Vec<u16> {
    let mut depth = vec![u16::MAX; grid.area()];
    depth[start.index(grid)] = 0;
    queue.clear();
    queue.push_back(start);
    while let Some(at) = queue.pop_front() {
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Tile(at.0.wrapping_add_signed(dx), at.1.wrapping_add_signed(dy));
            if grid.contains(next)
                && !blocked[next.index(grid)]
                && depth[next.index(grid)] == u16::MAX
            {
                depth[next.index(grid)] = depth[at.index(grid)] + 1;
                queue.push_back(next);
            }
        }
    }
    depth
}
